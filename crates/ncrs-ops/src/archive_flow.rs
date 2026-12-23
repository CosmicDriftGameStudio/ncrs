//! Writing an archive: a pack, a copy into one and a delete from one run as
//! the one job of the queue. Escape closes the progress channel, which makes
//! the writer drop its temporary file and leave the archive as it was.

use std::path::PathBuf;

use iced::Task;
use ncrs_core::PanelSide;
use ncrs_fs as fs;
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_jobs::{Job, JobKind};

use crate::action::{Action, StartProgressJob};
use crate::archive_writes::{is_written_by, with_real_paths};
use crate::ctx::FlowCtx;
use crate::delete_flow::{actions, busy_notice, idle, with_front, Outcome};
use crate::message::OpsMessage;
use crate::row_failure::RowFailure;
use crate::source_identity::{QueuedIdentities, SourceIdentity};
use crate::state::{ArchiveWrite, ArchiveWriteKind, Deletion, Ops};
use crate::transfer::pace::Meter;
use crate::transfer::view::BACKGROUND_FOCUS;
use crate::transfer::Transfer;
use crate::waiting::{enqueue, pause_queue_after_failure, Waiting};

/// What the pack prompt holds once its name passed validation, read by the app
/// from the prompt it closes.
#[derive(Debug)]
pub struct PackRequest {
    /// The archive to write.
    pub archive: PathBuf,
    pub sources: Vec<PathBuf>,
    /// The folder the entries keep their names below, when the pack keeps
    /// the folders of a hit list.
    pub keep_under: Option<PathBuf>,
    /// The panel the prompt belonged to.
    pub target_side: PanelSide,
    /// The user answered "not enough space" with Enter: pack anyway.
    pub skip_space: bool,
}

/// The job behind Alt+F5: one job writes the archive.
pub fn start_pack(ops: &mut Ops, request: PackRequest, ctx: &FlowCtx<'_>) -> Outcome {
    if ops.must_queue(ctx) {
        return enqueue(ops, Waiting::Pack(request), ctx);
    }
    let started = run_pack(ops, request, ctx);
    with_archive_mask(ops, started)
}

/// Opens the progress mask over the archive write just started, as a copy
/// does. A job the queue starts stays in the status bar: it must not cover
/// whatever the user is doing.
pub fn with_archive_mask(ops: &mut Ops, started: Outcome) -> Outcome {
    if ops.archive_write.is_none() {
        return started;
    }
    ops.transfer_mask_visible = true;
    with_front(Action::FocusDialogButton(BACKGROUND_FOCUS), started)
}

/// Starts the pack now; the queue calls this when it is the pack's turn.
pub fn run_pack(ops: &mut Ops, request: PackRequest, ctx: &FlowCtx<'_>) -> Outcome {
    let PackRequest {
        archive,
        sources,
        keep_under,
        target_side,
        ..
    } = request;
    let name = archive
        .file_name()
        .map(|file_name| file_name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let folder = archive
        .parent()
        .map(std::path::Path::to_path_buf)
        .unwrap_or_default();
    let write = ArchiveWrite {
        side: target_side.other(),
        archive: archive.clone(),
        what: ArchiveWriteKind::Pack { name, folder },
    };
    let packed = archive.clone();
    let numbered: Option<Vec<(PathBuf, String)>> = (keep_under.is_some()
        || fs::flat_names::from_several_folders(&sources))
    .then(|| fs::flat_names::archive_names(&sources, keep_under.as_deref()));
    start_archive_write(
        ops,
        JobKind::Pack,
        archive,
        write,
        move |progress| match numbered {
            Some(items) => fs::archive::pack_named(&items, &packed, progress),
            None => fs::archive::pack(&sources, &packed, progress),
        },
        ctx,
    )
}

/// "Extract here": one job unpacks each archive next to itself, one after the
/// other. The cursor lands on what the last one made.
pub fn start_extract_here(
    ops: &mut Ops,
    archives: Vec<PathBuf>,
    side: PanelSide,
    ctx: &FlowCtx<'_>,
) -> Outcome {
    if archives.is_empty() {
        return idle();
    }
    if ops.must_queue(ctx) {
        // An archive this app writes changes by our own doing, which is no reason to leave it out.
        let writes = ops.paths_being_written();
        let asked = archives.clone();
        let identities = QueuedIdentities::read(move || {
            let all_writes = with_real_paths(writes);
            asked
                .iter()
                .map(|path| {
                    (!is_written_by(&all_writes, path))
                        .then(|| SourceIdentity::of_target(path))
                        .flatten()
                })
                .collect()
        });
        let job = Waiting::Extract {
            archives,
            side,
            identities,
        };
        return enqueue(ops, job, ctx);
    }
    let started = run_extract_here(ops, archives, side, ctx);
    with_archive_mask(ops, started)
}

/// Starts the unpack now; the queue calls this when it is its turn.
pub fn run_extract_here(
    ops: &mut Ops,
    archives: Vec<PathBuf>,
    side: PanelSide,
    ctx: &FlowCtx<'_>,
) -> Outcome {
    let Some(first) = archives.first().cloned() else {
        return idle();
    };
    let write = ArchiveWrite {
        side,
        archive: first.clone(),
        what: ArchiveWriteKind::ExtractHere {
            archives: archives.len(),
        },
    };
    start_archive_write(
        ops,
        JobKind::Extract,
        first,
        write,
        move |progress| extract_all_here(&archives, progress),
        ctx,
    )
}

/// F5 with an archive, or a folder in one, as the target: one job rewrites
/// the archive with the selection added. `Ask` cannot ask per file here, so
/// it stops at the first name in the way and says what the dialog offers.
pub fn copy_into_archive(
    ops: &mut Ops,
    location: fs::archive::ArchiveLocation,
    job: Transfer,
    ctx: &FlowCtx<'_>,
) -> Outcome {
    let fs::archive::ArchiveLocation { archive, inner, .. } = location;
    let write = ArchiveWrite {
        side: job.side,
        archive: archive.clone(),
        what: ArchiveWriteKind::CopyIn,
    };
    start_archive_write(
        ops,
        JobKind::Copy,
        archive.clone(),
        write,
        move |progress| {
            // The whole job, not only the fields read: its `staging` folder
            // holds the sources and has to live until they are written.
            let whole_job = job;
            let sources = &whole_job.sources;
            fs::archive::add(&archive, &inner, sources, whole_job.on_conflict, progress)
        },
        ctx,
    )
}

/// The delete dialog of a panel inside `archive` was confirmed.
pub fn start_archive_delete(
    ops: &mut Ops,
    archive: PathBuf,
    deletion: Deletion,
    ctx: &FlowCtx<'_>,
) -> Outcome {
    let write = ArchiveWrite {
        side: deletion.side,
        archive: archive.clone(),
        what: ArchiveWriteKind::Delete,
    };
    let shown = archive.clone();
    start_archive_write(
        ops,
        JobKind::Delete,
        shown,
        write,
        move |progress| {
            let entries = deletion
                .sources
                .iter()
                .map(|path| {
                    fs::archive::locate_in_archive(path)
                        .filter(|place| place.archive == archive && !place.inner.is_empty())
                        .map(|place| place.inner)
                        .ok_or_else(|| {
                            std::io::Error::new(
                                std::io::ErrorKind::InvalidInput,
                                "the entry is not in this archive",
                            )
                        })
                })
                .collect::<std::io::Result<Vec<_>>>()?;
            fs::archive::delete(&archive, &entries, progress)
        },
        ctx,
    )
}

/// Runs `work` on the blocking pool as the one job of the queue. It reports
/// as `ArchiveWritten`.
fn start_archive_write(
    ops: &mut Ops,
    kind: JobKind,
    shown: PathBuf,
    write: ArchiveWrite,
    work: impl FnOnce(&mut fs::transfer::Reporting<'_>) -> std::io::Result<fs::archive::WriteReport>
        + Send
        + 'static,
    ctx: &FlowCtx<'_>,
) -> Outcome {
    if ctx.jobs_busy
        || ops.transfer.is_some()
        || ops.deleting.is_some()
        || ops.extracting.is_some()
        || ops.archive_write.is_some()
    {
        return busy_notice(ctx);
    }
    ops.bump_generation();
    let generation = ops.generation;
    ops.archive_write = Some(write);
    ops.transfer_mask_visible = false;
    ops.meter = Meter::default();
    let job = Job {
        kind,
        path: shown,
        total: None,
    };
    let build = Box::new(move |progress_tx| {
        Task::perform(
            tokio::task::spawn_blocking(move || {
                let mut progress = fs::transfer::Reporting::new(&progress_tx);
                work(&mut progress)
            }),
            move |outcome| {
                let result = match outcome {
                    Ok(Ok(report)) => Ok(report),
                    Ok(Err(err)) => Err(RowFailure::from_io(err)),
                    Err(join) => Err(RowFailure::Other(join.to_string())),
                };
                OpsMessage::ArchiveWritten { result, generation }
            },
        )
    });
    actions(vec![
        Action::ClearStatus,
        Action::ResetJobDone,
        Action::ClearJobProgress,
        Action::StartJobWithProgress(StartProgressJob { job, build }),
    ])
}

pub fn archive_written(
    ops: &mut Ops,
    generation: u64,
    result: Result<fs::archive::WriteReport, RowFailure>,
    ctx: &FlowCtx<'_>,
) -> Outcome {
    if generation != ops.generation {
        return idle();
    }
    let mut asked = vec![Action::FinishJob, Action::ClearJobProgress];
    let Some(write) = ops.archive_write.take() else {
        return actions(asked);
    };
    ops.bump_generation();
    let mut placed = None;
    let mut failed = false;
    let notice = match result {
        Ok(report) => {
            placed.clone_from(&report.placed);
            if matches!(write.what, ArchiveWriteKind::CopyIn) {
                ops.transfer_completed = true;
            }
            if let Some((kind, text)) = report.first_failure.clone() {
                failed = true;
                let failure = RowFailure::Io { kind, text };
                asked.push(Action::ShowError(write_failure_text(
                    ctx.lang, &write, failure,
                )));
            }
            Some(written_text(ctx.lang, &write, &report))
        }
        Err(failure) => {
            failed = true;
            asked.push(Action::ShowError(write_failure_text(
                ctx.lang, &write, failure,
            )));
            None
        }
    };
    asked.extend(end_archive_write(ops, &write, placed.as_deref()).1);
    if let Some(text) = notice {
        asked.push(Action::ShowNotice(text));
    }
    let ended = actions(asked);
    if failed {
        pause_queue_after_failure(ops, ctx.lang, ended)
    } else {
        ended
    }
}

fn written_text(lang: Language, write: &ArchiveWrite, report: &fs::archive::WriteReport) -> String {
    let mut text = match &write.what {
        ArchiveWriteKind::Pack { name, .. } => {
            fill_template(lang.text(Msg::StatusPacked), &[("{name}", name)])
        }
        ArchiveWriteKind::CopyIn => lang.text(Msg::StatusArchiveCopiedIn).to_owned(),
        ArchiveWriteKind::Delete => lang.text(Msg::StatusArchiveDeleted).to_owned(),
        ArchiveWriteKind::ExtractHere { archives } => {
            match archives.saturating_sub(report.failed) {
                1 => fill_template(
                    lang.text(Msg::StatusExtracted),
                    &[("{name}", &placed_name(report.placed.as_deref()))],
                ),
                unpacked => fill_template(
                    lang.text(Msg::StatusExtractedMany),
                    &[("{count}", &unpacked.to_string())],
                ),
            }
        }
    };
    for (count, template) in [
        (report.skipped, Msg::StatusArchiveSkipped),
        (report.kept_existing, Msg::StatusArchiveKept),
    ] {
        if count > 0 {
            text.push_str(&fill_template(
                lang.text(template),
                &[("{count}", &count.to_string())],
            ));
        }
    }
    text
}

fn placed_name(placed: Option<&std::path::Path>) -> String {
    placed
        .and_then(std::path::Path::file_name)
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn write_failure_text(lang: Language, write: &ArchiveWrite, failure: RowFailure) -> String {
    match failure {
        RowFailure::Refused(_) => failure.reason_text(lang),
        RowFailure::Conflict(detail) if write.what == ArchiveWriteKind::CopyIn => fill_template(
            lang.text(Msg::ErrorArchiveNameTaken),
            &[("{detail}", &detail)],
        ),
        other => fill_template(
            lang.text(Msg::ErrorArchiveWriteFailed),
            &[("{reason}", &other.reason_text(lang))],
        ),
    }
}

/// Stops the write whose job was aborted. `None` when none runs.
pub fn abort_archive_write(ops: &mut Ops) -> Option<Outcome> {
    let write = ops.archive_write.take()?;
    ops.bump_generation();
    Some(end_archive_write(ops, &write, None))
}

/// Ends the bookkeeping of a write that finished, failed or was stopped:
/// the tags of a delete refer to entries that may be gone, and both panels
/// are read again, the new archive of a pack selected. Copies unpacked for
/// viewing may show the archive as it was before, so they are forgotten.
fn end_archive_write(
    ops: &mut Ops,
    write: &ArchiveWrite,
    placed: Option<&std::path::Path>,
) -> Outcome {
    if let Some(copies) = ops.view_copies.as_mut() {
        copies.forget_ready_under(&write.archive);
    }
    ops.transfer_mask_visible = false;
    let mut asked = Vec::new();
    if write.what == ArchiveWriteKind::Delete {
        asked.push(Action::ClearSelection(write.side));
    }
    asked.push(match &write.what {
        ArchiveWriteKind::Pack { name, folder } => Action::ReloadPanelsSelecting {
            folder: folder.clone(),
            name: name.clone(),
        },
        ArchiveWriteKind::ExtractHere { .. } => match placed
            .and_then(|path| Some((path.parent()?.to_path_buf(), placed_name(Some(path)))))
        {
            Some((folder, name)) => Action::ReloadPanelsSelecting { folder, name },
            None => Action::ReloadPanels,
        },
        ArchiveWriteKind::CopyIn | ArchiveWriteKind::Delete => Action::ReloadPanels,
    });
    asked.push(Action::RestartSearch);
    actions(asked)
}

/// Unpacks each archive next to itself. One that fails does not stop the
/// others, but a stop from `progress` ends the run; the failure is the
/// result only when none could be unpacked.
fn extract_all_here(
    archives: &[PathBuf],
    progress: &mut impl fs::transfer::Progress,
) -> std::io::Result<fs::archive::WriteReport> {
    let mut report = fs::archive::WriteReport::default();
    if let Some(bytes) = fs::archive::unpacked_bytes(archives) {
        progress.batch_known(bytes);
    }
    for archive in archives {
        progress.keep_going()?;
        match fs::archive::extract_here(archive, progress) {
            Ok(done) => {
                report.entries += done.written;
                report.placed = Some(done.placed);
            }
            Err(failure) => {
                report.failed += 1;
                report
                    .first_failure
                    .get_or_insert_with(|| (failure.kind(), failure.to_string()));
                if report.failed == archives.len() {
                    return Err(failure);
                }
            }
        }
    }
    for folder in archives.iter().filter_map(|archive| archive.parent()) {
        fs::flush::finish_drive(folder)?;
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use fs::archive::fixtures::{write_archive, Item};

    use super::*;

    #[test]
    fn a_broken_archive_does_not_stop_the_ones_after_it() {
        let root = tempfile::tempdir().unwrap();
        let broken = root.path().join("a.zip");
        std::fs::write(&broken, "not an archive").unwrap();
        let good = root.path().join("b.zip");
        write_archive(&good, &[Item::File("b.txt", b"12")]);

        let report = extract_all_here(&[broken, good], &mut fs::transfer::Counting).unwrap();

        assert_eq!(report.failed, 1);
        assert!(report.first_failure.is_some());
        assert_eq!(report.entries, 1);
        assert!(report.placed.is_some());
        assert_eq!(report.placed, Some(root.path().join("b.txt")));
        assert!(root.path().join("b.txt").is_file());
    }

    #[tokio::test]
    async fn an_archive_write_shows_its_own_size_not_the_one_of_the_selection() {
        let mut ops = crate::state::Ops::default();
        let location = fs::archive::ArchiveLocation {
            archive: PathBuf::from("/x/a.zip"),
            inner: Vec::new(),
            format: fs::archive::ArchiveFormat::Zip,
        };
        let copy = Transfer {
            scan: Some(crate::transfer::Scan {
                bytes: 10,
                ..crate::transfer::Scan::default()
            }),
            ..Transfer::new(
                Default::default(),
                vec![PathBuf::from("/a")],
                PathBuf::new(),
            )
        };
        drop(crate::test_support::with_ctx(false, |ctx| {
            copy_into_archive(&mut ops, location, copy, ctx)
        }));
        let tick = fs::transfer::Tick {
            bytes_done: 20,
            bytes_total: 5000,
            ..fs::transfer::Tick::items(0, 1)
        };
        ops.meter.note(&tick, std::time::Instant::now());

        assert_eq!(ops.running_progress().unwrap().bytes_total, Some(5000));
    }

    #[tokio::test]
    async fn a_pasted_entry_reaches_the_archive_before_its_temp_folder_goes() {
        use iced_test::futures::futures::StreamExt as _;

        let root = tempfile::tempdir().unwrap();
        let archive = root.path().join("a.zip");
        write_archive(&archive, &[Item::File("old.txt", b"1")]);
        let staging = tempfile::tempdir().unwrap();
        let staged = staging.path().to_owned();
        let source = staged.join("pasted.txt");
        std::fs::write(&source, "text").unwrap();
        let location = fs::archive::ArchiveLocation {
            archive,
            inner: Vec::new(),
            format: fs::archive::ArchiveFormat::Zip,
        };
        let copy = Transfer {
            staging: Some(std::sync::Arc::new(staging)),
            ..Transfer::new(Default::default(), vec![source], PathBuf::new())
        };
        let mut ops = crate::state::Ops::default();
        let (_, actions) = crate::test_support::with_ctx(false, |ctx| {
            copy_into_archive(&mut ops, location.clone(), copy, ctx)
        });
        let started = actions
            .into_iter()
            .find_map(|action| match action {
                Action::StartJobWithProgress(started) => Some(started),
                _ => None,
            })
            .unwrap();
        let (sender, _receiver) = tokio::sync::mpsc::unbounded_channel();

        let work = (started.build)(sender);
        let done = iced_runtime::task::into_stream(work).unwrap().next().await;

        assert!(done.is_some());
        let listing = fs::archive::list(&location).unwrap();
        assert!(listing
            .entries
            .iter()
            .any(|entry| entry.name.to_str() == Some("pasted.txt")));
        assert!(!staged.exists());
    }

    #[test]
    fn the_bar_of_several_archives_never_moves_back() {
        let root = tempfile::tempdir().unwrap();
        let noise = fs::archive::fixtures::noise(2 * 1024 * 1024);
        let archives = ["a.zip", "b.tar.gz"].map(|name| {
            let path = root.path().join(name);
            write_archive(&path, &[Item::File(&format!("{name}.bin"), &noise)]);
            path
        });
        let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();

        extract_all_here(&archives, &mut fs::transfer::Reporting::new(&sender)).unwrap();

        let shares: Vec<f64> = std::iter::from_fn(|| receiver.try_recv().ok())
            .filter(|tick| tick.bytes_total > 0)
            .map(|tick| tick.bytes_done as f64 / tick.bytes_total as f64)
            .collect();
        assert!(shares.len() >= 2);
        assert!(shares.is_sorted(), "{shares:?}");
        assert_eq!(shares.last(), Some(&1.0));
    }

    struct StopsAfterFirstAdvance {
        stopped: bool,
    }

    impl fs::transfer::Progress for StopsAfterFirstAdvance {
        fn advanced(&mut self, _done: usize, _total: usize) -> std::io::Result<()> {
            self.stopped = true;
            Ok(())
        }

        fn keep_going(&mut self) -> std::io::Result<()> {
            if self.stopped {
                return Err(std::io::Error::other("stopped"));
            }
            Ok(())
        }
    }

    #[test]
    fn a_stop_from_the_progress_ends_the_run_before_the_next_archive() {
        let root = tempfile::tempdir().unwrap();
        let first = root.path().join("a.zip");
        write_archive(&first, &[Item::File("a.txt", b"1")]);
        let second = root.path().join("b.zip");
        write_archive(&second, &[Item::File("b.txt", b"2")]);

        let outcome = extract_all_here(
            &[first, second],
            &mut StopsAfterFirstAdvance { stopped: false },
        );

        outcome.unwrap_err();
        assert!(!root.path().join("b.txt").exists());
    }

    #[test]
    fn when_every_archive_fails_the_failure_is_the_result() {
        let root = tempfile::tempdir().unwrap();
        let broken = root.path().join("a.zip");
        std::fs::write(&broken, "not an archive").unwrap();

        extract_all_here(&[broken], &mut fs::transfer::Counting).unwrap_err();
    }
}

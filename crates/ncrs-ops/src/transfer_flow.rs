//! The copy and move: one row per job, so a name that is taken can be
//! answered between two files and Escape works between two.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use ncrs_core::TransferKind;
use ncrs_fs as fs;
use ncrs_fs::remote::RemotePath;
use ncrs_fs::transfer::OnConflict;
use ncrs_i18n::{Language, Msg};
use ncrs_jobs::{Job, JobKind};

use crate::action::{Action, StartProgressJob};
use crate::archive_flow::{copy_into_archive, with_archive_mask};
use crate::background::background;
use crate::conflict::{Conflict, KEEP_FOCUS};
use crate::ctx::FlowCtx;
use crate::decisions::Decision;
use crate::delete_flow::{actions, idle, with_front, Outcome};
use crate::restore_flow::resume_restore;
use crate::row_failure::RowFailure;
use crate::skipped_report::skipped_text;
use crate::state::Ops;
use crate::transfer::pace::Meter;
use crate::transfer::same_names::{overlap, OVERLAP_BUDGET};
use crate::transfer::space::is_plain_disk_path;
use crate::transfer::view::BACKGROUND_FOCUS;
use crate::transfer::Transfer;
use crate::waiting::{enqueue, pause_queue_after_failure, Waiting};

/// `name` in `folder`. A folder on a server is joined as text, because
/// `Path::join` would put a backslash in on Windows.
pub fn child_path(folder: &Path, name: &OsStr) -> PathBuf {
    match (RemotePath::parse(folder), name.to_str()) {
        (Some(place), Some(plain)) => place.join(plain).to_path_buf(),
        _ => folder.join(name),
    }
}

/// Starts a transfer whose target passed `transfer::validate`. One confirmed
/// while a job runs or waits goes to the back of the queue.
pub fn start_transfer(ops: &mut Ops, mut job: Transfer, ctx: &FlowCtx<'_>) -> Outcome {
    let queued = ops.must_queue(ctx);
    if !queued {
        ops.transfer_completed = false;
    }
    if !is_plain_disk_path(&job.target) {
        // A server and an archive know only asking, overwriting and skipping.
        if matches!(
            job.on_conflict,
            OnConflict::OverwriteIfNewer | OnConflict::KeepBoth
        ) {
            job.on_conflict = OnConflict::Fail;
        }
        if (0..job.sources.len()).any(|row| job.name_in_target(row).is_some()) {
            let text = ctx.lang.text(Msg::StatusNumberingNeedsFolder).to_owned();
            return actions(vec![Action::ShowError(text)]);
        }
    }
    job.side = ctx.source_side;
    if queued {
        return enqueue(ops, Waiting::Transfer(job), ctx);
    }
    run_transfer(ops, job, true, ctx)
}

/// Copies each source into its own folder, as a sync wants. Files that come
/// from several folders keep their names, which numbering would not.
pub fn start_rows_transfer(
    ops: &mut Ops,
    rows: Vec<(PathBuf, PathBuf)>,
    ctx: &FlowCtx<'_>,
) -> Outcome {
    let (sources, targets): (Vec<_>, Vec<_>) = rows.into_iter().unzip();
    let Some(first) = targets.first().cloned() else {
        ops.transfer_completed = false;
        return idle();
    };
    let one_target = targets.iter().all(|target| *target == first);
    let mut job = Transfer::new(TransferKind::Copy, sources, first);
    if !one_target || fs::flat_names::from_several_folders(&job.sources) {
        job.names.clear();
        job.targets = targets;
    }
    start_transfer(ops, job, ctx)
}

/// Starts a transfer that is cleared to run now: into an archive, one write,
/// otherwise the rows. `show_mask` is off for a job the queue starts.
pub fn run_transfer(ops: &mut Ops, job: Transfer, show_mask: bool, ctx: &FlowCtx<'_>) -> Outcome {
    ops.transfer_completed = false;
    let into_archive = fs::archive::locate_in_archive(&job.target);
    if let Some(location) = into_archive.filter(|_| job.targets.is_empty()) {
        let started = copy_into_archive(ops, location, job, ctx);
        return if show_mask {
            with_archive_mask(ops, started)
        } else {
            started
        };
    }
    let rule = job.on_conflict;
    ops.transfer = Some(job);
    ops.meter = Meter::default();
    ops.bump_generation();
    ops.transfer_mask_visible = show_mask;
    let started = run_row(ops, rule, ctx);
    if show_mask {
        with_front(Action::FocusDialogButton(BACKGROUND_FOCUS), started)
    } else {
        started
    }
}

/// Runs the next row on the blocking pool, reporting progress, or ends the
/// transfer when there is none.
///
/// One row at a time rather than the whole list, so a conflict can be
/// answered between two files and the queue stays one job.
fn run_row(ops: &mut Ops, on_conflict: OnConflict, ctx: &FlowCtx<'_>) -> Outcome {
    let Some(transfer) = ops.transfer.as_ref() else {
        return idle();
    };
    let row = transfer.rows_done;
    let Some(source) = transfer.sources.get(row).cloned() else {
        ops.transfer_completed = true;
        return end_transfer(ops, ctx.lang);
    };
    let is_last_row = row + 1 == transfer.sources.len();
    let kind = transfer.kind;
    let folder = transfer.target_of(row).to_path_buf();
    let is_renamed = transfer.name_in_target(row).is_some();
    let landing = transfer.landing(row);
    let generation = ops.generation;
    let pool = Arc::clone(ctx.remote);
    let job = Job {
        kind: match kind {
            TransferKind::Copy => JobKind::Copy,
            TransferKind::Move => JobKind::Move,
        },
        path: landing.clone(),
        total: None,
    };
    let build = Box::new(move |progress_tx| {
        let work = move || {
            // Reports as it goes, so the bar moves during a long copy rather
            // than jumping at the end.
            let mut report = fs::transfer::Reporting::new(&progress_tx);
            let copied = if is_renamed {
                fs::transfer::run_as_with(&source, &landing, kind, on_conflict, &mut report)
            } else {
                // A server on either side is the SFTP layer's.
                fs::remote::transfer::run_with(
                    &pool,
                    &source,
                    &folder,
                    kind,
                    on_conflict,
                    &mut report,
                )
                .unwrap_or_else(|| {
                    fs::transfer::run_with(&source, &folder, kind, on_conflict, &mut report)
                })
            };
            // "Done" must mean done: what is left in memory goes to the drive
            // before the last row is reported.
            let on_drive = if is_last_row {
                fs::flush::finish_drive(&folder)
            } else {
                Ok(())
            };
            // The kind of the error travels on: the question about a taken name
            // is recognised by it, not by wording.
            let result = copied.and(on_drive).map_err(RowFailure::from_io);
            (result, report.take_skipped())
        };
        background("transfer row", work, move |state, done, now| {
            let (result, skipped) =
                done.unwrap_or_else(|panic| (Err(RowFailure::Other(panic)), Vec::new()));
            row_done(state, generation, result, skipped, now)
        })
    });
    actions(vec![Action::StartJobWithProgress(StartProgressJob {
        job,
        build,
    })])
}

/// One row of a transfer finished. Continue with the next, or ask about a
/// name that is in the way.
pub fn row_done(
    ops: &mut Ops,
    generation: u64,
    result: Result<(), RowFailure>,
    skipped: Vec<fs::transfer::Skipped>,
    ctx: &FlowCtx<'_>,
) -> Outcome {
    let is_current = generation == ops.generation;
    let Some(transfer) = ops.transfer.as_mut().filter(|_| is_current) else {
        return idle();
    };
    for item in skipped {
        if !transfer.skipped.contains(&item) {
            transfer.skipped.push(item);
        }
    }
    let (task, rest) = match result {
        Ok(()) => {
            transfer.rows_done += 1;
            ops.meter.row_is_done();
            let rule = transfer.on_conflict;
            run_row(ops, rule, ctx)
        }
        Err(RowFailure::Conflict(_reason)) => {
            ops.held_conflict = true;
            ask_held_conflict(ops)
        }
        // Rows before this one are already done, so the panels are reloaded
        // to show them.
        Err(failure) => {
            let error = Action::ShowError(failure.reason_text(ctx.lang));
            let ended = with_front(error, end_transfer(ops, ctx.lang));
            pause_queue_after_failure(ops, ctx.lang, ended)
        }
    };
    let mut asked = vec![Action::FinishJob, Action::CountJobDone];
    asked.extend(rest);
    (task, asked)
}

/// Asks about the name a transfer stopped at. While another dialog of the file
/// operations is up the question waits: it would cover that dialog and take
/// the Enter meant for it.
pub fn ask_held_conflict(ops: &mut Ops) -> Outcome {
    let Some(transfer) = ops.transfer.as_ref() else {
        return idle();
    };
    if !ops.held_conflict || ops.dialog_is_open() {
        return idle();
    }
    let row = transfer.rows_done;
    let source = transfer.sources.get(row).cloned().unwrap_or_default();
    let landing = transfer.landing(row);
    let conflict = Conflict {
        folder: is_folder_onto_folder(&source, &landing),
        keep_both_name: is_plain_disk_path(transfer.target_of(row))
            .then(|| fs::flat_names::keep_both_path(&landing))
            .and_then(|numbered| Some(numbered.file_name()?.to_string_lossy().into_owned())),
        ..Conflict::default()
    };
    let walk = if conflict.folder {
        conflict.walking.run(
            "overlap",
            move |stop| overlap(&source, &landing, OVERLAP_BUDGET, stop),
            |state, found, _| {
                if let Some(open) = state.conflict.as_mut() {
                    open.overlap = found.flatten();
                }
                idle()
            },
        )
    } else {
        Task::none()
    };
    ops.held_conflict = false;
    ops.conflict = Some(conflict);
    let asked = vec![
        Action::FocusDialogButton(KEEP_FOCUS),
        // Else the dialog would be asked behind the box.
        Action::CloseQuickOpenAndPalette,
    ];
    (walk, asked)
}

/// Whether an overwrite would merge. A server's folders are not looked at here,
/// and links are not followed: a link to a folder is a file here, and a merge
/// through it would write into whatever it points at.
fn is_folder_onto_folder(source: &Path, landing: &Path) -> bool {
    [source, landing].iter().all(|path| {
        is_plain_disk_path(path) && std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir())
    })
}

/// Answers a conflict; `None` cancels the whole operation. With "for all"
/// ticked the answer is the rule of the rows after it.
pub fn answer_conflict(ops: &mut Ops, answer: Option<OnConflict>, ctx: &FlowCtx<'_>) -> Outcome {
    let Some(conflict) = ops.conflict.take() else {
        return idle();
    };
    if ops.restoring.is_some() {
        return resume_restore(ops, answer, conflict.for_all, ctx);
    }
    let (Some(given), Some(transfer)) = (answer, ops.transfer.as_mut()) else {
        // The rows already done stay done.
        let ended = end_transfer(ops, ctx.lang);
        return pause_queue_after_failure(ops, ctx.lang, ended);
    };
    let source = transfer.sources.get(transfer.rows_done);
    let name = source.and_then(|path| path.file_name()).unwrap_or_default();
    transfer.decisions.rows.push(Decision {
        name: name.to_string_lossy().into_owned(),
        folder: conflict.folder,
        answer: given,
    });
    if conflict.for_all {
        transfer.on_conflict = given;
    }
    let started = run_row(ops, given, ctx);
    with_front(Action::FocusDialogButton(BACKGROUND_FOCUS), started)
}

/// Opens the progress mask if something runs, or closes it; the job goes on.
pub fn show_progress(ops: &mut Ops, show: bool) -> Outcome {
    ops.transfer_mask_visible = show && (ops.transfer.is_some() || ops.archive_write.is_some());
    if show {
        actions(vec![Action::FocusDialogButton(BACKGROUND_FOCUS)])
    } else {
        idle()
    }
}

/// Ends the transfer, finished or not: forgets everything it kept, and reloads
/// both panels, since a move changes the source directory as well as the target
/// and rows before a failure or a cancel are already done.
pub fn end_transfer(ops: &mut Ops, lang: Language) -> Outcome {
    let ended = ops.transfer.take().unwrap_or_default();
    ops.conflict = None;
    ops.held_conflict = false;
    ops.transfer_mask_visible = false;
    ops.bump_generation();
    let mut asked = vec![Action::ReloadSourceThenTarget, Action::RestartSearch];
    asked.extend(skipped_text(lang, &ended.skipped).map(Action::ShowNotice));
    actions(asked)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::with_ctx;
    use ncrs_core::PanelSide;

    fn transfer_of(source: PathBuf, target: PathBuf) -> Transfer {
        Transfer::new(TransferKind::Copy, vec![source], target)
    }

    #[tokio::test]
    async fn a_taken_folder_asks_with_keep_in_focus_and_offers_to_merge() {
        let from = tempfile::tempdir().unwrap();
        let to = tempfile::tempdir().unwrap();
        std::fs::create_dir(from.path().join("photos")).unwrap();
        std::fs::create_dir(to.path().join("photos")).unwrap();
        let transfer = transfer_of(from.path().join("photos"), to.path().to_owned());
        let mut ops = Ops {
            transfer: Some(transfer),
            ..Ops::default()
        };

        let generation = ops.generation;
        let (_task, asked) = with_ctx(false, |ctx| {
            let taken = Err(RowFailure::Conflict("taken".to_owned()));
            row_done(&mut ops, generation, taken, Vec::new(), ctx)
        });

        assert!(ops.conflict.unwrap().folder);
        assert!(asked.iter().any(
            |action| matches!(action, Action::FocusDialogButton(button) if *button == KEEP_FOCUS)
        ));
    }

    #[test]
    fn a_taken_file_is_not_a_merge() {
        let from = tempfile::tempdir().unwrap();
        let to = tempfile::tempdir().unwrap();
        std::fs::write(from.path().join("a.txt"), "new").unwrap();
        std::fs::write(to.path().join("a.txt"), "old").unwrap();
        let transfer = transfer_of(from.path().join("a.txt"), to.path().to_owned());

        assert!(!is_folder_onto_folder(
            &transfer.sources[0],
            &transfer.landing(0)
        ));
    }

    #[test]
    fn rows_go_each_into_their_own_folder() {
        let transfer = Transfer {
            targets: vec![PathBuf::from("/b/deep"), PathBuf::from("/b")],
            ..transfer_of(PathBuf::from("/a/deep/x"), PathBuf::from("/b/deep"))
        };

        assert_eq!(transfer.target_of(0), Path::new("/b/deep"));
        assert_eq!(transfer.target_of(1), Path::new("/b"));
    }

    #[test]
    fn a_transfer_asked_for_while_a_job_runs_is_queued_and_announced() {
        let from = tempfile::tempdir().unwrap();
        let to = tempfile::tempdir().unwrap();
        let mut ops = Ops::default();

        let (_task, asked) = with_ctx(true, |ctx| {
            let job = transfer_of(from.path().join("a.txt"), to.path().to_owned());
            start_transfer(&mut ops, job, ctx)
        });

        assert!(ops.transfer.is_none());
        assert_eq!(ops.waiting.len(), 1);
        assert!(matches!(asked.as_slice(), [Action::ShowNotice(_)]));
    }

    #[test]
    fn a_queued_transfer_leaves_the_completion_of_the_running_one_alone() {
        let from = tempfile::tempdir().unwrap();
        let to = tempfile::tempdir().unwrap();
        let mut ops = Ops {
            transfer_completed: true,
            ..Ops::default()
        };

        drop(with_ctx(true, |ctx| {
            start_rows_transfer(
                &mut ops,
                vec![
                    (from.path().join("a.txt"), to.path().join("x")),
                    (from.path().join("b.txt"), to.path().join("y")),
                ],
                ctx,
            )
        }));

        assert!(ops.transfer_completed);
        assert_eq!(ops.waiting.len(), 1);
    }

    #[test]
    fn what_a_finished_transfer_left_out_is_reported_at_its_end() {
        let from = tempfile::tempdir().unwrap();
        let to = tempfile::tempdir().unwrap();
        let transfer = transfer_of(from.path().join("photos"), to.path().to_owned());
        let mut ops = Ops {
            transfer: Some(transfer),
            ..Ops::default()
        };
        let skipped = vec![fs::transfer::Skipped {
            path: from.path().join("photos/socket"),
            kind: fs::transfer::SkipKind::Special,
            detail: String::new(),
        }];
        let generation = ops.generation;

        let (_task, asked) = with_ctx(false, |ctx| {
            row_done(&mut ops, generation, Ok(()), skipped, ctx)
        });

        assert!(asked
            .iter()
            .any(|action| matches!(action, Action::ShowNotice(text) if text.contains("socket"))));
        assert!(ops.transfer.is_none());
    }
    #[test]
    fn the_staged_paste_is_removed_when_the_transfer_ends() {
        let staging = tempfile::tempdir().unwrap();
        let staged = staging.path().to_owned();
        std::fs::write(staged.join("pasted.txt"), b"secret").unwrap();
        let mut ops = Ops {
            transfer: Some(Transfer {
                staging: Some(Arc::new(staging)),
                ..Transfer::default()
            }),
            ..Ops::default()
        };

        drop(end_transfer(&mut ops, Language::default()));

        assert!(!staged.exists());
    }
    #[test]
    fn a_finished_copy_into_an_archive_counts_as_completed() {
        let mut ops = Ops {
            archive_write: Some(crate::state::ArchiveWrite {
                side: PanelSide::Left,
                archive: PathBuf::from("/x/a.zip"),
                what: crate::state::ArchiveWriteKind::CopyIn,
            }),
            ..Ops::default()
        };
        let generation = ops.generation;

        drop(with_ctx(false, |ctx| {
            crate::archive_flow::archive_written(
                &mut ops,
                generation,
                Ok(fs::archive::WriteReport::default()),
                ctx,
            )
        }));

        assert!(ops.transfer_completed);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_a_folder_is_not_merged_into() {
        let from = tempfile::tempdir().unwrap();
        let to = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        std::fs::create_dir(from.path().join("photos")).unwrap();
        std::os::unix::fs::symlink(elsewhere.path(), to.path().join("photos")).unwrap();
        let transfer = transfer_of(from.path().join("photos"), to.path().to_owned());

        assert!(!is_folder_onto_folder(
            &transfer.sources[0],
            &transfer.landing(0)
        ));
    }
}

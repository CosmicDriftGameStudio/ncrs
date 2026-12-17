//! The queue of confirmed jobs: what is confirmed while another job runs waits
//! here and starts, in order, when the running one is over.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use ncrs_core::{PanelSide, TransferKind};
use ncrs_i18n::{fill_template, Language, Msg};

use crate::action::Action;
use crate::archive_flow::{run_pack, PackRequest};
use crate::checked_flow::off_the_ui_thread;
use crate::ctx::FlowCtx;
use crate::delete_flow::{actions, idle, Outcome};
use crate::message::OpsMessage;
use crate::prompt::{PackTargetCheck, PromptProblem};
use crate::prompt_view::problem_text;
use crate::queue::view::names;
use crate::source_identity::SourceIdentity;
use crate::state::{Deletion, Ops};
use crate::transfer::space::validate_with_space;
use crate::transfer::view::refusal_message;
use crate::transfer::{Policy, Refusal};
use crate::transfer_flow::{ask_held_conflict, start_checked, TransferFacts};
use crate::transfer_open::unreachable_server_text;

/// A copy or move that was confirmed while something else ran.
#[derive(Debug)]
pub struct QueuedTransfer {
    pub kind: TransferKind,
    pub sources: Vec<PathBuf>,
    pub target: PathBuf,
    pub policy: Policy,
    /// The folder of each source, by position; empty when all go into `target`.
    pub targets: Vec<PathBuf>,
    pub facts: TransferFacts,
    /// The panel the sources came from.
    pub source_side: PanelSide,
    /// The folder a pasted file was written to; it lives as long as the copy.
    pub staging: Option<tempfile::TempDir>,
}

/// Everything a job needs to start later.
#[derive(Debug)]
pub enum Waiting {
    Transfer(QueuedTransfer),
    Pack(PackRequest),
    Extract {
        archives: Vec<PathBuf>,
        side: PanelSide,
        /// What each archive was when queued, by position. An archive that is
        /// another file by the time the job starts is not unpacked.
        identities: Vec<Option<SourceIdentity>>,
    },
    Delete {
        deletion: Deletion,
        /// The archive the entries are deleted from, resolved when confirmed.
        archive: Option<PathBuf>,
        /// What each source was when confirmed, by position; empty when the
        /// sources are not on a local disk. A source that is another one by
        /// the time the job starts is not deleted.
        identities: Vec<Option<SourceIdentity>>,
    },
}

impl Ops {
    /// Whether a job runs that a new one must wait for.
    pub fn is_running(&self, ctx: &FlowCtx<'_>) -> bool {
        ctx.jobs_busy
            || self.transfer.is_some()
            || self.deleting.is_some()
            || self.restoring.is_some()
            || self.archive_write.is_some()
            || self.extracting.is_some()
            || self.batch_running.is_some()
            || self.permissions_running
    }

    /// Forgets what waits: the user quits and stops everything.
    pub fn drop_waiting(&mut self) {
        self.waiting.clear();
        self.starting = None;
        self.queue_paused = false;
    }

    /// Whether the queue holds jobs that wait for the user to continue.
    pub fn queue_is_paused(&self) -> bool {
        self.queue_paused && !self.waiting.is_empty()
    }

    /// Holds what waits after a job failed or was stopped. Whether this is the
    /// first time, for the notice.
    fn pause_queue(&mut self) -> bool {
        let newly = !self.waiting.is_empty() && !self.queue_paused;
        self.queue_paused = self.queue_paused || !self.waiting.is_empty();
        newly
    }

    /// Whether a running, checked or waiting job of this app writes to `archive`: its identity then
    /// changes by our own doing, which is no reason to leave a queued unpack out.
    pub fn archive_is_being_written(&self, archive: &std::path::Path) -> bool {
        // Targets are resolved paths, the archive is as the panel shows it, possibly through a link.
        self.writes_archive(archive)
            || std::fs::canonicalize(archive).is_ok_and(|resolved| self.writes_archive(&resolved))
    }

    fn writes_archive(&self, archive: &std::path::Path) -> bool {
        let touches = |job: &Waiting| match job {
            Waiting::Pack(request) => request.archive == archive,
            Waiting::Delete {
                archive: Some(target),
                ..
            } => target == archive,
            Waiting::Transfer(item) => lands_around(
                &item.sources,
                |index| {
                    let folder = item.targets.get(index).unwrap_or(&item.target);
                    (folder.clone(), None)
                },
                archive,
            ),
            Waiting::Delete { archive: None, .. } | Waiting::Extract { .. } => false,
        };
        let transfers = |transfer: &crate::state::Transfer| {
            lands_around(
                &transfer.sources,
                |index| {
                    (
                        transfer.target_of(index).to_path_buf(),
                        transfer.name_in_target(index),
                    )
                },
                archive,
            )
        };
        self.archive_write.as_ref().is_some_and(|write| {
            write.archive == archive
                && !matches!(
                    write.what,
                    crate::state::ArchiveWriteKind::ExtractHere { .. }
                )
        }) || self.transfer.as_ref().is_some_and(transfers)
            || self
                .pending_conflict
                .as_ref()
                .is_some_and(|pending| transfers(&pending.transfer))
            || self.starting.iter().any(touches)
            || self.waiting.iter().any(touches)
    }

    /// Whether a job confirmed now goes behind others: something runs, waits
    /// or is being checked for its start.
    pub fn must_queue(&self, ctx: &FlowCtx<'_>) -> bool {
        self.is_running(ctx) || !self.waiting.is_empty() || self.starting.is_some()
    }
}

/// Whether a copy of `sources` may write `archive` or something it lies in: a landing path is the
/// archive, holds it, or lies inside it. `landing` gives the folder and the own name of a source.
fn lands_around(
    sources: &[PathBuf],
    landing: impl Fn(usize) -> (PathBuf, Option<std::ffi::OsString>),
    archive: &std::path::Path,
) -> bool {
    sources.iter().enumerate().any(|(index, source)| {
        let (folder, renamed) = landing(index);
        let name = renamed.or_else(|| source.file_name().map(std::ffi::OsString::from));
        let landed = name.map_or(folder.clone(), |name| folder.join(name));
        archive.starts_with(&landed) || landed.starts_with(archive)
    })
}

/// Puts `job` at the back and tells the user it waits.
pub fn enqueue(ops: &mut Ops, job: Waiting, ctx: &FlowCtx<'_>) -> Outcome {
    if ops.waiting.is_empty() {
        // A hold from an earlier queue that was emptied since.
        ops.queue_paused = false;
    }
    ops.waiting.push_back(job);
    actions(vec![Action::ShowNotice(
        ctx.lang.text(Msg::StatusJobQueued).to_owned(),
    )])
}

/// A job failed or was stopped: what waits stays until the user continues,
/// since a later job may delete what the failed one was meant to keep. Adds the
/// notice that says so to `outcome`.
pub fn pause_queue_after_failure(ops: &mut Ops, lang: Language, mut outcome: Outcome) -> Outcome {
    if ops.pause_queue() {
        outcome.1.push(Action::ShowNotice(
            lang.text(Msg::StatusQueuePausedAfterError).to_owned(),
        ));
    }
    outcome
}

/// The one place that moves the queue on: asks the question a transfer is held
/// at, else starts the next waiting job. Does nothing while a job runs, a
/// conflict is open, the previous start is still being checked or the queue
/// is held after a failure.
pub fn start_next_waiting(ops: &mut Ops, ctx: &FlowCtx<'_>) -> Outcome {
    if ops.held_conflict.is_some() {
        return ask_held_conflict(ops);
    }
    if ops.waiting.is_empty() {
        ops.queue_paused = false;
    }
    if ops.waiting.is_empty()
        || ops.queue_paused
        || ops.starting.is_some()
        || ops.quit_dialog
        || ops.is_running(ctx)
        || ops.conflict_is_open()
    {
        return idle();
    }
    let Some(next) = ops.waiting.pop_front() else {
        return idle();
    };
    ops.queue_moved_on();
    match next {
        Waiting::Transfer(item) => check_before_start(ops, item),
        Waiting::Pack(request) => check_pack_before_start(ops, request),
        Waiting::Extract {
            archives,
            side,
            identities,
        } => crate::waiting_extract::start_queued_extract(ops, (archives, side, identities)),
        Waiting::Delete {
            deletion,
            archive,
            identities,
        } => crate::waiting_delete::start_queued_delete(ops, (deletion, archive, identities)),
    }
}

/// Checks the archive to write once more, off the UI thread: something may
/// have taken its name while the job waited. [`queued_pack_checked`] starts it.
fn check_pack_before_start(ops: &mut Ops, request: PackRequest) -> Outcome {
    let check = PackTargetCheck::new(
        request.archive.clone(),
        request.sources.clone(),
        request.skip_space,
    );
    ops.starting = Some(Waiting::Pack(request));
    let task = off_the_ui_thread(
        move || check.run(),
        Err(PromptProblem::ArchiveFolderMissing),
        |result| OpsMessage::QueuedPackChecked { result },
    );
    (task, Vec::new())
}

/// The recheck of the pack at the front is back: start it, or say why not.
pub fn queued_pack_checked(
    ops: &mut Ops,
    result: Result<(), PromptProblem>,
    ctx: &FlowCtx<'_>,
) -> Outcome {
    let request = match ops.starting.take() {
        Some(Waiting::Pack(request)) => request,
        other => {
            ops.starting = other;
            return idle();
        }
    };
    match result {
        Ok(()) => without_clear_status(run_pack(ops, request, ctx)),
        Err(problem) => {
            let name = request
                .archive
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let text = fill_template(
                ctx.lang.text(Msg::StatusQueuedPackRefused),
                &[
                    ("{name}", &name),
                    ("{reason}", &problem_text(problem, ctx.lang)),
                ],
            );
            pause_queue_after_failure(ops, ctx.lang, actions(vec![Action::ShowError(text)]))
        }
    }
}

/// A job that starts by itself must not wipe the error of the one before it.
pub fn without_clear_status((task, mut asked): Outcome) -> Outcome {
    asked.retain(|action| !matches!(action, Action::ClearStatus));
    (task, asked)
}

/// Checks target and space again, off the UI thread: the disk may have changed
/// while the job waited. [`queued_checked`] starts it.
fn check_before_start(ops: &mut Ops, item: QueuedTransfer) -> Outcome {
    let again = QueuedTransfer {
        sources: item.sources.clone(),
        target: item.target.clone(),
        targets: item.targets.clone(),
        staging: None,
        ..item
    };
    ops.starting = Some(Waiting::Transfer(item));
    let check = off_the_ui_thread(
        move || check_queued(&again),
        Err(Refusal::Unreadable),
        |result| OpsMessage::QueuedChecked { result },
    );
    (check, Vec::new())
}

fn check_queued(item: &QueuedTransfer) -> Result<PathBuf, Refusal> {
    // The rows of a sync go to many folders; like a sync that starts at once
    // they are not counted against one of them.
    if !item.targets.is_empty() {
        return Ok(item.target.clone());
    }
    validate_with_space(
        item.kind,
        &item.sources,
        &item.target,
        item.policy,
        item.facts.scan,
        item.facts.skip_space,
        &AtomicBool::new(false),
    )
}

/// The recheck of the job at the front is back: start it, or say why not.
pub fn queued_checked(
    ops: &mut Ops,
    result: Result<PathBuf, Refusal>,
    ctx: &FlowCtx<'_>,
) -> Outcome {
    let Some(Waiting::Transfer(item)) = ops.starting.take() else {
        return idle();
    };
    let target = match result {
        Ok(target) => target,
        Err(refusal) => return refuse_queued(ops, item, refusal, ctx),
    };
    if let Some(unreachable) = unreachable_server_text(ctx.remote, &target, ctx.lang) {
        return refused_by_name(ops, &item, &unreachable, ctx);
    }
    without_clear_status(start_checked(
        ops,
        QueuedTransfer { target, ..item },
        false,
        ctx,
    ))
}

/// The need is an estimate, so a job without room goes back to the copy dialog,
/// which shows the numbers and offers to start anyway. With another dialog up,
/// or for any other reason, the job is dropped and named.
fn refuse_queued(
    ops: &mut Ops,
    item: QueuedTransfer,
    refusal: Refusal,
    ctx: &FlowCtx<'_>,
) -> Outcome {
    let another_paste_waits = item.staging.is_some() && ops.staged_paste.is_some();
    let can_ask = matches!(refusal, Refusal::NoSpace { .. })
        && !ops.dialog_is_open()
        && !ops.conflict_is_open()
        && !another_paste_waits;
    if !can_ask {
        return refused_by_name(ops, &item, &refusal_message(refusal, ctx.lang), ctx);
    }
    if item.staging.is_some() {
        ops.staged_paste = item.staging;
    }
    ops.queue_mask = None;
    let opened = ops
        .show_transfer_dialog(item.kind, item.sources, item.target, (None, None))
        .map(OpsMessage::TransferDialog);
    if let Some(dialog) = ops.transfer_dialog.as_mut() {
        // The policy first: setting it forgets a "not enough space".
        dialog.set_policy(item.policy);
        dialog.refuse(refusal);
    }
    pause_queue_after_failure(ops, ctx.lang, (opened, Vec::new()))
}

/// Several jobs may have waited, so the error says which one did not start.
fn refused_by_name(
    ops: &mut Ops,
    item: &QueuedTransfer,
    reason: &str,
    ctx: &FlowCtx<'_>,
) -> Outcome {
    let error = actions(vec![Action::ShowError(format!(
        "{} \u{2192} {}: {reason}",
        names(&item.sources, ctx.lang),
        item.target.display()
    ))]);
    pause_queue_after_failure(ops, ctx.lang, error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archive_flow::archive_written;
    use crate::row_failure::RowFailure;
    use crate::state::{ArchiveWrite, ArchiveWriteKind};
    use crate::test_support::with_ctx;
    use crate::waiting_delete::{queued_delete_checked, unchanged_sources};

    fn queued_copy(from: &std::path::Path, to: &std::path::Path) -> Waiting {
        Waiting::Transfer(QueuedTransfer {
            kind: TransferKind::Copy,
            sources: vec![from.to_owned()],
            target: to.to_owned(),
            policy: Policy::Ask,
            targets: Vec::new(),
            facts: TransferFacts::default(),
            source_side: PanelSide::Left,
            staging: None,
        })
    }

    fn running_archive_write() -> Option<ArchiveWrite> {
        Some(ArchiveWrite {
            side: PanelSide::Left,
            archive: PathBuf::from("/x/a.zip"),
            what: ArchiveWriteKind::CopyIn,
        })
    }

    #[test]
    fn a_job_confirmed_while_one_runs_waits_and_is_announced() {
        let mut ops = Ops {
            archive_write: running_archive_write(),
            ..Ops::default()
        };
        let (_task, asked) = with_ctx(false, |ctx| {
            enqueue(&mut ops, queued_copy("/a".as_ref(), "/b".as_ref()), ctx)
        });
        assert_eq!(ops.waiting.len(), 1);
        assert!(matches!(asked.as_slice(), [Action::ShowNotice(_)]));
    }

    #[tokio::test]
    async fn nothing_starts_while_a_job_runs_and_the_next_starts_after_it() {
        let from = tempfile::tempdir().unwrap();
        let to = tempfile::tempdir().unwrap();
        let mut ops = Ops {
            archive_write: running_archive_write(),
            ..Ops::default()
        };
        ops.waiting.push_back(queued_copy(from.path(), to.path()));

        drop(with_ctx(false, |ctx| start_next_waiting(&mut ops, ctx)));
        assert_eq!(ops.waiting.len(), 1);
        assert!(ops.starting.is_none());

        ops.archive_write = None;
        drop(with_ctx(false, |ctx| start_next_waiting(&mut ops, ctx)));
        assert!(ops.waiting.is_empty());
        assert!(ops.starting.is_some());
    }

    #[test]
    fn a_conflict_is_asked_only_once_the_other_dialog_is_closed() {
        let transfer = crate::state::Transfer {
            kind: TransferKind::Copy,
            sources: vec![PathBuf::from("/a/x.txt")],
            target: PathBuf::from("/b"),
            names: Vec::new(),
            targets: Vec::new(),
        };
        let mut ops = Ops {
            transfer: Some(transfer.clone()),
            held_conflict: Some(crate::state::PendingConflict { transfer, index: 0 }),
            quit_dialog: true,
            ..Ops::default()
        };
        let (_task, asked) = with_ctx(false, |ctx| start_next_waiting(&mut ops, ctx));
        assert!(asked.is_empty(), "the focus of the open dialog stays");
        assert!(!ops.conflict_is_open());
        assert!(ops.has_work_left());

        ops.quit_dialog = false;
        drop(with_ctx(false, |ctx| start_next_waiting(&mut ops, ctx)));
        assert!(ops.conflict_is_open());
        assert!(ops.held_conflict.is_none());
    }

    #[test]
    fn an_open_conflict_holds_the_queue() {
        let mut ops = Ops {
            restore_conflict: Some(0),
            ..Ops::default()
        };
        ops.waiting
            .push_back(queued_copy("/a".as_ref(), "/b".as_ref()));
        drop(with_ctx(false, |ctx| start_next_waiting(&mut ops, ctx)));
        assert_eq!(ops.waiting.len(), 1);
    }

    #[tokio::test]
    async fn a_failed_recheck_shows_its_error_and_frees_the_queue() {
        let mut ops = Ops {
            starting: Some(queued_copy("/a".as_ref(), "/b".as_ref())),
            ..Ops::default()
        };
        ops.waiting
            .push_back(queued_copy("/c".as_ref(), "/d".as_ref()));

        let (_task, asked) = with_ctx(false, |ctx| {
            queued_checked(&mut ops, Err(Refusal::Missing), ctx)
        });

        assert!(
            matches!(asked.first(), Some(Action::ShowError(text)) if text.starts_with("a \u{2192} /b: "))
        );
        assert!(ops.starting.is_none());
        // The queue waits for the user after a job that did not start.
        assert!(ops.queue_is_paused());
        drop(with_ctx(false, |ctx| start_next_waiting(&mut ops, ctx)));
        assert_eq!(ops.waiting.len(), 1);
        // Once continued, the next one starts and does not clear the error.
        ops.queue_paused = false;
        let (_check, next) = with_ctx(false, |ctx| start_next_waiting(&mut ops, ctx));
        assert!(!next
            .iter()
            .any(|action| matches!(action, Action::ClearStatus)));
        assert!(ops.waiting.is_empty());
    }

    #[tokio::test]
    async fn a_queued_paste_without_room_comes_back_as_the_copy_dialog() {
        let staging = tempfile::tempdir().unwrap();
        let to = tempfile::tempdir().unwrap();
        let pasted = staging.path().join("pasted.txt");
        std::fs::write(&pasted, "text").unwrap();
        let refusal = Refusal::NoSpace { needed: 9, free: 1 };
        let Waiting::Transfer(copy) = queued_copy(&pasted, to.path()) else {
            panic!("a copy");
        };
        let mut ops = Ops {
            starting: Some(Waiting::Transfer(QueuedTransfer {
                staging: Some(staging),
                policy: Policy::Overwrite,
                ..copy
            })),
            ..Ops::default()
        };

        let (_task, asked) = with_ctx(false, |ctx| queued_checked(&mut ops, Err(refusal), ctx));

        assert!(asked.is_empty());
        let dialog = ops.transfer_dialog.as_ref().unwrap();
        assert_eq!(dialog.refusal(), Some(refusal));
        assert_eq!(
            dialog.policy(),
            Policy::Overwrite,
            "the chosen answer to same names stays"
        );
        assert_eq!(dialog.target_path(), to.path());
        assert!(pasted.exists(), "the only copy of the paste is kept");
    }

    #[test]
    fn a_job_without_room_is_named_while_another_dialog_is_up() {
        let mut ops = Ops {
            starting: Some(queued_copy("/a".as_ref(), "/b".as_ref())),
            quit_dialog: true,
            ..Ops::default()
        };
        let refusal = Refusal::NoSpace { needed: 9, free: 1 };
        let (_task, asked) = with_ctx(false, |ctx| queued_checked(&mut ops, Err(refusal), ctx));
        assert!(matches!(asked.as_slice(), [Action::ShowError(_)]));
        assert!(ops.transfer_dialog.is_none());
    }

    #[tokio::test]
    async fn a_queued_transfer_starts_without_clearing_the_error_before_it() {
        let to = tempfile::tempdir().unwrap();
        let archive = to.path().join("a.zip");
        ncrs_fs::archive::fixtures::write_archive(
            &archive,
            &[ncrs_fs::archive::fixtures::Item::File("a.txt", b"a")],
        );
        let mut ops = Ops {
            starting: Some(queued_copy("/a".as_ref(), &archive)),
            ..Ops::default()
        };

        let (_task, asked) = with_ctx(false, |ctx| queued_checked(&mut ops, Ok(archive), ctx));

        assert!(ops.archive_write.is_some(), "the job started");
        assert!(!asked
            .iter()
            .any(|action| matches!(action, Action::ClearStatus)));
    }

    #[test]
    fn a_job_being_checked_does_not_start_once_the_queue_was_dropped() {
        let mut ops = Ops {
            starting: Some(queued_copy("/a".as_ref(), "/b".as_ref())),
            ..Ops::default()
        };
        ops.waiting
            .push_back(queued_copy("/c".as_ref(), "/d".as_ref()));

        ops.drop_waiting();
        let (_task, asked) = with_ctx(false, |ctx| {
            queued_checked(&mut ops, Ok(PathBuf::from("/b")), ctx)
        });

        assert!(asked.is_empty());
        assert!(!ops.has_work_left());
        assert!(ops.transfer.is_none());
    }

    #[tokio::test]
    async fn start_anyway_still_holds_after_waiting() {
        let mut ops = Ops {
            archive_write: running_archive_write(),
            ..Ops::default()
        };
        let facts = TransferFacts {
            skip_space: true,
            // More than any disk has, so the check would refuse.
            scan: Some(crate::transfer::Scan {
                bytes: u64::MAX,
                ..crate::transfer::Scan::default()
            }),
            ..TransferFacts::default()
        };
        let from = tempfile::tempdir().unwrap();
        let to = tempfile::tempdir().unwrap();
        let file = from.path().join("a.txt");
        std::fs::write(&file, "a").unwrap();
        drop(with_ctx(false, |ctx| {
            crate::transfer_flow::start_validated_transfer_with(
                &mut ops,
                TransferKind::Copy,
                (vec![file], to.path().to_owned()),
                Policy::Ask,
                facts,
                ctx,
            )
        }));
        let Some(Waiting::Transfer(waiting)) = ops.waiting.pop_front() else {
            panic!("the copy waits");
        };

        check_queued(&waiting).unwrap();
        let unconfirmed = QueuedTransfer {
            facts: TransferFacts {
                skip_space: false,
                ..facts
            },
            ..waiting
        };
        assert!(matches!(
            check_queued(&unconfirmed),
            Err(Refusal::NoSpace { .. })
        ));
    }

    #[test]
    fn a_drop_does_not_take_the_folder_of_a_paste() {
        let staging = tempfile::tempdir().unwrap();
        let pasted = staging.path().join("pasted.txt");
        let mut ops = Ops {
            staged_paste: Some(staging),
            ..Ops::default()
        };
        assert!(ops.take_staging_of(&[PathBuf::from("/a/x")]).is_none());
        assert!(ops.take_staging_of(&[pasted]).is_some());
        assert!(ops.staged_paste.is_none());
    }

    /// Answers the recheck that `start_next_waiting` left on the blocking pool, as the app would.
    fn settle_delete_check(ops: &mut Ops, ctx: &FlowCtx<'_>) -> Outcome {
        let Some(Waiting::Delete {
            deletion,
            identities,
            ..
        }) = ops.starting.as_ref()
        else {
            panic!("no delete is being started");
        };
        let unchanged = unchanged_sources(&deletion.sources, identities);
        queued_delete_checked(ops, &unchanged, ctx)
    }

    fn queued_delete(sources: Vec<PathBuf>) -> Waiting {
        Waiting::Delete {
            identities: sources
                .iter()
                .map(|path| SourceIdentity::of(path))
                .collect(),
            deletion: Deletion {
                sources,
                permanent: true,
                side: PanelSide::Left,
            },
            archive: None,
        }
    }

    #[test]
    fn aborting_the_running_job_holds_the_waiting_ones_until_continued() {
        let from = tempfile::tempdir().unwrap();
        let to = tempfile::tempdir().unwrap();
        let mut ops = Ops {
            archive_write: running_archive_write(),
            ..Ops::default()
        };
        ops.waiting.push_back(queued_copy(from.path(), to.path()));

        let (_task, asked) = with_ctx(true, |ctx| crate::abort::abort_running(&mut ops, ctx));

        assert!(ops.archive_write.is_none());
        assert_eq!(ops.waiting.len(), 1);
        assert!(ops.queue_is_paused());
        assert!(asked
            .iter()
            .any(|action| matches!(action, Action::ShowNotice(_))));
        drop(with_ctx(false, |ctx| start_next_waiting(&mut ops, ctx)));
        assert_eq!(ops.waiting.len(), 1, "nothing starts by itself");
        assert!(ops.starting.is_none());
    }

    #[test]
    fn a_waiting_permanent_delete_does_not_start_after_an_aborted_job() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("keep.txt");
        std::fs::write(&file, "x").unwrap();
        let mut ops = Ops {
            archive_write: running_archive_write(),
            ..Ops::default()
        };
        ops.waiting.push_back(queued_delete(vec![file.clone()]));

        drop(with_ctx(true, |ctx| {
            crate::abort::abort_running(&mut ops, ctx)
        }));
        drop(with_ctx(false, |ctx| start_next_waiting(&mut ops, ctx)));

        assert!(ops.deleting.is_none(), "the delete did not start");
        assert_eq!(ops.waiting.len(), 1);
        assert!(file.exists());
    }

    #[test]
    fn a_job_that_ends_with_an_error_holds_the_queue() {
        let mut ops = Ops {
            archive_write: running_archive_write(),
            generation: 3,
            ..Ops::default()
        };
        ops.waiting
            .push_back(queued_delete(vec![PathBuf::from("/x/keep.txt")]));

        drop(with_ctx(false, |ctx| {
            archive_written(
                &mut ops,
                3,
                Err(RowFailure::Other("disk full".to_owned())),
                ctx,
            )
        }));
        assert!(ops.queue_is_paused());
        drop(with_ctx(false, |ctx| start_next_waiting(&mut ops, ctx)));
        assert!(ops.deleting.is_none());
        assert_eq!(ops.waiting.len(), 1);
    }

    #[test]
    fn a_failed_delete_row_holds_the_queue() {
        let mut ops = Ops {
            deleting: Some(Deletion {
                sources: vec![PathBuf::from("/x/a")],
                permanent: true,
                side: PanelSide::Left,
            }),
            ..Ops::default()
        };
        ops.waiting
            .push_back(queued_copy("/a".as_ref(), "/b".as_ref()));
        let generation = ops.generation;

        drop(with_ctx(false, |ctx| {
            crate::delete_flow::delete_row_done(
                &mut ops,
                Err("read-only".to_owned()),
                0,
                generation,
                ctx,
            )
        }));

        assert!(ops.queue_is_paused());
        drop(with_ctx(false, |ctx| start_next_waiting(&mut ops, ctx)));
        assert_eq!(ops.waiting.len(), 1);
    }

    #[tokio::test]
    async fn a_job_that_ends_well_lets_the_next_one_start() {
        let from = tempfile::tempdir().unwrap();
        let to = tempfile::tempdir().unwrap();
        let mut ops = Ops {
            archive_write: running_archive_write(),
            generation: 3,
            ..Ops::default()
        };
        ops.waiting.push_back(queued_copy(from.path(), to.path()));

        drop(with_ctx(false, |ctx| {
            archive_written(
                &mut ops,
                3,
                Ok(ncrs_fs::archive::WriteReport::default()),
                ctx,
            )
        }));
        assert!(!ops.queue_is_paused());
        drop(with_ctx(false, |ctx| start_next_waiting(&mut ops, ctx)));
        assert!(ops.waiting.is_empty());
    }

    #[tokio::test]
    async fn continuing_starts_the_next_job_and_clears_the_hold() {
        let from = tempfile::tempdir().unwrap();
        let to = tempfile::tempdir().unwrap();
        let mut ops = Ops {
            queue_paused: true,
            ..Ops::default()
        };
        ops.waiting.push_back(queued_copy(from.path(), to.path()));
        drop(with_ctx(false, |ctx| {
            crate::queue::update_queue(&mut ops, crate::queue::QueueMessage::Open, ctx)
        }));

        drop(with_ctx(false, |ctx| {
            crate::queue::update_queue(&mut ops, crate::queue::QueueMessage::Continue, ctx)
        }));

        assert!(!ops.queue_paused);
        assert!(ops.waiting.is_empty());
        assert!(ops.starting.is_some(), "the next job is being started");
    }

    #[test]
    fn the_hold_ends_when_nothing_waits_any_more() {
        let mut ops = Ops {
            queue_paused: true,
            ..Ops::default()
        };
        ops.waiting
            .push_back(queued_copy("/a".as_ref(), "/b".as_ref()));
        ops.drop_waiting();
        assert!(!ops.queue_paused);

        // A stale hold of an emptied queue does not catch the next job.
        ops.queue_paused = true;
        drop(with_ctx(false, |ctx| {
            enqueue(&mut ops, queued_copy("/a".as_ref(), "/b".as_ref()), ctx)
        }));
        assert!(!ops.queue_is_paused());
    }

    #[tokio::test]
    async fn a_queued_delete_leaves_out_a_source_replaced_after_confirming() {
        let folder = tempfile::tempdir().unwrap();
        let replaced = folder.path().join("replaced.txt");
        let same = folder.path().join("same.txt");
        std::fs::write(&replaced, "old").unwrap();
        std::fs::write(&same, "same").unwrap();
        let mut ops = Ops {
            archive_write: running_archive_write(),
            delete_dialog: Some(Deletion {
                sources: vec![replaced.clone(), same.clone()],
                permanent: true,
                side: PanelSide::Left,
            }),
            ..Ops::default()
        };
        drop(with_ctx(false, |ctx| {
            crate::delete_flow::confirm_delete(&mut ops, ctx)
        }));
        assert_eq!(ops.waiting.len(), 1);
        std::fs::remove_file(&replaced).unwrap();
        std::fs::write(&replaced, "something else entirely").unwrap();
        ops.archive_write = None;

        drop(with_ctx(false, |ctx| start_next_waiting(&mut ops, ctx)));
        assert!(
            ops.deleting.is_none(),
            "the check runs off the UI thread first"
        );
        let (_task, asked) = with_ctx(false, |ctx| settle_delete_check(&mut ops, ctx));

        let deleting = ops.deleting.as_ref().expect("the delete started");
        assert_eq!(deleting.sources, vec![same]);
        assert!(asked.iter().any(
            |action| matches!(action, Action::ShowNotice(text) if text.contains("replaced.txt"))
        ));
    }

    #[tokio::test]
    async fn a_queued_delete_of_unchanged_sources_deletes_them_all() {
        let folder = tempfile::tempdir().unwrap();
        let first = folder.path().join("a.txt");
        let second = folder.path().join("b.txt");
        std::fs::write(&first, "a").unwrap();
        std::fs::write(&second, "b").unwrap();
        let mut ops = Ops::default();
        ops.waiting
            .push_back(queued_delete(vec![first.clone(), second.clone()]));

        drop(with_ctx(false, |ctx| start_next_waiting(&mut ops, ctx)));
        let (_task, asked) = with_ctx(false, |ctx| settle_delete_check(&mut ops, ctx));

        assert!(ops.starting.is_none());
        assert_eq!(ops.deleting.unwrap().sources, vec![first, second]);
        assert!(!asked
            .iter()
            .any(|action| matches!(action, Action::ShowNotice(_))));
    }

    #[tokio::test]
    async fn a_queued_delete_of_only_changed_sources_starts_nothing_and_goes_on() {
        let folder = tempfile::tempdir().unwrap();
        let gone = folder.path().join("gone.txt");
        std::fs::write(&gone, "a").unwrap();
        let mut ops = Ops::default();
        ops.waiting.push_back(queued_delete(vec![gone.clone()]));
        ops.waiting
            .push_back(queued_copy("/a".as_ref(), "/b".as_ref()));
        std::fs::remove_file(&gone).unwrap();

        drop(with_ctx(false, |ctx| start_next_waiting(&mut ops, ctx)));
        let (_task, asked) = with_ctx(false, |ctx| settle_delete_check(&mut ops, ctx));

        assert!(ops.deleting.is_none());
        assert!(ops.waiting.is_empty(), "the next job was taken");
        assert!(ops.starting.is_some());
        assert!(asked
            .iter()
            .any(|action| matches!(action, Action::ShowNotice(text) if text.contains("gone.txt"))));
    }

    #[tokio::test]
    async fn a_check_answer_that_no_delete_waits_for_changes_nothing() {
        let mut ops = Ops::default();
        let (_task, asked) = with_ctx(false, |ctx| queued_delete_checked(&mut ops, &[true], ctx));
        assert!(ops.deleting.is_none() && ops.starting.is_none());
        assert!(asked.is_empty());
    }

    #[tokio::test]
    async fn a_queued_pack_is_checked_again_before_it_starts() {
        let folder = tempfile::tempdir().unwrap();
        let archive = folder.path().join("out.zip");
        let mut ops = Ops::default();
        ops.waiting.push_back(Waiting::Pack(PackRequest {
            archive: archive.clone(),
            sources: vec![folder.path().join("a.txt")],
            keep_under: None,
            target_side: PanelSide::Left,
            skip_space: false,
        }));
        drop(with_ctx(false, |ctx| start_next_waiting(&mut ops, ctx)));
        assert!(matches!(ops.starting, Some(Waiting::Pack(_))));

        let (_task, asked) = with_ctx(false, |ctx| {
            queued_pack_checked(&mut ops, Err(PromptProblem::ArchiveExists), ctx)
        });

        assert!(ops.starting.is_none());
        assert!(ops.archive_write.is_none(), "the pack did not start");
        assert!(matches!(asked.first(), Some(Action::ShowError(text)) if text.contains("out.zip")));
    }

    #[test]
    fn a_queued_paste_keeps_its_staging_folder() {
        let staging = tempfile::tempdir().unwrap();
        let staged = staging.path().to_owned();
        let mut ops = Ops {
            archive_write: running_archive_write(),
            staged_paste: Some(staging),
            ..Ops::default()
        };
        drop(with_ctx(false, |ctx| {
            crate::transfer_flow::start_validated_transfer(
                &mut ops,
                TransferKind::Copy,
                vec![staged.join("pasted.txt")],
                PathBuf::from("/b"),
                Policy::Ask,
                ctx,
            )
        }));
        assert_eq!(ops.waiting.len(), 1);
        assert!(staged.exists());
        // A second paste staging in between must not drop it.
        ops.staged_paste = None;
        assert!(staged.exists());
    }
}

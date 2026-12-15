//! The queue of confirmed jobs: what is confirmed while another job runs waits
//! here and starts, in order, when the running one is over.

use std::path::PathBuf;

use ncrs_core::{PanelSide, TransferKind};
use ncrs_i18n::Msg;

use crate::action::Action;
use crate::archive_flow::{run_extract_here, run_pack, PackRequest};
use crate::checked_flow::off_the_ui_thread;
use crate::ctx::FlowCtx;
use crate::delete_flow::{actions, idle, start_delete, Outcome};
use crate::message::OpsMessage;
use crate::queue::view::names;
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
    },
    Delete {
        deletion: Deletion,
        /// The archive the entries are deleted from, resolved when confirmed.
        archive: Option<PathBuf>,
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
    }

    /// Whether a job confirmed now goes behind others: something runs, waits
    /// or is being checked for its start.
    pub fn must_queue(&self, ctx: &FlowCtx<'_>) -> bool {
        self.is_running(ctx) || !self.waiting.is_empty() || self.starting.is_some()
    }
}

/// Puts `job` at the back and tells the user it waits.
pub fn enqueue(ops: &mut Ops, job: Waiting, ctx: &FlowCtx<'_>) -> Outcome {
    ops.waiting.push_back(job);
    actions(vec![Action::ShowNotice(
        ctx.lang.text(Msg::StatusJobQueued).to_owned(),
    )])
}

/// The one place that moves the queue on: asks the question a transfer is held
/// at, else starts the next waiting job. Does nothing while a job runs, a
/// conflict is open or the previous start is still being checked.
pub fn start_next_waiting(ops: &mut Ops, ctx: &FlowCtx<'_>) -> Outcome {
    if ops.held_conflict.is_some() {
        return ask_held_conflict(ops);
    }
    if ops.waiting.is_empty()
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
        Waiting::Pack(request) => without_clear_status(run_pack(ops, request, ctx)),
        Waiting::Extract { archives, side } => {
            without_clear_status(run_extract_here(ops, archives, side, ctx))
        }
        Waiting::Delete { deletion, archive } => {
            without_clear_status(start_delete(ops, deletion, archive, ctx))
        }
    }
}

/// A job that starts by itself must not wipe the error of the one before it.
fn without_clear_status((task, mut asked): Outcome) -> Outcome {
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
        return refused_by_name(&item, &unreachable, ctx);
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
        return refused_by_name(&item, &refusal_message(refusal, ctx.lang), ctx);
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
    (opened, Vec::new())
}

/// Several jobs may have waited, so the error says which one did not start.
fn refused_by_name(item: &QueuedTransfer, reason: &str, ctx: &FlowCtx<'_>) -> Outcome {
    actions(vec![Action::ShowError(format!(
        "{} \u{2192} {}: {reason}",
        names(&item.sources, ctx.lang),
        item.target.display()
    ))])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{ArchiveWrite, ArchiveWriteKind};
    use crate::test_support::with_ctx;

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
            matches!(asked.as_slice(), [Action::ShowError(text)] if text.starts_with("a \u{2192} /b: "))
        );
        assert!(ops.starting.is_none());
        // The next one may start now; the error is not cleared by it.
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

    #[test]
    fn aborting_the_running_job_leaves_the_waiting_ones() {
        let from = tempfile::tempdir().unwrap();
        let to = tempfile::tempdir().unwrap();
        let mut ops = Ops {
            archive_write: running_archive_write(),
            ..Ops::default()
        };
        ops.waiting.push_back(queued_copy(from.path(), to.path()));

        drop(with_ctx(false, |ctx| {
            crate::abort::abort_running(&mut ops, ctx)
        }));

        assert!(ops.archive_write.is_none());
        assert_eq!(ops.waiting.len(), 1);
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

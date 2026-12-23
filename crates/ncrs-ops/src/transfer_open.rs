//! The copy and move dialog: opening it, the counting it starts, its messages
//! and the check before Enter starts the transfer.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use iced::widget::operation;
use iced::Task;
use ncrs_core::TransferKind;
use ncrs_fs::remote::session::Pool;
use ncrs_fs::remote::RemotePath;
use ncrs_i18n::{Language, Msg};
use ncrs_ui_kit::focus::release_focus;

use crate::action::Action;
use crate::ctx::FlowCtx;
use crate::delete_flow::{actions, idle, Outcome};
use crate::message::{OpsMessage, TransferDialogMessage};
use crate::state::Ops;
use crate::transfer::space::{free_on_disk, validate_with_space};
use crate::transfer::view::{next_policy, TARGET_FIELD_ID};
use crate::transfer::{find_taken, scan, Refusal, Transfer, TransferDialog};
use crate::transfer_flow::start_transfer;

/// Counts what the selection of `dialog` holds. Nothing on a server is counted:
/// that would be a listing of the whole tree before the copy.
fn scan_task(dialog: &TransferDialog) -> Task<OpsMessage> {
    if dialog.counts_unknown() {
        return Task::none();
    }
    let sources = dialog.job.sources.clone();
    dialog.scanning.run(
        "scan",
        move |stop| scan(&sources, stop),
        |ops, found, _| {
            if let Some(open) = ops.transfer_dialog.as_mut() {
                open.job.scan = found;
            }
            idle()
        },
    )
}

/// Looks up which top-level names of the selection the typed target already has.
fn taken_names_task(dialog: &TransferDialog) -> Task<OpsMessage> {
    if dialog.involves_server() {
        return Task::none();
    }
    let (sources, target) = (dialog.job.sources.clone(), dialog.target_path());
    dialog.checking.run(
        "taken names",
        move |stop| find_taken(&sources, &target, stop),
        |ops, found, _| {
            if let Some(open) = ops.transfer_dialog.as_mut() {
                let (count, names) = found.unwrap_or_default();
                (open.taken, open.same_names) = (Some(count), names);
            }
            idle()
        },
    )
}

/// Asks the disk whether `job` may go to the target it names, off the UI thread.
pub fn check_target(job: &Transfer, stop: &AtomicBool) -> Result<PathBuf, Refusal> {
    validate_with_space(job, &free_on_disk, stop)
}

impl Ops {
    /// A dialog is open, so the copy and move dialog may not open. A running
    /// job is no reason: what is confirmed waits behind it.
    pub fn transfer_dialog_is_blocked(&self) -> bool {
        self.prompt.is_some()
            || self.conflict.is_some()
            || self.delete_dialog.is_some()
            || self.open_file_dialog.is_some()
            || self.quit_dialog
            || self.transfer_dialog.is_some()
    }

    /// Shows `dialog` with the cursor in the target field and starts the counting.
    pub fn show_transfer_dialog(&mut self, dialog: TransferDialog) -> Task<OpsMessage> {
        let opened = Task::batch([
            scan_task(&dialog),
            taken_names_task(&dialog),
            operation::focus(TARGET_FIELD_ID).chain(operation::move_cursor_to_end(TARGET_FIELD_ID)),
        ]);
        self.transfer_dialog = Some(dialog);
        opened
    }
}

/// A message of the copy and move dialog.
pub fn update_transfer_dialog(ops: &mut Ops, message: TransferDialogMessage) -> Outcome {
    let Some(dialog) = ops.transfer_dialog.as_mut() else {
        return idle();
    };
    let (kind, policy) = (dialog.job.kind, dialog.job.on_conflict);
    match message {
        TransferDialogMessage::TargetInput(typed) => {
            dialog.type_target(typed);
            return (taken_names_task(dialog), Vec::new());
        }
        TransferDialogMessage::SetKind(chosen) => dialog.change(chosen, policy),
        TransferDialogMessage::ToggleKind => {
            let other = match kind {
                TransferKind::Copy => TransferKind::Move,
                TransferKind::Move => TransferKind::Copy,
            };
            dialog.change(other, policy);
        }
        TransferDialogMessage::SetPolicy(chosen) => dialog.change(kind, chosen),
        TransferDialogMessage::NextPolicy => dialog.change(kind, next_policy(policy)),
        TransferDialogMessage::Cancel => {
            ops.transfer_dialog = None;
            return (release_focus(), Vec::new());
        }
        TransferDialogMessage::Confirm => {
            let asked = Transfer {
                target: dialog.target_path(),
                // Enter on a shown "not enough space" starts anyway.
                skip_space: dialog.lacks_space(),
                ..dialog.job.clone()
            };
            let check = dialog.checking.run(
                "transfer target",
                move |stop| check_target(&asked, stop),
                move |state, result, ctx| {
                    transfer_checked(state, kind, result.unwrap_or(Err(Refusal::Unreadable)), ctx)
                },
            );
            return (check, Vec::new());
        }
    }
    idle()
}

/// The check of the target is back: starts the transfer or shows the refusal.
/// An answer for the other kind, chosen meanwhile, is dropped.
fn transfer_checked(
    ops: &mut Ops,
    kind: TransferKind,
    result: Result<PathBuf, Refusal>,
    ctx: &FlowCtx<'_>,
) -> Outcome {
    let Some(dialog) = ops
        .transfer_dialog
        .as_mut()
        .filter(|open| open.job.kind == kind)
    else {
        return idle();
    };
    let target = match result {
        Ok(target) => target,
        Err(refusal) => {
            dialog.refusal = Some(refusal);
            return idle();
        }
    };
    if let Some(refusal) = unreachable_server_text(ctx.remote, &target, ctx.lang) {
        return actions(vec![Action::ShowError(refusal)]);
    }
    let job = Transfer {
        skip_space: dialog.lacks_space(),
        same_names: dialog.same_names.len(),
        target,
        ..std::mem::take(&mut dialog.job)
    };
    ops.transfer_dialog = None;
    let (started, asked) = start_transfer(ops, job, ctx);
    (Task::batch([release_focus(), started]), asked)
}

/// What to tell the user when `target` is on a server that is not connected;
/// `None` when it is reachable.
pub fn unreachable_server_text(remote: &Pool, target: &Path, lang: Language) -> Option<String> {
    let place = RemotePath::parse(target)?;
    let server = place.server();
    (!remote.is_connected(server))
        .then(|| lang.fill(Msg::ErrorRemoteDisconnected, &[("server", server)]))
}

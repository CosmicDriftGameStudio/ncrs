//! What Enter asks of the file system before a job may start, run on the
//! blocking pool so a slow mount cannot freeze the window: the check of files
//! from outside the panels, of the archive a pack would write, and the write of a
//! pasted picture or text. The answers come back as [`OpsMessage`]s and go
//! through [`update_checked`].

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use iced::Task;
use ncrs_core::TransferKind;
use ncrs_i18n::Msg;

use crate::action::Action;
use crate::archive_flow::start_pack;
use crate::background::background;
use crate::clipboard_paste::PastedContent;
use crate::ctx::FlowCtx;
use crate::delete_flow::{actions, idle, with_front, Outcome};
use crate::message::OpsMessage;
use crate::prompt::{PromptKind, PromptProblem};
use crate::state::Ops;
use crate::transfer::view::refusal_message;
use crate::transfer::{Refusal, Transfer, TransferDialog};
use crate::transfer_flow::start_transfer;
use crate::transfer_open::{check_target, unreachable_server_text};

/// Checks `paths` for a copy into `target`; [`external_checked`] starts it.
pub fn check_external_copy(paths: Vec<PathBuf>, target: PathBuf) -> Task<OpsMessage> {
    let copy = Transfer::new(TransferKind::Copy, paths, target);
    let checked = copy.clone();
    background(
        "external files",
        move || check_target(&checked, &AtomicBool::new(false)),
        move |ops, result, ctx| {
            external_checked(ops, copy, result.unwrap_or(Err(Refusal::Unreadable)), ctx)
        },
    )
}

/// The check of files that came from outside the panels is back.
fn external_checked(
    ops: &mut Ops,
    mut copy: Transfer,
    result: Result<PathBuf, Refusal>,
    ctx: &FlowCtx<'_>,
) -> Outcome {
    // A paste that does not start takes the file it staged with it.
    copy.staging = ops.take_staging_of(&copy.sources).map(Arc::new);
    if ops.transfer_into_panel_is_blocked() {
        let text = ctx.lang.text(Msg::StatusDropBusy).to_owned();
        return actions(vec![Action::ShowNotice(text)]);
    }
    let target = match result {
        Ok(target) => target,
        // The need is an estimate: names the target already has count in full.
        // So the copy dialog shows the numbers and offers to start anyway.
        Err(refusal @ Refusal::NoSpace { .. }) => {
            let opened = ops.show_transfer_dialog(TransferDialog {
                refusal: Some(refusal),
                ..TransferDialog::new(copy)
            });
            return (opened, vec![Action::ClearStatus]);
        }
        Err(refusal) => {
            let text = refusal_message(refusal, ctx.lang);
            return actions(vec![Action::ShowError(text)]);
        }
    };
    if let Some(unreachable) = unreachable_server_text(ctx.remote, &target, ctx.lang) {
        return actions(vec![Action::ShowError(unreachable)]);
    }
    let started = start_transfer(ops, Transfer { target, ..copy }, ctx);
    with_front(Action::ClearStatus, started)
}

/// Enter in the pack prompt, once its name passed the checks that need no
/// disk: asks the disk about the archive to write.
pub fn check_pack_target(ops: &mut Ops) -> Outcome {
    let Some(prompt) = ops.prompt.as_ref().filter(|prompt| !prompt.busy()) else {
        return idle();
    };
    let check = prompt.pack_target_check();
    let request_id = ops.prompt_request_id.wrapping_add(1);
    ops.prompt_request_id = request_id;
    ops.set_prompt_busy(true);
    let task = background(
        "archive to pack",
        move || check.run(),
        move |state, done, ctx| {
            let result = done.unwrap_or(Err(PromptProblem::ArchiveFolderMissing));
            pack_checked(state, request_id, result, ctx)
        },
    );
    (task, Vec::new())
}

/// The check of the archive a pack would write is back.
pub fn pack_checked(
    ops: &mut Ops,
    request_id: u64,
    result: Result<(), PromptProblem>,
    ctx: &FlowCtx<'_>,
) -> Outcome {
    let is_open_pack_prompt = ops
        .prompt
        .as_ref()
        .is_some_and(|prompt| prompt.kind() == PromptKind::Pack);
    if !ops.is_current_prompt_request(request_id) || !is_open_pack_prompt {
        return idle();
    }
    ops.set_prompt_busy(false);
    if let Err(problem) = result {
        if let Some(prompt) = ops.prompt.as_mut() {
            prompt.set_validation_error(problem);
        }
        return idle();
    }
    let Some(request) = ops.take_pack_request() else {
        return idle();
    };
    start_pack(ops, request, ctx)
}

/// Enter in the paste prompt: writes the picture or text under the name
/// typed into a private folder. [`paste_staged`] copies the file on.
pub fn stage_paste(ops: &mut Ops) -> Outcome {
    let Some((prompt, pasted_bytes)) = ops.prompt.as_ref().zip(
        ops.pending_paste
            .as_ref()
            .and_then(PastedContent::file_bytes),
    ) else {
        return idle();
    };
    if prompt.busy() {
        return idle();
    }
    let (name, bytes) = (prompt.name().trim().to_owned(), pasted_bytes.to_vec());
    let folder = match tempfile::Builder::new().prefix("ncrs-paste-").tempdir() {
        Ok(folder) => folder,
        Err(error) => {
            ops.set_prompt_error_text(&error.to_string());
            return idle();
        }
    };
    let file = folder.path().join(name);
    ops.staged_paste = Some(folder);
    ops.set_prompt_busy(true);
    let request_id = ops.prompt_request_id.wrapping_add(1);
    ops.prompt_request_id = request_id;
    let task = background(
        "pasted file",
        move || {
            std::fs::write(&file, bytes)
                .map(|()| file)
                .map_err(|error| error.to_string())
        },
        move |state, done, _| paste_staged(state, request_id, done.unwrap_or(Err(String::new()))),
    );
    (task, Vec::new())
}

/// The pasted picture or text is written, or writing it failed.
pub fn paste_staged(ops: &mut Ops, request_id: u64, result: Result<PathBuf, String>) -> Outcome {
    if !ops.is_current_prompt_request(request_id) {
        return idle();
    }
    let Some(parent) = ops
        .prompt
        .as_ref()
        .filter(|prompt| prompt.kind() == PromptKind::Paste)
        .map(|prompt| prompt.parent().to_path_buf())
    else {
        // The prompt was dismissed while the file was written.
        ops.staged_paste = None;
        return idle();
    };
    match result {
        Ok(file) => {
            ops.prompt = None;
            ops.pending_paste = None;
            (check_external_copy(vec![file], parent), Vec::new())
        }
        Err(reason) => {
            ops.staged_paste = None;
            ops.set_prompt_busy(false);
            ops.set_prompt_error_text(&reason);
            idle()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::TransferDialogMessage;
    use crate::test_support::with_ctx;

    #[tokio::test]
    async fn a_drop_without_room_opens_the_copy_dialog_which_can_start_anyway() {
        let from = tempfile::tempdir().unwrap();
        let to = tempfile::tempdir().unwrap();
        let file = from.path().join("big.bin");
        std::fs::write(&file, "big").unwrap();
        let mut ops = Ops::default();
        let refusal = Refusal::NoSpace { needed: 9, free: 1 };

        let (_task, asked) = with_ctx(false, |ctx| {
            external_checked(
                &mut ops,
                Transfer::new(TransferKind::Copy, vec![file.clone()], to.path().to_owned()),
                Err(refusal),
                ctx,
            )
        });

        let dialog = ops.transfer_dialog.as_ref().unwrap();
        assert_eq!(dialog.job.sources, [file]);
        assert_eq!(dialog.target_path(), to.path());
        assert_eq!(dialog.refusal, Some(refusal));
        assert!(!asked
            .iter()
            .any(|action| matches!(action, Action::ShowError(_))));
    }

    #[tokio::test]
    async fn a_paste_without_room_is_asked_again_as_a_move_and_removed_on_cancel() {
        let staging = tempfile::tempdir().unwrap();
        let folder = staging.path().to_owned();
        let pasted = folder.join("pasted.txt");
        std::fs::write(&pasted, "text").unwrap();
        let to = tempfile::tempdir().unwrap();
        let mut ops = Ops {
            staged_paste: Some(staging),
            ..Ops::default()
        };
        let refusal = Refusal::NoSpace { needed: 9, free: 1 };
        drop(with_ctx(false, |ctx| {
            external_checked(
                &mut ops,
                Transfer::new(TransferKind::Copy, vec![pasted], to.path().to_owned()),
                Err(refusal),
                ctx,
            )
        }));
        let mut send = |message| {
            drop(crate::transfer_open::update_transfer_dialog(
                &mut ops, message,
            ));
            ops.transfer_dialog.as_ref().map(|dialog| dialog.refusal)
        };

        assert_eq!(send(TransferDialogMessage::ToggleKind), Some(None));
        assert!(folder.exists());
        assert_eq!(send(TransferDialogMessage::Cancel), None);
        assert!(!folder.exists());
    }
}

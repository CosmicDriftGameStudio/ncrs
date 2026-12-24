//! F5: handing over the attachments of the marked mails, and the answer to a name already taken.

use iced::Task;
use ncrs_i18n::Msg;
use ncrs_ui_kit::page::question::Question;

use super::{ask, nothing, Outcome};
use crate::action::Action;
use crate::ctx::Ctx;
use crate::source::{AttachmentItem, MailItem, MailRef};
use crate::state::{
    ConfirmPurpose, DeleteAsk, MovePicker, PickerPurpose, SaveAsk, SaveConflict, State,
    CONFLICT_ALL, CONFLICT_CANCEL, CONFLICT_CHOICES, CONFLICT_REPLACE, CONFLICT_SKIP,
};

/// The dialog that asks what to do with the file that is there already; the entries follow the
/// buttons of the dialog, the last one is its "for all files" box. The answer holds for the first
/// clashing file or, with the box ticked, for every one that is left.
fn conflict_picker(conflict: SaveConflict, cursor: usize) -> MovePicker {
    let folders = [
        CONFLICT_CANCEL,
        CONFLICT_SKIP,
        CONFLICT_REPLACE,
        CONFLICT_ALL,
    ]
    .into_iter()
    .map(|key| (key.to_owned(), String::new()))
    .collect();
    MovePicker {
        purpose: PickerPurpose::SaveConflict(conflict),
        folders,
        cursor,
    }
}

/// Left, Right and Tab walk the three buttons of the dialog and wrap; from the box they go
/// back to the first or the last button.
pub(in crate::update) fn conflict_side(state: &mut State, forwards: bool) -> Outcome {
    if let Some(picker) = state.move_picker.as_mut() {
        if matches!(picker.purpose, PickerPurpose::SaveConflict(_)) {
            let buttons = CONFLICT_CHOICES;
            picker.cursor = match (picker.cursor >= buttons, forwards) {
                (true, true) => 0,
                (true, false) => buttons - 1,
                (false, true) => (picker.cursor + 1) % buttons,
                (false, false) => (picker.cursor + buttons - 1) % buttons,
            };
        }
    }
    nothing()
}

/// Space ticks "for all files" and leaves the focused button where it is.
pub(in crate::update) fn conflict_toggle_all(state: &mut State) -> Outcome {
    if let Some(MovePicker {
        purpose: PickerPurpose::SaveConflict(conflict),
        ..
    }) = state.move_picker.as_mut()
    {
        conflict.for_all = !conflict.for_all;
    }
    nothing()
}

pub(in crate::update) fn resolve_conflict(
    state: &mut State,
    mut conflict: SaveConflict,
    choice: &str,
) -> Outcome {
    if choice == CONFLICT_CANCEL {
        return nothing();
    }
    if choice == CONFLICT_ALL {
        conflict.for_all = !conflict.for_all;
        let last = CONFLICT_CHOICES;
        state.move_picker = Some(conflict_picker(conflict, last));
        return nothing();
    }
    let decided = if conflict.for_all {
        conflict.clashing_parts.len()
    } else {
        1
    };
    let decided_parts: Vec<String> = conflict.clashing_parts.drain(..decided).collect();
    let decided_files: Vec<std::path::PathBuf> = conflict.existing.drain(..decided).collect();
    match choice {
        CONFLICT_REPLACE => conflict.replace.extend(decided_files),
        CONFLICT_SKIP => conflict.skipped.extend(decided_parts),
        _ => {}
    }
    if !conflict.clashing_parts.is_empty() {
        state.move_picker = Some(conflict_picker(conflict, 0));
        return nothing();
    }
    let SaveConflict {
        mail,
        parts,
        replace,
        skipped,
        ..
    } = conflict;
    let kept_parts: Vec<String> = parts
        .into_iter()
        .filter(|part| !skipped.contains(part))
        .collect();
    if kept_parts.is_empty() {
        return nothing();
    }
    ask(Action::SaveAttachments {
        mail,
        parts: kept_parts,
        replace,
    })
}

/// F5 in the list: asks first which attachments of `mails` go where.
pub(in crate::update) fn ask_save(state: &mut State, mails: &[MailItem], ctx: &Ctx) -> Outcome {
    let known_parts = match mails {
        [mail] => state
            .body_of(mail.id)
            .map(|body| usable_parts(&body.attachments)),
        _ => None,
    };
    ask_copy(state, mails, known_parts, ctx)
}

/// F5 in the preview: the attachment under the cursor is meant.
pub(in crate::update) fn ask_save_one(state: &mut State, ctx: &Ctx) -> Outcome {
    let Some(mail) = state.current().cloned() else {
        return nothing();
    };
    let chosen = state
        .body()
        .and_then(|body| body.attachments.get(state.attachment_cursor))
        .map(|attachment| usable_parts(std::slice::from_ref(attachment)))
        .unwrap_or_default();
    ask_copy(state, &[mail], Some(chosen), ctx)
}

fn usable_parts(attachments: &[AttachmentItem]) -> Vec<String> {
    attachments
        .iter()
        .filter(|attachment| attachment.problem.is_none())
        .map(|attachment| attachment.part.clone())
        .collect()
}

/// `known_parts`: the parts of the one mail, `None` for every attachment of every mail.
fn ask_copy(
    state: &mut State,
    mails: &[MailItem],
    known_parts: Option<Vec<String>>,
    ctx: &Ctx,
) -> Outcome {
    let Some(folder) = ctx.save_folder.clone().filter(|_| !mails.is_empty()) else {
        return nothing();
    };
    let with_files: Vec<&MailItem> = mails
        .iter()
        .filter(|item| mails.len() == 1 || (item.attachments > 0 && item.gone_since.is_none()))
        .collect();
    let files = known_parts.as_ref().map_or_else(
        || {
            with_files
                .iter()
                .map(|item| item.attachments as usize)
                .sum()
        },
        Vec::len,
    );
    let Some(first) = with_files.first().filter(|_| files > 0) else {
        state.notice = Some(ctx.lang.text(Msg::MailViewNoAttachmentsToSave).to_owned());
        return nothing();
    };
    state.confirm = Some(DeleteAsk {
        mails: with_files.iter().map(|item| item.reference()).collect(),
        subject: first.subject.clone(),
        account_label: first.account_label.clone(),
        question: Question::undoable(),
        purpose: ConfirmPurpose::SaveAttachments(SaveAsk {
            folder,
            files,
            parts: known_parts.unwrap_or_default(),
        }),
    });
    nothing()
}

/// The answer "Copy" of the question of F5: several mails hand over everything; one mail hands
/// over its parts, and asks first when a file with the name of one is in the folder already.
pub(in crate::update) fn save_confirmed(
    state: &mut State,
    mails: Vec<MailRef>,
    save: SaveAsk,
) -> Outcome {
    let [mail] = mails.as_slice() else {
        let actions = mails
            .into_iter()
            .map(|mail| Action::SaveAttachments {
                mail,
                parts: Vec::new(),
                replace: Vec::new(),
            })
            .collect();
        return (Task::none(), actions);
    };
    let parts = if save.parts.is_empty() {
        Vec::new()
    } else {
        save.parts
    };
    let named: Vec<(String, String)> = state
        .body_of(mail.id)
        .map(|body| {
            body.attachments
                .iter()
                .filter(|attachment| parts.is_empty() || parts.contains(&attachment.part))
                .filter(|attachment| attachment.problem.is_none())
                .map(|attachment| (attachment.part.clone(), attachment.file_name.clone()))
                .collect()
        })
        .unwrap_or_default();
    let wanted: Vec<String> = named.iter().map(|(part, _)| part.clone()).collect();
    let clashing: Vec<(String, std::path::PathBuf)> = named
        .iter()
        .map(|(part, name)| {
            (
                part.clone(),
                save.folder.join(crate::live::clean_attachment_name(name)),
            )
        })
        .filter(|(_, path)| path.exists())
        .collect();
    if clashing.is_empty() {
        return ask(Action::SaveAttachments {
            mail: mail.clone(),
            parts: if wanted.is_empty() { parts } else { wanted },
            replace: Vec::new(),
        });
    }
    let (clashing_parts, existing): (Vec<String>, Vec<std::path::PathBuf>) =
        clashing.into_iter().unzip();
    state.move_picker = Some(conflict_picker(
        SaveConflict {
            mail: mail.clone(),
            parts: wanted,
            existing,
            clashing_parts,
            replace: Vec::new(),
            skipped: Vec::new(),
            for_all: false,
        },
        0,
    ));
    nothing()
}

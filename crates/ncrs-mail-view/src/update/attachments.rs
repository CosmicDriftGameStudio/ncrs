//! F5: handing over the attachments of the marked mails, and the answer to a name already taken.

use iced::Task;
use ncrs_i18n::Msg;

use super::{ask, nothing, Outcome};
use crate::action::Action;
use crate::ctx::Ctx;
use crate::state::{
    MovePicker, PickerPurpose, SaveConflict, State, CONFLICT_KEEP_BOTH, CONFLICT_REPLACE,
    CONFLICT_SKIP,
};

pub(in crate::update) fn resolve_conflict(conflict: SaveConflict, choice: &str) -> Outcome {
    let SaveConflict {
        mail,
        parts: all_parts,
        existing,
        clashing_parts,
    } = conflict;
    let (parts, replace) = match choice {
        CONFLICT_REPLACE => (all_parts, existing),
        CONFLICT_SKIP => (
            all_parts
                .into_iter()
                .filter(|part| !clashing_parts.contains(part))
                .collect(),
            Vec::new(),
        ),
        _ => (all_parts, Vec::new()),
    };
    if parts.is_empty() {
        return nothing();
    }
    ask(Action::SaveAttachments {
        mail,
        parts,
        replace,
    })
}

/// F5: the marked mails hand over all their attachments; one mail hands over the parts Hermes
/// can read, and asks first when a file with the name of one is in the folder already.
pub(in crate::update) fn save_attachments(state: &mut State, ctx: &Ctx) -> Outcome {
    if !state.marked.is_empty() {
        let actions: Vec<Action> = state
            .targets()
            .into_iter()
            .filter(|item| item.attachments > 0 && item.gone_since.is_none())
            .map(|item| Action::SaveAttachments {
                mail: item.reference(),
                parts: Vec::new(),
                replace: Vec::new(),
            })
            .collect();
        return (Task::none(), actions);
    }
    let (Some(item), Some(body)) = (state.current(), state.body()) else {
        return nothing();
    };
    let wanted: Vec<&crate::source::AttachmentItem> = body
        .attachments
        .iter()
        .filter(|attachment| attachment.problem.is_none())
        .collect();
    if wanted.is_empty() {
        return nothing();
    }
    let parts: Vec<String> = wanted
        .iter()
        .map(|attachment| attachment.part.clone())
        .collect();
    let clashing: Vec<(String, std::path::PathBuf)> =
        ctx.save_folder.as_ref().map_or_else(Vec::new, |folder| {
            wanted
                .iter()
                .map(|attachment| {
                    (
                        attachment.part.clone(),
                        folder.join(crate::live::clean_attachment_name(&attachment.file_name)),
                    )
                })
                .filter(|(_, path)| path.exists())
                .collect()
        });
    let mail = item.reference();
    if clashing.is_empty() {
        return ask(Action::SaveAttachments {
            mail,
            parts,
            replace: Vec::new(),
        });
    }
    let name = clashing
        .first()
        .and_then(|(_, path)| path.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let (clashing_parts, existing): (Vec<String>, Vec<std::path::PathBuf>) =
        clashing.into_iter().unzip();
    let label = |msg: Msg| crate::texts::fill(ctx.lang, msg, &[("{name}", &name)]);
    state.move_picker = Some(MovePicker {
        purpose: PickerPurpose::SaveConflict(SaveConflict {
            mail,
            parts,
            existing,
            clashing_parts,
        }),
        folders: vec![
            (
                CONFLICT_REPLACE.to_owned(),
                label(Msg::MailViewConflictReplace),
            ),
            (
                CONFLICT_KEEP_BOTH.to_owned(),
                label(Msg::MailViewConflictKeepBoth),
            ),
            (CONFLICT_SKIP.to_owned(), label(Msg::MailViewConflictSkip)),
        ],
        cursor: 0,
    });
    nothing()
}

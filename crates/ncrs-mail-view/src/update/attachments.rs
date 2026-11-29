//! F5: handing over the attachments of the marked mails, and the answer to a name already taken.

use iced::Task;
use ncrs_i18n::Msg;

use super::{ask, nothing, Outcome};
use crate::action::Action;
use crate::ctx::Ctx;
use crate::state::{
    MovePicker, PickerPurpose, SaveConflict, State, CONFLICT_ALL, CONFLICT_CHOICES,
    CONFLICT_KEEP_BOTH, CONFLICT_REPLACE, CONFLICT_SKIP,
};

const CHECKED: &str = "✓ ";

/// The menu that asks what to do with the file that is there already. The choices apply to the
/// first clashing file, or, with "for all files" on, to every one that is left.
fn conflict_picker(conflict: SaveConflict, cursor: usize, ctx: &Ctx) -> MovePicker {
    let name = conflict
        .existing
        .first()
        .and_then(|path| path.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let label = |msg: Msg| crate::texts::fill(ctx.lang, msg, &[("{name}", &name)]);
    let mut folders = vec![
        (
            CONFLICT_REPLACE.to_owned(),
            label(Msg::MailViewConflictReplace),
        ),
        (
            CONFLICT_KEEP_BOTH.to_owned(),
            label(Msg::MailViewConflictKeepBoth),
        ),
        (CONFLICT_SKIP.to_owned(), label(Msg::MailViewConflictSkip)),
    ];
    if conflict.clashing_parts.len() > 1 {
        let all = ctx.lang.text(Msg::ConflictApplyAll);
        folders.push((
            CONFLICT_ALL.to_owned(),
            if conflict.for_all {
                format!("{CHECKED}{all}")
            } else {
                all.to_owned()
            },
        ));
    }
    MovePicker {
        purpose: PickerPurpose::SaveConflict(conflict),
        folders,
        cursor,
    }
}

pub(in crate::update) fn resolve_conflict(
    state: &mut State,
    mut conflict: SaveConflict,
    choice: &str,
    ctx: &Ctx,
) -> Outcome {
    if choice == CONFLICT_ALL {
        conflict.for_all = !conflict.for_all;
        let last = CONFLICT_CHOICES;
        state.move_picker = Some(conflict_picker(conflict, last, ctx));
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
        state.move_picker = Some(conflict_picker(conflict, 0, ctx));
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
    let (clashing_parts, existing): (Vec<String>, Vec<std::path::PathBuf>) =
        clashing.into_iter().unzip();
    state.move_picker = Some(conflict_picker(
        SaveConflict {
            mail,
            parts,
            existing,
            clashing_parts,
            replace: Vec::new(),
            skipped: Vec::new(),
            for_all: false,
        },
        0,
        ctx,
    ));
    nothing()
}

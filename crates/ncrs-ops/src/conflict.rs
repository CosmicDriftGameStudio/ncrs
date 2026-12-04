//! The dialog shown when a copy or move runs into a name that is taken: the
//! kit draws it, this binds its buttons to the answers of the operation.

use std::path::Path;

use iced::{Element, Size};

use ncrs_core::DateFormat;
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::conflict_dialog::{conflict_dialog, ConflictDialog, WhichList, WhichRow};
use ncrs_ui_kit::format;
use ncrs_ui_kit::palette::Palette;

pub use ncrs_ui_kit::conflict_dialog::{
    CANCEL_FOCUS, KEEP_BOTH_FOCUS, KEEP_FOCUS, OVERWRITE_AFTER_BOTH_FOCUS, OVERWRITE_FOCUS,
};

use ncrs_ui_kit::conflict_dialog::KeepBoth;

use crate::keys::TransferKeys;
use crate::message::{ConflictChoice, OpsMessage};
use crate::state::Ops;
use crate::transfer::same_names::{Mark, OverlapRow};
use crate::transfer::same_view::mark_text;

const fn choice_message(choice: ConflictChoice) -> OpsMessage {
    OpsMessage::TransferConflict(choice)
}

/// Renders the conflict dialog for the name `ops` waits on; `focus` is what
/// [`ConflictDialog`] says.
pub fn view<'a>(
    ops: &Ops,
    lang: Language,
    palette: &Palette,
    focus: usize,
    window: Size,
    keys: &TransferKeys,
    home: &Path,
) -> Element<'a, OpsMessage> {
    let (mut existing, mut incoming) = ops.conflict_entries();
    if let Some(found) = ops
        .conflict_context
        .overlap
        .as_ref()
        .filter(|_| ops.conflict_folder)
    {
        for (side, files, bytes) in [
            (existing.as_mut(), found.target_files, found.target_bytes),
            (incoming.as_mut(), found.source_files, found.source_bytes),
        ] {
            if let Some(entry) = side {
                entry.contents = Some((files, bytes));
            }
        }
    }
    let name = match ops.conflict_target() {
        Some(folder) => fill_template(
            lang.text(Msg::ConflictNameIn),
            &[
                ("{name}", &ops.conflict_name()),
                ("{folder}", &format::home_relative(folder, home)),
            ],
        ),
        None => ops.conflict_name(),
    };
    let total = ops.conflict_context.total;
    let asked = ops.decisions.rows.len() + 1;
    let (position, left) = if total >= asked {
        (Some((asked, total)), Some(total - asked))
    } else {
        (None, None)
    };
    conflict_dialog(
        ConflictDialog {
            name: &name,
            existing,
            incoming,
            all: ops.conflict_all,
            folder: ops.conflict_folder,
            focus,
            keep_both: ops
                .conflict_context
                .keep_both_name
                .clone()
                .map(|numbered| KeepBoth {
                    answer: choice_message(ConflictChoice::ThisKeepBoth),
                    name: numbered,
                }),
            position,
            left,
            overlap_note: overlap_note(ops, lang),
            which: which_list(ops, keys, lang),
            abort_key: keys.abort.clone(),
            on_cancel: choice_message(ConflictChoice::Cancel),
            on_keep: choice_message(ConflictChoice::ThisKeep),
            on_overwrite: choice_message(ConflictChoice::ThisOverwrite),
            on_toggle_all: OpsMessage::ToggleConflictAll,
        },
        lang,
        palette,
        window,
    )
}

/// The sentence about what two folders that meet have in common.
fn overlap_note(ops: &Ops, lang: Language) -> Option<String> {
    if !ops.conflict_folder {
        return None;
    }
    let context = &ops.conflict_context;
    Some(match &context.overlap {
        Some(found) => fill_template(
            lang.text(Msg::ConflictFolderOverlap),
            &[
                ("{both}", &found.both.to_string()),
                ("{newer}", &found.target_newer.to_string()),
                ("{older}", &found.target_older.to_string()),
                ("{same}", &found.same.to_string()),
                ("{only}", &found.only_target.to_string()),
            ],
        ),
        None => lang.text(Msg::ConflictFolderOverlapUnknown).to_owned(),
    })
}

/// The files two merging folders both have, as the list "Which?".
fn which_list(ops: &Ops, keys: &TransferKeys, lang: Language) -> Option<WhichList<OpsMessage>> {
    let found = ops
        .conflict_context
        .overlap
        .as_ref()
        .filter(|_| ops.conflict_folder)?;
    let date = |time| format::time_in(time, DateFormat::Iso, lang);
    let rows = found
        .rows
        .iter()
        .map(|row: &OverlapRow| WhichRow {
            name: row.name.clone(),
            new_date: date(row.source),
            target_date: date(row.target),
            mark: mark_text(row.mark, lang).to_owned(),
            target_newer: row.mark == Mark::TargetNewer,
        })
        .collect();
    Some(WhichList {
        open: ops.conflict_context.list_open,
        on_toggle: OpsMessage::ToggleConflictList,
        key: keys.toggle_lists.clone(),
        rows,
    })
}

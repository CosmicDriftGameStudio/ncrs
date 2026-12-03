//! The dialog shown when a copy or move runs into a name that is taken: the
//! kit draws it, this binds its buttons to the answers of the operation.

use iced::{Element, Size};

use ncrs_i18n::Language;
use ncrs_ui_kit::conflict_dialog::{conflict_dialog, ConflictDialog};
use ncrs_ui_kit::palette::Palette;

pub use ncrs_ui_kit::conflict_dialog::{CANCEL_FOCUS, KEEP_FOCUS, OVERWRITE_FOCUS};

use crate::message::{ConflictChoice, OpsMessage};
use crate::state::Ops;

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
) -> Element<'a, OpsMessage> {
    let (existing, incoming) = ops.conflict_entries();
    conflict_dialog(
        ConflictDialog {
            name: &ops.conflict_name(),
            existing,
            incoming,
            all: ops.conflict_all,
            folder: ops.conflict_folder,
            focus,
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

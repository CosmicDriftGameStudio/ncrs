//! The dialog shown when a copy or move runs into a name that is taken: the
//! kit draws it, this binds its buttons to the answers of the operation.

use iced::{Element, Size};

use ncrs_i18n::Language;
use ncrs_ui_kit::conflict_dialog::{conflict_dialog, ConflictDialog};
use ncrs_ui_kit::palette::Palette;

pub use ncrs_ui_kit::conflict_dialog::{CANCEL_FOCUS, KEEP_FOCUS, OVERWRITE_FOCUS};

use crate::message::{ConflictChoice, OpsMessage};

const fn choice_message(choice: ConflictChoice) -> OpsMessage {
    OpsMessage::TransferConflict(choice)
}

/// Renders the conflict dialog for `name`, the file that is in the way; `all`,
/// `folder` and `focus` are what [`ConflictDialog`] says.
pub fn view<'a>(
    name: &str,
    lang: Language,
    palette: &Palette,
    all: bool,
    folder: bool,
    focus: usize,
    window: Size,
) -> Element<'a, OpsMessage> {
    conflict_dialog(
        ConflictDialog {
            name,
            all,
            folder,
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

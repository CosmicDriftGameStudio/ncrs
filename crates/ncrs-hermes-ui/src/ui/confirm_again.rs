//! The question before many files of the Lesen folders are processed again.

use iced::{Element, Size};
use ncrs_config::palette::Palette;
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::confirm::{confirm_dialog, Confirm, ConfirmFocus};
use ncrs_ui_kit::format::grouped;
use ncrs_ui_kit::frame::DialogSize;
use ncrs_ui_kit::kit::Tone;

use crate::message::{HermesFileMessage, Message};
use crate::state::ConfirmAgainKind;
use crate::ui::question;

/// Asks about `count` files.
pub fn dialog<'a>(
    count: usize,
    kind: ConfirmAgainKind,
    focus: ConfirmFocus,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let (title_text, note, yes, no, shown_count) = match kind {
        ConfirmAgainKind::ProcessAgain => (
            Msg::StatusHermesConfirmAgainTitle,
            Msg::StatusHermesConfirmAgainNote,
            Msg::StatusHermesConfirmAgainYes,
            Msg::StatusHermesConfirmAgainNo,
            count.to_string(),
        ),
        ConfirmAgainKind::ReadTextless => (
            Msg::StatusHermesConfirmTextlessTitle,
            Msg::StatusHermesConfirmTextlessNote,
            Msg::StatusHermesConfirmTextlessYes,
            Msg::StatusHermesConfirmTextlessNo,
            grouped(count as u64, lang),
        ),
    };
    let title = fill_template(lang.text(title_text), &[("{count}", &shown_count)]);
    confirm_dialog(
        Confirm {
            size: DialogSize::Medium,
            ..question::confirm(
                title,
                lang.text(note).to_owned(),
                (
                    no,
                    Message::HermesFile(HermesFileMessage::CancelProcessAgain),
                ),
                (
                    yes,
                    Message::HermesFile(HermesFileMessage::ConfirmProcessAgain),
                    Tone::Primary,
                ),
                (focus, window, lang),
            )
        },
        palette,
    )
}

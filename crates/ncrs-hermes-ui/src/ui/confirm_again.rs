//! The question before many files of the Lesen folders are processed again.

use iced::widget::column;
use iced::{Element, Size};
use ncrs_config::palette::Palette;
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::format::grouped;
use ncrs_ui_kit::frame::{DialogSize, Frame, KeyHints};
use ncrs_ui_kit::kit::{self, paragraph, Tone};
use ncrs_ui_kit::theme::spacing;

use crate::message::{HermesFileMessage, Message};
use crate::state::ConfirmAgainKind;

/// Asks about `count` files. Enter confirms, Escape cancels.
pub fn dialog<'a>(
    count: usize,
    kind: ConfirmAgainKind,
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
    let body = column![paragraph(lang.text(note), palette)].spacing(spacing::LINE_GAP);
    let cancel = Message::HermesFile(HermesFileMessage::CancelProcessAgain);
    Frame::new(&title, body, DialogSize::Medium, window, lang, palette)
        .buttons(vec![
            kit::button(
                lang.text(no),
                Some(cancel.clone()),
                Tone::Secondary,
                palette,
            ),
            kit::enter_button(
                lang.text(yes),
                Some(Message::HermesFile(HermesFileMessage::ConfirmProcessAgain)),
                Tone::Primary,
                palette,
            ),
        ])
        .on_close(cancel)
        .hints(KeyHints {
            enter: true,
            tab: false,
        })
        .into_element()
}

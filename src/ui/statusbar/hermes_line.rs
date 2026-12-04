//! The line of the bar about the file under the cursor, and the way to answer its question.

use iced::widget::{row, text};
use iced::Element;

use super::ENTRY_SEPARATOR;
use crate::palette::Palette;
use crate::ui::theme::font_size;

/// What Hermes says about the cursor file: the state and why, and for a file with an open
/// question the way to answer it.
pub struct HermesStatusLine<M> {
    pub text: String,
    pub question: Option<QuestionAnswer<M>>,
}

pub struct QuestionAnswer<M> {
    pub explanation: Option<String>,
    /// The key that opens the question, spelled for this platform.
    pub key: Option<String>,
    pub link: String,
    pub on_press: M,
}

/// The cursor file's name, then what Hermes says about it.
pub(in crate::ui::statusbar) fn hermes_details<'a, M: Clone + 'a>(
    name: &str,
    line: HermesStatusLine<M>,
    palette: &Palette,
) -> Element<'a, M> {
    if let Some(answer) = line.question {
        return ncrs_ui_kit::hermes_state_line::hermes_waiting_line(
            ncrs_ui_kit::hermes_state_line::WaitingLine {
                name: name.to_owned(),
                headline: line.text,
                explanation: answer.explanation,
                key: answer.key,
                link: answer.link,
                on_press: answer.on_press,
                font: font_size::SMALL,
            },
            palette,
        );
    }
    let headline = line.text;
    let small = |content: String| {
        text(content)
            .size(font_size::SMALL)
            .wrapping(text::Wrapping::None)
    };
    row![
        small(name.to_owned())
            .font(ncrs_ui_kit::APP_FONT)
            .color(palette.dim_text),
        small(ENTRY_SEPARATOR.to_owned()).color(palette.dim_text),
        small(headline),
    ]
    .into()
}

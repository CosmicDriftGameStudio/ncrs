//! The state word of Hermes in its meaning colour with the dim detail behind it, as
//! the second line of a mail and the state of an account write it.

use iced::widget::text::Wrapping;
use iced::widget::{container, row, text};
use iced::{alignment, Color, Element, Padding};
use ncrs_i18n::{Language, Msg};

use crate::file_row::state_glyph;
use crate::hermes_state::{state_label, HermesFileState};
use crate::palette::Palette;
use crate::theme::{self, spacing};

/// What the coloured word says: a state of a file or mail, or an account whose
/// password the server rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateWord {
    File(HermesFileState),
    PasswordRejected,
}

impl StateWord {
    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Self::File(state) => state_label(state, lang),
            Self::PasswordRejected => lang.text(Msg::MailViewStatePassword),
        }
    }

    pub fn ink(self, palette: &Palette) -> Color {
        match self {
            Self::File(state) => theme::hermes_state_color(palette, state),
            Self::PasswordRejected => palette.error,
        }
    }
}

/// A state word with detail: `word` + `note` in the state colour, then ` · detail` in
/// `detail_ink`.
#[derive(Debug, Clone, Copy)]
pub struct HermesStateLine<'a> {
    pub word: StateWord,
    /// Written right after the word in its colour, with its own separator: `: passt in zwei Ziele`.
    pub note: &'a str,
    pub detail: &'a str,
    /// The icon of the state before the word, where the board has it.
    pub with_icon: bool,
    /// The colour of the word; `None` for the colour of the state, a plain one on a highlighted row.
    pub word_ink: Option<Color>,
    pub detail_ink: Color,
    pub font: f32,
    pub lang: Language,
}

pub const DETAIL_SEPARATOR: &str = " · ";

pub fn hermes_state_line<'a, M: 'a>(
    line: HermesStateLine<'_>,
    palette: &Palette,
) -> Element<'a, M> {
    let ink = line.word_ink.unwrap_or_else(|| line.word.ink(palette));
    let word = format!("{}{}", line.word.label(line.lang), line.note);
    let piece = |content: String, color: Color| {
        text(content)
            .size(line.font)
            .color(color)
            .wrapping(Wrapping::None)
    };
    let mut cells = row![].align_y(alignment::Vertical::Center);
    if line.with_icon {
        if let StateWord::File(state) = line.word {
            cells = cells.push(
                container(state_glyph(state, palette, 0.0))
                    .padding(Padding::ZERO.right(spacing::XS)),
            );
        }
    }
    cells = cells.push(piece(word, ink));
    if !line.detail.is_empty() {
        cells = cells.push(piece(
            format!("{DETAIL_SEPARATOR}{}", line.detail),
            line.detail_ink,
        ));
    }
    cells.into()
}

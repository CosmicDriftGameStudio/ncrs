//! The box in the mail preview that tells what Hermes did with the mail.

use iced::widget::text::Wrapping;
use iced::widget::{column, container, row, text, Space};
use iced::{alignment, Element, Length};

use crate::file_row::state_glyph;
use crate::hermes_state::HermesFileState;
use crate::palette::Palette;
use crate::theme::{self, font_size, size, spacing};
use crate::APP_FONT_BOLD;

pub struct MailStateBox<'a, 'f, M> {
    pub state: HermesFileState,
    /// The state word, in the colour of the state.
    pub word: &'f str,
    /// What follows the word, in the plain ink.
    pub rest: &'f str,
    /// A link at the right end of the first line.
    pub link: Option<Element<'a, M>>,
    /// The dim line below the first, empty for none.
    pub moved: &'f str,
    /// The last line in the plain ink, empty for none.
    pub recognized: &'f str,
    /// The dim last line: what the rule looks for; empty for none.
    pub rule_when: &'f str,
}

impl<M> std::fmt::Debug for MailStateBox<'_, '_, M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MailStateBox")
            .field("word", &self.word)
            .finish_non_exhaustive()
    }
}

/// A bordered box: icon, state word and what was done, then where the mail went and what Hermes
/// recognised in it.
pub fn mail_state_box<'a, M: Clone + 'a>(
    content: MailStateBox<'a, '_, M>,
    palette: &Palette,
) -> Element<'a, M> {
    let line = |words: &str, ink: iced::Color| -> Element<'a, M> {
        text(words.to_owned())
            .size(font_size::BODY)
            .color(ink)
            .wrapping(Wrapping::None)
            .into()
    };
    let mut first = row![
        state_glyph(content.state, palette, 0.0),
        text(content.word.to_owned())
            .size(font_size::BODY)
            .font(APP_FONT_BOLD)
            .color(theme::hermes_state_color(palette, content.state))
            .wrapping(Wrapping::None),
        line(content.rest, palette.text),
        Space::new().width(Length::Fill),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    if let Some(link) = content.link {
        first = first.push(link);
    }
    let indent = size::ICON + spacing::M;
    let mut lines = column![first].spacing(spacing::XS);
    for (words, ink) in [
        (content.moved, palette.dim_text),
        (content.recognized, palette.text),
        (content.rule_when, palette.dim_text),
    ] {
        if !words.is_empty() {
            lines = lines.push(row![Space::new().width(indent), line(words, ink)]);
        }
    }
    container(lines)
        .padding(spacing::M)
        .width(Length::Fill)
        .style(theme::outlined_in(palette.border_inactive))
        .into()
}

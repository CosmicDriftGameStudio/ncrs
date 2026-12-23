use iced::widget::rich_text;
use iced::widget::span;
use iced::widget::text::{LineHeight, Span, Wrapping};
use iced::{Color, Element, Font, Pixels};

use super::semibold;

const CHAT_TEXT: f32 = 14.0;
const CHAT_LINE: f32 = 20.0;
const BOLD_MARK: &str = "**";

/// The text with its `**bold**` stretches as spans.
pub fn spans_of<'a>(content: &str, color: Color) -> Vec<Span<'a, (), Font>> {
    content
        .split(BOLD_MARK)
        .enumerate()
        .filter(|(_, piece)| !piece.is_empty())
        .map(|(index, piece)| {
            let plain = span(piece.to_owned()).color(color);
            if index % 2 == 1 {
                plain.font(semibold())
            } else {
                plain
            }
        })
        .collect()
}

/// A paragraph; `**bold**` is set in bold.
pub fn chat_text<'a, M: 'a>(content: &str, color: Color) -> Element<'a, M> {
    rich_text(spans_of(content, color))
        .size(CHAT_TEXT)
        .line_height(LineHeight::Absolute(Pixels(CHAT_LINE)))
        .wrapping(Wrapping::WordOrGlyph)
        .into()
}

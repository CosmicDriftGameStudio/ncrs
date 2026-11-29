//! A line of text in the colour of success, for "Verbunden" and the like.

use iced::widget::text;
use iced::widget::text::Wrapping;
use iced::Element;

use crate::palette::Palette;
use crate::theme::font_size;

pub fn success_line<'a, M: Clone + 'a>(content: String, palette: &Palette) -> Element<'a, M> {
    text(content)
        .size(font_size::BODY)
        .color(palette.success)
        .wrapping(Wrapping::Word)
        .into()
}

/// A line of text in a colour the caller chose, for states with their own colour.
pub fn inked_line<'a, M: Clone + 'a>(content: String, ink: iced::Color) -> Element<'a, M> {
    text(content)
        .size(font_size::BODY)
        .color(ink)
        .wrapping(Wrapping::Word)
        .into()
}

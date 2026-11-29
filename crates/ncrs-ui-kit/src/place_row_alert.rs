//! A row of a list of places whose second column starts with a word that warns (a mailbox that
//! cannot be read: "Passwort abgelehnt · rechnungen@firma.example").

use iced::widget::{button, container, row, text, Row};
use iced::{Element, Length};

use super::theme::{self, font_size, spacing};
use crate::palette::Palette;

/// The row; `alert` is drawn in the error colour before `rest`.
pub fn place_row_alert<'a, M: Clone + 'a>(
    name: String,
    alert: String,
    rest: String,
    is_selected: bool,
    on_press: M,
    palette: &Palette,
) -> Element<'a, M> {
    let name_color = if is_selected {
        palette.cursor_text
    } else {
        palette.directory
    };
    let rest_color = if is_selected {
        palette.cursor_text
    } else {
        palette.dim_text
    };
    let word = |shown: String, color| {
        text(shown)
            .size(font_size::BODY)
            .color(color)
            .wrapping(text::Wrapping::None)
    };
    let name_cell = container(word(name, name_color))
        .width(Length::FillPortion(2))
        .clip(true);
    let detail_cell = container(row![word(alert, palette.error), word(rest, rest_color)])
        .width(Length::FillPortion(3))
        .clip(true);
    button(
        Row::with_children([Element::from(name_cell), Element::from(detail_cell)])
            .spacing(spacing::CELL_PADDING_X),
    )
    .on_press(on_press)
    .width(Length::Fill)
    .style(theme::row(palette, false, is_selected, true))
    .into()
}

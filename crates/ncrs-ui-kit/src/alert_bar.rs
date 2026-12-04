//! A bar over a list that reports a fault with a way out: outlined in the error colour, the words
//! on the left and one button on the right (a mailbox that cannot be read, "Open accounts").

use iced::widget::text::Wrapping;
use iced::widget::{container, row, text};
use iced::{alignment, Element, Length};

use crate::kit::{self, Icon, Tone};
use crate::palette::Palette;
use crate::theme::{self, font_size, spacing};

pub fn alert_bar<'a, M: Clone + 'a>(
    words: &str,
    button_label: &str,
    on_press: M,
    palette: &Palette,
) -> Element<'a, M> {
    container(
        row![
            kit::icon(Icon::TriangleAlert, palette.error),
            text(words.to_owned())
                .size(font_size::BODY)
                .color(palette.text)
                .width(Length::Fill)
                .wrapping(Wrapping::Word),
            kit::button(button_label, Some(on_press), Tone::Secondary, palette),
        ]
        .spacing(spacing::L)
        .align_y(alignment::Vertical::Center),
    )
    .padding([spacing::M, spacing::L])
    .width(Length::Fill)
    .style(theme::outlined_in(palette.error))
    .into()
}

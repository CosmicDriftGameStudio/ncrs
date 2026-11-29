//! A row of tiles side by side, each with an icon, a bold title and a dim
//! line; a press chooses one. The first has the focus frame.

use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, row, text};
use iced::{alignment, Border, Element, Length};

use crate::kit::{self, Icon};
use crate::palette::Palette;
use crate::theme::{self, font_size, spacing};

#[derive(Debug, Clone)]
pub struct Tile<M> {
    pub icon: Icon,
    pub title: String,
    pub note: String,
    pub on_press: M,
}

pub fn choice_tiles<'a, M: Clone + 'a>(tiles: Vec<Tile<M>>, palette: &Palette) -> Element<'a, M> {
    let colors = *palette;
    let shown = tiles.into_iter().enumerate().map(|(index, tile)| {
        let body = column![
            row![
                kit::icon(tile.icon, colors.text),
                text(tile.title)
                    .size(font_size::BODY)
                    .font(crate::APP_FONT_BOLD)
                    .color(colors.text)
                    .wrapping(Wrapping::None),
            ]
            .spacing(spacing::M)
            .align_y(alignment::Vertical::Center),
            text(tile.note)
                .size(font_size::BODY)
                .color(colors.dim_text)
                .wrapping(Wrapping::None),
        ]
        .spacing(spacing::XS);
        let framed = index == 0;
        Element::from(
            button(container(body).padding(spacing::L).width(Length::Fill))
                .padding(0)
                .width(Length::FillPortion(1))
                .on_press(tile.on_press)
                .style(move |_, _| button::Style {
                    background: None,
                    text_color: colors.text,
                    border: if framed {
                        theme::focus_border(&colors)
                    } else {
                        Border {
                            color: theme::control_outline(&colors, colors.panel),
                            width: 1.0,
                            radius: theme::radius::CORNER.into(),
                        }
                    },
                    ..button::Style::default()
                }),
        )
    });
    shown
        .fold(row![], |all, tile| all.push(tile))
        .spacing(spacing::L)
        .into()
}

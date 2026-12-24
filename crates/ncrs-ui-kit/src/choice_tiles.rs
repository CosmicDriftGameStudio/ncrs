//! A row of tiles side by side, each with an icon, a bold title and a dim
//! line; a press chooses one. The one Enter presses stands out.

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

/// Tiles as the row of a page: the one the keyboard is on, if any, is filled like the marked
/// button of any other row.
pub fn choice_tiles<'a, M: Clone + 'a>(
    tiles: Vec<Tile<M>>,
    marked: Option<usize>,
    palette: &Palette,
) -> Element<'a, M> {
    let colors = crate::setting_rows::on_cursor(palette, marked.is_some());
    let filled = Palette {
        text: colors.cursor,
        dim_text: colors.cursor,
        ..colors
    };
    tiles_row(tiles, marked, Wrapping::None, &colors, Some(filled))
}

/// Tiles of which one is chosen: it has the focus frame, and the notes wrap
/// where they are longer than a tile is wide.
pub fn choice_tiles_selected<'a, M: Clone + 'a>(
    tiles: Vec<Tile<M>>,
    selected: usize,
    palette: &Palette,
) -> Element<'a, M> {
    tiles_row(tiles, Some(selected), Wrapping::Word, palette, None)
}

fn tiles_row<'a, M: Clone + 'a>(
    tiles: Vec<Tile<M>>,
    framed: Option<usize>,
    note_wrapping: Wrapping,
    palette: &Palette,
    filled: Option<Palette>,
) -> Element<'a, M> {
    let outside = *palette;
    let shown = tiles.into_iter().enumerate().map(|(index, tile)| {
        let is_framed = framed == Some(index);
        let fill = filled.filter(|_| is_framed);
        let colors = fill.unwrap_or(outside);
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
                .wrapping(note_wrapping),
        ]
        .spacing(spacing::XS);
        Element::from(
            button(container(body).padding(spacing::L).width(Length::Fill))
                .padding(0)
                .width(Length::FillPortion(1))
                .on_press(tile.on_press)
                .style(move |_, _| button::Style {
                    background: fill.map(|_| outside.text.into()),
                    text_color: colors.text,
                    border: if is_framed {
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

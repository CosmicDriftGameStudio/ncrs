//! The folders of a mailbox as a bordered grid of two columns: a checkbox,
//! the name and the number of mails; a folder that is left out says so.

use iced::widget::text::Wrapping;
use iced::widget::{container, row, text, Column, Row};
use iced::{alignment, Border, Color, Element, Length};

use crate::kit::{self, Check};
use crate::palette::Palette;
use crate::theme::{self, font_size, spacing};

#[derive(Debug, Clone)]
pub struct FolderCell<M> {
    pub name: String,
    pub count: String,
    pub read: bool,
    /// The word after the count of a folder that is not read.
    pub left_out: String,
    pub on_toggle: M,
    /// The keyboard is on this cell: it gets a frame.
    pub focused: bool,
}

fn cell<'a, M: Clone + 'a>(folder: FolderCell<M>, palette: &Palette) -> Element<'a, M> {
    let ink = if folder.read {
        palette.text
    } else {
        palette.dim_text
    };
    let word = |content: String, color| {
        text(content)
            .size(font_size::BODY)
            .color(color)
            .wrapping(Wrapping::None)
    };
    let mut line = Row::new()
        .push(kit::checkbox(
            if folder.read { Check::On } else { Check::Off },
            Some(folder.on_toggle),
            palette,
        ))
        .push(container(word(folder.name, ink)).width(Length::Fill))
        .push(word(folder.count, palette.dim_text));
    if !folder.read {
        line = line.push(word(
            format!("\u{2298} {}", folder.left_out),
            palette.dim_text,
        ));
    }
    let frame = if folder.focused {
        palette.text
    } else {
        Color::TRANSPARENT
    };
    container(
        line.spacing(spacing::M)
            .align_y(alignment::Vertical::Center),
    )
    .padding(spacing::XS)
    .width(Length::FillPortion(1))
    .style(move |_| container::Style {
        border: Border {
            color: frame,
            width: 1.0,
            radius: theme::radius::CORNER.into(),
        },
        ..container::Style::default()
    })
    .into()
}

pub fn folder_grid<'a, M: Clone + 'a>(
    folders: Vec<FolderCell<M>>,
    palette: &Palette,
) -> Element<'a, M> {
    let colors = *palette;
    let per_column = folders.len().div_ceil(2);
    let mut cells: Vec<Element<'a, M>> = folders
        .into_iter()
        .map(|folder| cell(folder, palette))
        .collect();
    let mut right_cells = cells.split_off(per_column).into_iter();
    let mut lines = Column::new().spacing(spacing::XS);
    for left in cells {
        let right: Element<'a, M> = right_cells
            .next()
            .unwrap_or_else(|| container(row![]).width(Length::FillPortion(1)).into());
        lines = lines.push(row![left, right].spacing(spacing::L));
    }
    container(lines)
        .padding(spacing::M)
        .width(Length::Fill)
        .style(move |_| container::Style {
            border: Border {
                color: theme::control_outline(&colors, colors.panel),
                width: 1.0,
                radius: theme::radius::CORNER.into(),
            },
            ..container::Style::default()
        })
        .into()
}

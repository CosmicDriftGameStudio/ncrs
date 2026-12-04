//! A small read-only table of text in a dialog: names and what each side of a
//! name holds, with a mark that may be colored.

use iced::{Color, Element, Length};

use crate::data_table::{data_table_with_lines, SortMark, TableCell, TableColumn, TableRow};
use crate::palette::Palette;

use super::divider;

#[derive(Debug, Clone)]
pub struct FactsColumn {
    pub title: String,
    pub width: Length,
    pub align_right: bool,
}

impl FactsColumn {
    pub fn left(title: impl Into<String>, portion: u16) -> Self {
        Self {
            title: title.into(),
            width: Length::FillPortion(portion),
            align_right: false,
        }
    }

    pub fn right(title: impl Into<String>, portion: u16) -> Self {
        Self {
            align_right: true,
            ..Self::left(title, portion)
        }
    }
}

/// One cell: its text, and the color of the mark it is, if it is one.
#[derive(Debug, Clone)]
pub struct FactsCell {
    pub text: String,
    pub color: Option<Color>,
    /// A text wider than its column ends in `…`.
    pub cut: bool,
}

impl FactsCell {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            color: None,
            cut: false,
        }
    }

    pub fn cut(text: impl Into<String>) -> Self {
        Self {
            cut: true,
            ..Self::plain(text)
        }
    }

    pub fn colored(text: impl Into<String>, color: Color) -> Self {
        Self {
            color: Some(color),
            ..Self::plain(text)
        }
    }
}

#[derive(Debug, Clone)]
pub struct FactsRow {
    pub cells: Vec<FactsCell>,
    /// A line under the row, which sets the rows after it apart from those before.
    pub rule_below: bool,
}

/// The color of a mark that says "this side is the newer one", and of the quiet
/// marks.
pub fn mark_ink(newer: bool, palette: &Palette) -> Color {
    if newer {
        palette.primary_button().0
    } else {
        palette.dim_text
    }
}

pub fn facts_table<'a, M: Clone + 'a>(
    columns: &[FactsColumn],
    rows: Vec<FactsRow>,
    palette: &Palette,
) -> Element<'a, M> {
    let table_columns: Vec<TableColumn<M>> = columns
        .iter()
        .map(|column| TableColumn {
            title: column.title.clone(),
            width: column.width,
            align_right: column.align_right,
            sort: SortMark::None,
            on_press: None,
        })
        .collect();
    let table_rows = rows
        .into_iter()
        .map(|row| {
            let below = row.rule_below.then(|| divider(palette));
            let cells = row
                .cells
                .into_iter()
                .map(|cell| {
                    let table_cell = if cell.cut {
                        TableCell::cut(cell.text)
                    } else {
                        TableCell::plain(cell.text)
                    };
                    TableCell {
                        color: cell.color,
                        ..table_cell
                    }
                })
                .collect();
            (
                TableRow {
                    cells,
                    is_cursor: false,
                    on_press: None,
                    on_right_press: None,
                },
                below,
            )
        })
        .collect();
    data_table_with_lines(&table_columns, table_rows, palette)
}

/// [`facts_table`] in the bordered, scrolling box of [`super::name_list`];
/// `more` is a dimmed last line for the rows left out.
pub fn facts_list<'a, M: Clone + 'a>(
    columns: &[FactsColumn],
    rows: Vec<FactsRow>,
    more: Option<String>,
    scroll_height: f32,
    palette: &Palette,
) -> Element<'a, M> {
    let mut lines = iced::widget::column![facts_table(columns, rows, palette)];
    if let Some(left_out) = more {
        lines = lines.push(
            iced::widget::container(super::dim_line(left_out, palette))
                .padding([0.0, crate::theme::spacing::L]),
        );
    }
    iced::widget::container(iced::widget::scrollable(lines).height(scroll_height))
        .width(Length::Fill)
        .style(crate::theme::outlined(palette))
        .into()
}

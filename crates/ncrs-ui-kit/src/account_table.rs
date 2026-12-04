//! The table of mailboxes: like [`crate::data_table`], but a cell holds
//! several lines of text (a bold name over a dim address) and a row can carry
//! a button.

use iced::widget::text::Wrapping;
use iced::widget::{column, container, mouse_area, row, text, Column, Row};
use iced::{alignment, Element, Length};

use crate::kit::{self, Tone};
use crate::layout::ROW_HEIGHT;
use crate::palette::Palette;
use crate::theme::{self, font_size, spacing};

/// A row with a second line in a cell is this much taller than a plain one.
const TWO_LINE_ROW_HEIGHT: f32 = ROW_HEIGHT * 1.6;

/// How a run of text in a cell is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunTone {
    Normal,
    Bold,
    Dim,
    Error,
}

#[derive(Debug, Clone)]
pub struct Run {
    pub text: String,
    pub tone: RunTone,
}

impl Run {
    pub fn new(text: impl Into<String>, tone: RunTone) -> Self {
        Self {
            text: text.into(),
            tone,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AccountColumn {
    pub title: String,
    /// Shown in a box when the pointer rests on the heading.
    pub hint: Option<String>,
    pub width: Length,
}

#[derive(Debug, Clone)]
pub struct AccountRow<M> {
    /// One list of runs for each column.
    pub cells: Vec<Vec<Run>>,
    /// A button after the last cell.
    pub button: Option<(String, M)>,
    pub is_cursor: bool,
    pub on_press: Option<M>,
}

fn run_view<'a, M: 'a>(run: Run, on_cursor: bool, palette: &Palette) -> Element<'a, M> {
    let color = match run.tone {
        RunTone::Error => palette.error,
        RunTone::Dim if !on_cursor => palette.dim_text,
        _ if on_cursor => palette.cursor_text,
        _ => palette.text,
    };
    let shown = text(run.text)
        .size(font_size::BODY)
        .color(color)
        .wrapping(Wrapping::None);
    if run.tone == RunTone::Bold {
        shown.font(crate::APP_FONT_BOLD).into()
    } else {
        shown.into()
    }
}

pub fn account_table<'a, M: Clone + 'a>(
    columns: &[AccountColumn],
    rows: Vec<AccountRow<M>>,
    palette: &Palette,
) -> Element<'a, M> {
    let header_cells = columns.iter().fold(row![], |cells, column| {
        let label = text(column.title.clone())
            .size(font_size::COLUMN_HEADER)
            .color(palette.dim_text)
            .wrapping(Wrapping::None);
        let head: Element<'a, M> = match &column.hint {
            Some(hint) => kit::tooltip(
                label,
                hint.clone(),
                iced::widget::tooltip::Position::Bottom,
                palette,
            ),
            None => label.into(),
        };
        cells.push(container(head).width(column.width).clip(true))
    });
    let header = container(header_cells.spacing(spacing::M).height(ROW_HEIGHT))
        .padding([0.0, spacing::L])
        .align_y(alignment::Vertical::Center);
    let body = rows.into_iter().map(|account_row| {
        let on_cursor = account_row.is_cursor;
        let height = if account_row.cells.iter().any(|runs| runs.len() > 1) {
            TWO_LINE_ROW_HEIGHT
        } else {
            ROW_HEIGHT
        };
        let mut button = account_row.button;
        let last = columns.len().saturating_sub(1);
        let cells: Row<'a, M> = columns
            .iter()
            .zip(account_row.cells)
            .enumerate()
            .map(|(index, (column, runs))| {
                let lines = runs
                    .into_iter()
                    .map(|run| run_view(run, on_cursor, palette))
                    .fold(Column::new(), Column::push);
                let mut content = row![lines]
                    .spacing(spacing::M)
                    .align_y(alignment::Vertical::Center);
                // The button stands inside the last cell so every row keeps the column widths.
                if index == last {
                    if let Some((label, press)) = button.take() {
                        content = content.push(kit::small_button(
                            &label,
                            Some(press),
                            Tone::Secondary,
                            palette,
                        ));
                    }
                }
                Element::from(container(content).width(column.width).clip(true))
            })
            .fold(row![], Row::push);
        let plain_line = container(
            cells
                .spacing(spacing::M)
                .height(height)
                .align_y(alignment::Vertical::Center),
        )
        .padding([0.0, spacing::L])
        .width(Length::Fill)
        .align_y(alignment::Vertical::Center);
        let line = if on_cursor {
            plain_line.style(theme::line(palette.cursor))
        } else {
            plain_line
        };
        let mut area = mouse_area(line);
        if let Some(press) = account_row.on_press {
            area = area.on_press(press);
        }
        Element::from(area)
    });
    column![header, column(body)].into()
}

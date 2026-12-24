//! A table of fixed-height rows under a header with sort arrows: what the
//! System page lists its tasks in. The caller builds only the rows in view.

use iced::widget::text::Wrapping;
use iced::widget::{column, container, mouse_area, responsive, row, text, Row};
use iced::{alignment, Color, Element, Length};

use crate::format::{estimated_width, fit_end};
use crate::history_graph::Column as HistoryColumn;
use crate::layout::ROW_HEIGHT;
use crate::palette::Palette;
use crate::theme::{self, font_size, spacing};
use crate::tree_list;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortMark {
    None,
    Descending,
    Ascending,
}

impl SortMark {
    fn suffix(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Descending => " \u{25BC}",
            Self::Ascending => " \u{25B2}",
        }
    }
}

#[derive(Debug, Clone)]
pub struct TableColumn<M> {
    pub title: String,
    pub width: Length,
    pub align_right: bool,
    pub sort: SortMark,
    /// What a click on the header sends.
    pub on_press: Option<M>,
}

#[derive(Debug, Clone)]
pub struct TableCell {
    pub text: String,
    /// `None` draws the text in the color of its row.
    pub color: Option<Color>,
    /// A text wider than its column ends in `…` instead of being cut hard.
    pub cut: bool,
    /// A swatch of this series in front of the text.
    pub swatch: Option<usize>,
    /// A bar over the whole width of the column instead of a text, in the
    /// color of this series: the part, the whole it is a part of, and the series.
    pub meter: Option<(u64, u64, usize)>,
    /// A dim text after the text.
    pub note: Option<String>,
    /// A small history over the whole width of the column instead of a text,
    /// and the value its full height stands for.
    pub trail: Option<(Vec<Option<HistoryColumn>>, f32)>,
}

/// The line height of a text, as a multiple of its size.
const NOTE_LINE: f32 = 1.3;

fn fit_noted(name: &str, note: &str, width: f32) -> (String, String) {
    let size = font_size::ROW;
    let note_width = estimated_width(note, size);
    if note_width <= width / 2.0 {
        let room = width - note_width - spacing::XS;
        (fit_end(name, room, size), note.to_owned())
    } else {
        let room = width - estimated_width(name, size) - spacing::XS;
        (fit_end(name, width, size), fit_end(note, room, size))
    }
}

/// A text and its dim note. A short note such as a count stays whole and the text gives way;
/// a long one gives way to the text.
fn noted_text<'a, M: 'a>(name: String, note: String, ink: Color, dim: Color) -> Element<'a, M> {
    let line = responsive(move |bounds| {
        let size = font_size::ROW;
        let (shown, noted) = fit_noted(&name, &note, bounds.width);
        row![
            text(shown).size(size).color(ink).wrapping(Wrapping::None),
            text(noted).size(size).color(dim).wrapping(Wrapping::None)
        ]
        .spacing(spacing::XS)
        .into()
    });
    container(line)
        .width(Length::Fill)
        .height(font_size::ROW * NOTE_LINE)
        .into()
}

impl TableCell {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            color: None,
            cut: false,
            swatch: None,
            meter: None,
            note: None,
            trail: None,
        }
    }

    /// A cell that holds only a small history.
    pub fn trail(columns: Vec<Option<HistoryColumn>>, max: f32) -> Self {
        Self {
            trail: Some((columns, max)),
            ..Self::plain(String::new())
        }
    }

    pub fn with_swatch(self, series: usize) -> Self {
        Self {
            swatch: Some(series),
            ..self
        }
    }

    /// A cell that holds only a bar.
    pub fn meter(part: u64, whole: u64, series: usize) -> Self {
        Self {
            meter: Some((part, whole, series)),
            ..Self::plain(String::new())
        }
    }

    pub fn with_note(self, note: impl Into<String>) -> Self {
        Self {
            note: Some(note.into()),
            ..self
        }
    }

    pub fn cut(text: impl Into<String>) -> Self {
        Self {
            cut: true,
            ..Self::plain(text)
        }
    }
}

#[derive(Debug, Clone)]
pub struct TableRow<M> {
    pub cells: Vec<TableCell>,
    pub is_cursor: bool,
    pub on_press: Option<M>,
    pub on_right_press: Option<M>,
}

const SWATCH_SIDE: f32 = 8.0;
const SHARE_BAR_HEIGHT: f32 = 6.0;
const SHARE_STEPS: u64 = 1000;

/// The bar of a share: filled up to the share, in the color of its series, on
/// a neutral track.
fn share_bar<'a, M: 'a>(part: u64, whole: u64, series: usize, palette: &Palette) -> Element<'a, M> {
    let steps = (part.saturating_mul(SHARE_STEPS))
        .div_euclid(whole.max(1))
        .min(SHARE_STEPS);
    let filled = u16::try_from(steps).unwrap_or_default();
    let mut bar = row![].width(Length::Fill).height(SHARE_BAR_HEIGHT);
    if filled > 0 {
        let piece = container("")
            .width(Length::FillPortion(filled))
            .height(Length::Fill);
        bar = bar.push(if crate::day_bars::series_is_hollow(series) {
            piece.style(crate::day_bars::hollow_style(
                crate::day_bars::series_color(series, palette),
            ))
        } else {
            piece.style(theme::line(crate::day_bars::series_color(series, palette)))
        });
    }
    let rest = u16::try_from(SHARE_STEPS - steps).unwrap_or_default();
    if rest > 0 {
        bar = bar.push(
            container("")
                .width(Length::FillPortion(rest))
                .height(Length::Fill)
                .style(theme::line(palette.border_inactive)),
        );
    }
    bar.into()
}

fn aligned<'a, M: 'a>(content: Element<'a, M>, width: Length, right: bool) -> Element<'a, M> {
    container(content)
        .width(width)
        .clip(true)
        .align_x(if right {
            alignment::Horizontal::Right
        } else {
            alignment::Horizontal::Left
        })
        .into()
}

pub fn data_table<'a, M: Clone + 'a>(
    columns: &[TableColumn<M>],
    rows: Vec<TableRow<M>>,
    palette: &Palette,
) -> Element<'a, M> {
    data_table_with_lines(
        columns,
        rows.into_iter()
            .map(|table_row| (table_row, None))
            .collect(),
        palette,
    )
}

/// The sign in front of a row that opens and closes its group.
#[derive(Debug, Clone)]
pub struct Fold<M> {
    pub open: bool,
    /// What a click on the sign sends; `None` while the group cannot be closed.
    pub on_press: Option<M>,
}

type BodyRow<'a, M> = (TableRow<M>, Option<Element<'a, M>>, Sign<M>);

/// What stands in front of the first cell of a row.
enum Sign<M> {
    Absent,
    /// The room of a sign, so that the names stand in one line.
    Blank,
    Fold(Fold<M>),
}

/// [`data_table`] whose rows may open and close a group.
pub fn data_table_folding<'a, M: Clone + 'a>(
    columns: &[TableColumn<M>],
    rows: Vec<(TableRow<M>, Option<Fold<M>>)>,
    palette: &Palette,
) -> Element<'a, M> {
    let signed = rows
        .into_iter()
        .map(|(row_of, fold)| (row_of, None, fold.map_or(Sign::Blank, Sign::Fold)))
        .collect();
    table(columns, signed, palette)
}

/// Like [`data_table`], with a line of its own under any row (a bar and its
/// figures); it stands inside the row's cursor and click area.
pub fn data_table_with_lines<'a, M: Clone + 'a>(
    columns: &[TableColumn<M>],
    rows: Vec<(TableRow<M>, Option<Element<'a, M>>)>,
    palette: &Palette,
) -> Element<'a, M> {
    let plain = rows
        .into_iter()
        .map(|(row_of, below)| (row_of, below, Sign::Absent))
        .collect();
    table(columns, plain, palette)
}

fn sign_slot<'a, M: Clone + 'a>(sign: Sign<M>, ink: Color) -> Option<Element<'a, M>> {
    let slot = |mark: &'static str| {
        container(text(mark).size(font_size::ROW).color(ink)).width(tree_list::LABEL_LEAD)
    };
    match sign {
        Sign::Absent => None,
        Sign::Blank => Some(slot("").into()),
        Sign::Fold(fold) => {
            let mark = slot(if fold.open {
                tree_list::MARK_OPEN
            } else {
                tree_list::MARK_CLOSED
            });
            Some(match fold.on_press {
                Some(press) => mouse_area(mark).on_press(press).into(),
                None => mark.into(),
            })
        }
    }
}

fn table<'a, M: Clone + 'a>(
    columns: &[TableColumn<M>],
    rows: Vec<BodyRow<'a, M>>,
    palette: &Palette,
) -> Element<'a, M> {
    let header_cells = columns.iter().fold(row![], |cells, column| {
        let active = column.sort != SortMark::None;
        let label = text(format!("{}{}", column.title, column.sort.suffix()))
            .size(font_size::COLUMN_HEADER)
            .font(if active {
                crate::APP_FONT_BOLD
            } else {
                crate::APP_FONT
            })
            .color(if active {
                palette.text
            } else {
                palette.dim_text
            })
            .wrapping(Wrapping::None);
        let cell = aligned(label.into(), column.width, column.align_right);
        cells.push(match &column.on_press {
            Some(press) => mouse_area(cell).on_press(press.clone()).into(),
            None => cell,
        })
    });
    let header = container(header_cells.spacing(spacing::M).height(ROW_HEIGHT))
        .padding([0.0, spacing::L])
        .align_y(alignment::Vertical::Center);

    let body = rows.into_iter().map(|(table_row, below, sign)| {
        let text_color = if table_row.is_cursor {
            palette.cursor_text
        } else {
            palette.text
        };
        // Faint text would drown in the color of the cursor row.
        let faint = if table_row.is_cursor {
            palette.cursor_text
        } else {
            palette.dim_text
        };
        let mut slot = sign_slot(sign, text_color);
        let cells: Row<'a, M> = columns
            .iter()
            .zip(table_row.cells)
            .map(|(column, cell)| {
                let ink = match cell.color {
                    Some(color) if color == palette.dim_text => faint,
                    Some(color) => color,
                    None => text_color,
                };
                let name = cell
                    .note
                    .as_ref()
                    .map(|_| cell.text.clone())
                    .unwrap_or_default();
                let plain: Element<'a, M> = if cell.cut {
                    crate::page_text::ellipsis_line(
                        cell.text,
                        font_size::ROW,
                        crate::APP_FONT,
                        ink,
                        crate::page_text::CutAt::End,
                    )
                } else {
                    text(cell.text)
                        .size(font_size::ROW)
                        .color(ink)
                        .wrapping(Wrapping::None)
                        .into()
                };
                let noted: Element<'a, M> = match cell.note {
                    Some(note) => noted_text(name, note, ink, faint),
                    None => plain,
                };
                let label = if let Some(series) = cell.swatch {
                    row![
                        crate::day_bars::series_swatch(series, SWATCH_SIDE, palette),
                        noted
                    ]
                    .spacing(spacing::XS)
                    .align_y(alignment::Vertical::Center)
                    .into()
                } else if let Some((part, whole, series)) = cell.meter {
                    share_bar(part, whole, series, palette)
                } else if let Some((trail, max)) = cell.trail {
                    crate::mini_history::mini_history(&trail, max, table_row.is_cursor, palette)
                } else {
                    noted
                };
                let signed = match slot.take() {
                    Some(mark) => row![mark, label].into(),
                    None => label,
                };
                aligned(signed, column.width, column.align_right)
            })
            .fold(row![], Row::push);
        let plain_line = container(cells.spacing(spacing::M).height(ROW_HEIGHT))
            .padding([0.0, spacing::L])
            .width(Length::Fill)
            .align_y(alignment::Vertical::Center);
        let line: Element<'a, M> = match below {
            Some(extra) => {
                let both = container(column![
                    plain_line,
                    container(extra)
                        .padding(iced::Padding {
                            left: spacing::L,
                            right: spacing::L,
                            bottom: spacing::M,
                            ..iced::Padding::ZERO
                        })
                        .width(Length::Fill)
                ]);
                if table_row.is_cursor {
                    both.style(theme::line(palette.cursor)).into()
                } else {
                    both.into()
                }
            }
            None if table_row.is_cursor => plain_line.style(theme::line(palette.cursor)).into(),
            None => plain_line.into(),
        };
        let mut area = mouse_area(line);
        if let Some(press) = table_row.on_press {
            area = area.on_press(press);
        }
        if let Some(press) = table_row.on_right_press {
            area = area.on_right_press(press);
        }
        crate::page::view::list_row(Element::from(area), table_row.is_cursor)
    });
    column![header, column(body)].into()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_name_wider_than_the_cell_ends_in_an_ellipsis_beside_a_long_note() {
        let (name, note) = super::fit_noted(&"n".repeat(40), &"x".repeat(40), 100.0);
        assert!(name.ends_with('\u{2026}'), "{name}");
        assert_eq!(note, "");
    }
}

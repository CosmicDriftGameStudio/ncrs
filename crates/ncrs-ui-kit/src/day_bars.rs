//! A bar for every day, each split by what made it up (a model), with a legend
//! of what the colors mean. Built from `FillPortion` blocks like the bar of
//! [`crate::meter`], so it needs no canvas.

use iced::widget::text::Wrapping;
use iced::widget::{container, row, stack, text, Column, Row, Space};
use iced::{alignment, Background, Border, Color, Element, Length};

use crate::palette::Palette;
use crate::theme::{self, font_size, radius, spacing};

const BARS_HEIGHT: f32 = 160.0;
const BAR_GAP: f32 = 4.0;
/// The space between the pieces of one bar.
const PIECE_GAP: f32 = 2.0;
const SWATCH_SIDE: f32 = 8.0;
const AXIS_WIDTH: f32 = 44.0;
/// A day label stands over this many bars.
const LABEL_EVERY: usize = 3;
/// How finely a bar is divided; a piece smaller than a thousandth of the
/// tallest bar is not drawn.
const PORTIONS: u64 = 1000;
/// Series from this one on have no color of their own and are drawn hollow:
/// "Other" belongs there.
const FIRST_HOLLOW_SERIES: usize = 3;

/// One piece of a bar: how much it adds up to, and which series it belongs to.
/// The series decides the color, see [`series_color`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BarPart {
    pub portion: u64,
    pub series: usize,
}

/// What a series is called in the legend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LegendEntry<'a> {
    pub name: &'a str,
    pub series: usize,
}

/// Everything the chart shows around the bars.
#[derive(Debug, Clone, Copy)]
pub struct DayBars<'a> {
    pub bars: &'a [Vec<BarPart>],
    pub legend: &'a [LegendEntry<'a>],
    /// The label of every bar; one in [`LABEL_EVERY`] is drawn.
    pub day_labels: &'a [String],
    /// The values of the axis from the top to the bottom.
    pub axis: &'a [String],
    /// The bar with the highest total and the text that names it.
    pub peak: Option<(usize, &'a str)>,
    /// The bar the arrow keys stand on, drawn with the focus frame.
    pub selected: Option<usize>,
    /// What the selected day holds, beside the legend: a dim label and the
    /// values after it.
    pub selection: Option<(&'a str, &'a str)>,
    /// The value at the top of the axis; the tallest bar reaches it. 0 takes
    /// the tallest bar.
    pub top: u64,
}

/// The step of an axis that holds `highest` in about `lines` parts: 1, 2 or 5
/// times a power of ten, and the top that many steps reach.
pub fn round_axis(highest: u64, lines: u64) -> (u64, u64) {
    let wanted = highest.div_ceil(lines.max(1)).max(1);
    let mut magnitude: u64 = 1;
    while magnitude.saturating_mul(10) <= wanted {
        magnitude = magnitude.saturating_mul(10);
    }
    let step = [1, 2, 5, 10]
        .into_iter()
        .map(|factor| factor * magnitude)
        .find(|step| *step >= wanted)
        .unwrap_or(wanted);
    (step, highest.div_ceil(step).max(1) * step)
}

/// Three series have a color of their own, taken from tones that stay apart
/// in every preset; every further one is hollow, drawn in the text color of
/// the page, see [`series_is_hollow`].
pub fn series_color(series: usize, palette: &Palette) -> Color {
    match series {
        0 => palette.success,
        1 => palette.tagged,
        2 => palette.border,
        _ => palette.text,
    }
}

pub const fn series_is_hollow(series: usize) -> bool {
    series >= FIRST_HOLLOW_SERIES
}

pub fn hollow_style(color: Color) -> impl Fn(&iced::Theme) -> container::Style {
    move |_theme| container::Style {
        border: Border {
            color,
            width: spacing::BORDER_WIDTH,
            radius: 0.0.into(),
        },
        ..container::Style::default()
    }
}

/// The piece of a series as the legend and the tables show it: filled, or
/// an outline for the hollow ones.
pub fn series_swatch<'a, M: 'a>(series: usize, side: f32, palette: &Palette) -> Element<'a, M> {
    let color = series_color(series, palette);
    let swatch = container("").width(side).height(side);
    if series_is_hollow(series) {
        swatch.style(hollow_style(color)).into()
    } else {
        swatch.style(theme::line(color)).into()
    }
}

/// The heights of the pieces of one bar out of [`PORTIONS`], the empty space
/// above them first. `tallest` is the total of the highest bar.
fn heights(parts: &[BarPart], tallest: u64) -> (u16, Vec<(u16, usize)>) {
    let scale = |portion: u64| -> u16 {
        if tallest == 0 {
            return 0;
        }
        u16::try_from((portion * PORTIONS + tallest.div_euclid(2)).div_euclid(tallest))
            .unwrap_or(u16::MAX)
    };
    let pieces: Vec<(u16, usize)> = parts
        .iter()
        .map(|part| (scale(part.portion), part.series))
        .filter(|(height, _)| *height > 0)
        .collect();
    let filled: u64 = pieces.iter().map(|(height, _)| u64::from(*height)).sum();
    let empty = u16::try_from(PORTIONS.saturating_sub(filled)).unwrap_or(u16::MAX);
    (empty, pieces)
}

/// The label groups under the bars: one label per [`LABEL_EVERY`] bars, each
/// with the number of bars it stands over.
fn label_groups(count: usize) -> Vec<(usize, usize)> {
    (0..count)
        .step_by(LABEL_EVERY)
        .map(|start| (start, LABEL_EVERY.min(count - start)))
        .collect()
}

fn small_text<'a>(content: &str, color: Color) -> iced::widget::Text<'a, iced::Theme> {
    text(content.to_owned())
        .size(font_size::SMALL)
        .color(color)
        .wrapping(Wrapping::None)
}

fn portion(count: usize) -> Length {
    Length::FillPortion(u16::try_from(count).unwrap_or(u16::MAX).max(1))
}

pub fn day_bars<'a, M: 'a>(
    chart: DayBars<'_>,
    key_hint: Option<Element<'a, M>>,
    palette: &Palette,
) -> Element<'a, M> {
    let measured = chart
        .bars
        .iter()
        .map(|parts| parts.iter().map(|part| part.portion).sum::<u64>())
        .max()
        .unwrap_or(0);
    let tallest = if chart.top > 0 { chart.top } else { measured };
    let columns =
        chart.bars.iter().enumerate().map(|(index, parts)| {
            let (empty, pieces) = heights(parts, tallest);
            let mut stack = Column::new()
                .width(Length::Fill)
                .height(BARS_HEIGHT)
                .spacing(PIECE_GAP);
            if empty > 0 {
                stack = stack.push(
                    container("")
                        .width(Length::Fill)
                        .height(Length::FillPortion(empty)),
                );
            }
            for (height, series) in pieces {
                let piece = container("")
                    .width(Length::Fill)
                    .height(Length::FillPortion(height));
                stack = stack.push(if series_is_hollow(series) {
                    piece.style(hollow_style(series_color(series, palette)))
                } else {
                    piece.style(theme::line(series_color(series, palette)))
                });
            }
            let framed = chart.selected == Some(index);
            let border = theme::focus_border(palette);
            Element::from(container(stack).width(Length::Fill).style(move |_theme| {
                container::Style {
                    border: if framed {
                        border
                    } else {
                        Border {
                            radius: radius::CORNER.into(),
                            ..Border::default()
                        }
                    },
                    background: None::<Background>,
                    ..container::Style::default()
                }
            }))
        });
    let bars_row = Row::with_children(columns)
        .spacing(BAR_GAP)
        .width(Length::Fill)
        .height(BARS_HEIGHT);

    let last_axis = chart.axis.len().saturating_sub(1);
    let axis_column = chart.axis.iter().enumerate().fold(
        Column::new().height(BARS_HEIGHT),
        |axis, (index, value)| {
            let label = container(small_text(value, palette.dim_text))
                .width(AXIS_WIDTH)
                .align_x(alignment::Horizontal::Right);
            let with_label = axis.push(label);
            if index == last_axis {
                with_label
            } else {
                with_label.push(Space::new().height(Length::Fill))
            }
        },
    );
    let line_color = palette.border_inactive;
    let lines = chart.axis.len().max(2);
    let grid = (0..lines).fold(Column::new().height(BARS_HEIGHT), |grid, index| {
        let line = container("")
            .width(Length::Fill)
            .height(spacing::BORDER_WIDTH)
            .style(theme::line(line_color));
        let with_line = grid.push(line);
        if index + 1 == lines {
            with_line
        } else {
            with_line.push(Space::new().height(Length::Fill))
        }
    });
    let plot = row![
        axis_column,
        stack![grid, bars_row]
            .width(Length::Fill)
            .height(BARS_HEIGHT)
    ]
    .spacing(spacing::XS);

    let labels = Row::with_children(label_groups(chart.bars.len()).into_iter().map(
        |(start, count)| {
            let label = chart.day_labels.get(start).map_or("", String::as_str);
            container(small_text(label, palette.dim_text))
                .width(portion(count))
                .clip(true)
                .into()
        },
    ))
    .spacing(BAR_GAP);
    let under = row![Space::new().width(AXIS_WIDTH + spacing::XS), labels].spacing(spacing::XS);

    let key = Row::with_children(chart.legend.iter().map(|entry| {
        row![
            series_swatch(entry.series, SWATCH_SIDE, palette),
            small_text(entry.name, palette.dim_text),
        ]
        .spacing(spacing::XS)
        .align_y(alignment::Vertical::Center)
        .into()
    }))
    .spacing(spacing::M);
    let key_line = match chart.selection {
        Some((label, values)) => {
            let selected = row![
                small_text(label, palette.dim_text),
                small_text(values, palette.text)
            ]
            .spacing(spacing::XS);
            let line = row![key, Space::new().width(Length::Fill), selected];
            key_hint
                .into_iter()
                .fold(line, Row::push)
                .spacing(spacing::M)
                .align_y(alignment::Vertical::Center)
        }
        None => row![key],
    };

    let mut content = Column::new().spacing(spacing::XS);
    if let Some((index, label)) = chart.peak {
        let after = chart.bars.len().saturating_sub(index);
        content = content.push(row![
            Space::new().width(AXIS_WIDTH + spacing::XS),
            row![
                Space::new().width(portion(index.max(1))),
                small_text(label, palette.text),
                Space::new().width(portion(after)),
            ]
            .width(Length::Fill),
        ]);
    }
    content.push(plot).push(under).push(key_line).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn part(portion: u64, series: usize) -> BarPart {
        BarPart { portion, series }
    }

    #[test]
    fn the_tallest_bar_fills_the_height_and_others_keep_their_ratio() {
        let (empty, pieces) = heights(&[part(60, 0), part(40, 1)], 100);
        assert_eq!(empty, 0);
        assert_eq!(pieces, vec![(600, 0), (400, 1)]);

        let (short_empty, short_pieces) = heights(&[part(25, 2)], 100);
        assert_eq!(short_empty, 750);
        assert_eq!(short_pieces, vec![(250, 2)]);
    }

    #[test]
    fn a_day_without_tokens_is_all_empty_space() {
        assert_eq!(heights(&[], 100), (1000, Vec::new()));
        assert_eq!(heights(&[part(0, 0)], 100), (1000, Vec::new()));
        assert_eq!(heights(&[], 0), (1000, Vec::new()));
    }

    #[test]
    fn three_series_have_roles_and_the_rest_is_hollow() {
        let palette = Palette::default();
        assert_eq!(series_color(0, &palette), palette.success);
        assert_eq!(series_color(1, &palette), palette.tagged);
        assert_eq!(series_color(2, &palette), palette.border);
        assert!(!series_is_hollow(2));
        assert!(series_is_hollow(3));
        assert_eq!(series_color(9, &palette), palette.text);
    }

    #[test]
    fn the_axis_rises_in_round_steps() {
        assert_eq!(round_axis(286_000, 3), (100_000, 300_000));
        assert_eq!(round_axis(132_000, 3), (50_000, 150_000));
        assert_eq!(round_axis(185_000, 3), (100_000, 200_000));
        assert_eq!(round_axis(9_000, 3), (5_000, 10_000));
        assert_eq!(round_axis(0, 3), (1, 1));
    }

    #[test]
    fn a_label_stands_over_every_third_bar() {
        assert_eq!(label_groups(0), Vec::new());
        assert_eq!(label_groups(7), vec![(0, 3), (3, 3), (6, 1)]);
        assert_eq!(label_groups(30).len(), 10);
    }
}

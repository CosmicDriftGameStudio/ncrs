//! A gauge of the System page: a title with its value, a bar and a detail line.

use iced::widget::text::Wrapping;
use iced::widget::{column, container, row, text};
use iced::{Color, Element, Length};

use crate::palette::Palette;
use crate::theme::{self, font_size, spacing};

const WARNING_FROM_PERCENT: f32 = 50.0;
const CRITICAL_FROM_PERCENT: f32 = 90.0;
/// The height of the bar of a meter that is not asked for another.
pub const DEFAULT_BAR_HEIGHT: f32 = 8.0;
/// iced's relative line height, the one the labels are set in.
const LINE_HEIGHT_FACTOR: f32 = 1.3;
const LABEL_LINE: f32 = font_size::BODY * LINE_HEIGHT_FACTOR;
const PORTIONS: f32 = 1000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeterLevel {
    Normal,
    Warning,
    Critical,
}

/// The level a fill of `percent` percent is drawn in.
pub fn meter_level(percent: f32) -> MeterLevel {
    if percent >= CRITICAL_FROM_PERCENT {
        MeterLevel::Critical
    } else if percent >= WARNING_FROM_PERCENT {
        MeterLevel::Warning
    } else {
        MeterLevel::Normal
    }
}

/// The color a value of `level` is written in; the normal one is plain text.
pub fn level_text_color(level: MeterLevel, palette: &Palette) -> Color {
    match level {
        MeterLevel::Normal => palette.text,
        MeterLevel::Warning => palette.text,
        MeterLevel::Critical => palette.error,
    }
}

/// Every level fills its bar with the "on" role; the level shows in the value.
fn level_color(palette: &Palette) -> Color {
    palette.primary_button().0
}

#[derive(Debug, Clone, Copy)]
pub struct Meter<'a> {
    pub title: &'a str,
    pub value: &'a str,
    /// How full the bar is, `0.0` to `1.0`.
    pub fraction: f32,
    pub level: MeterLevel,
    pub detail: &'a str,
}

/// The level of a drive that counts as full from `warn_from` percent on.
pub fn meter_level_from(percent: f32, warn_from: f32) -> MeterLevel {
    if percent >= warn_from {
        MeterLevel::Warning
    } else {
        MeterLevel::Normal
    }
}

/// How a bar is filled: always in the "on" role, or in the color of its level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fill {
    Role,
    ByLevel,
}

fn fill_color(fill: Fill, level: MeterLevel, palette: &Palette) -> Color {
    match (fill, level) {
        (Fill::ByLevel, MeterLevel::Warning) => theme::git::orange(),
        (Fill::ByLevel, MeterLevel::Critical) => palette.error,
        _ => level_color(palette),
    }
}

pub fn meter<'a, M: 'a>(meter: Meter<'_>, palette: &Palette) -> Element<'a, M> {
    draw(meter, Fill::Role, (DEFAULT_BAR_HEIGHT, true), palette)
}

/// [`meter`] with a bar of `bar_height` and, when `with_detail` is false, without
/// the detail line, for a place that is shorter or taller than the usual one.
pub fn meter_sized<'a, M: 'a>(
    meter: Meter<'_>,
    bar_height: f32,
    with_detail: bool,
    palette: &Palette,
) -> Element<'a, M> {
    draw(meter, Fill::Role, (bar_height, with_detail), palette)
}

/// How tall a meter drawn by [`meter_sized`] is: the title line, the bar and
/// the detail line when there is one, with the gaps between them.
pub const fn meter_height(bar_height: f32, with_detail: bool) -> f32 {
    let labels = if with_detail { 2.0 } else { 1.0 };
    labels * (LABEL_LINE + spacing::LINE_GAP) + bar_height
}

/// [`meter`] with the fill in the color of its level: orange from the warning
/// level on, so a drive about to be full does not look like a calm one.
pub fn meter_by_level<'a, M: 'a>(meter: Meter<'_>, palette: &Palette) -> Element<'a, M> {
    draw(meter, Fill::ByLevel, (DEFAULT_BAR_HEIGHT, true), palette)
}

fn draw<'a, M: 'a>(
    meter: Meter<'_>,
    fill: Fill,
    (bar_height, with_detail): (f32, bool),
    palette: &Palette,
) -> Element<'a, M> {
    let fill_color = fill_color(fill, meter.level, palette);
    let value_color = level_text_color(meter.level, palette);
    let filled = (meter.fraction.clamp(0.0, 1.0) * PORTIONS).round() as u16;
    let empty = PORTIONS as u16 - filled;
    let part = |portion: u16, tint: Color| {
        container("")
            .width(Length::FillPortion(portion))
            .height(bar_height)
            .style(theme::line(tint))
    };
    let mut bar = row![];
    if filled > 0 {
        bar = bar.push(part(filled, fill_color));
    }
    if empty > 0 {
        bar = bar.push(part(empty, palette.border_inactive));
    }
    let label = |content: &str, tint: Color| {
        text(content.to_owned())
            .size(font_size::BODY)
            .color(tint)
            .wrapping(Wrapping::None)
    };
    let mut lines = column![
        row![
            label(meter.title, palette.text).width(Length::Fill),
            label(meter.value, value_color),
        ],
        bar,
    ]
    .spacing(spacing::LINE_GAP)
    .width(Length::Fill);
    if with_detail {
        lines = lines.push(label(meter.detail, palette.dim_text));
    }
    lines.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_change_at_fifty_and_ninety_percent() {
        assert_eq!(meter_level(0.0), MeterLevel::Normal);
        assert_eq!(meter_level(49.9), MeterLevel::Normal);
        assert_eq!(meter_level(50.0), MeterLevel::Warning);
        assert_eq!(meter_level(89.9), MeterLevel::Warning);
        assert_eq!(meter_level(90.0), MeterLevel::Critical);
        assert_eq!(meter_level(250.0), MeterLevel::Critical);
    }

    #[test]
    fn a_meter_is_as_tall_as_its_lines_and_gaps_and_bar() {
        let gap = spacing::LINE_GAP;
        assert_eq!(
            meter_height(DEFAULT_BAR_HEIGHT, true),
            2.0 * LABEL_LINE + 2.0 * gap + DEFAULT_BAR_HEIGHT
        );
        assert_eq!(meter_height(20.0, false), LABEL_LINE + gap + 20.0);
    }

    #[test]
    fn the_warning_starts_where_the_settings_say() {
        assert_eq!(meter_level_from(79.9, 80.0), MeterLevel::Normal);
        assert_eq!(meter_level_from(80.0, 80.0), MeterLevel::Warning);
    }

    #[test]
    fn only_the_by_level_fill_turns_orange() {
        let palette = crate::palette::ThemePreset::Dracula.palette();
        let calm = fill_color(Fill::ByLevel, MeterLevel::Normal, &palette);
        assert_eq!(fill_color(Fill::Role, MeterLevel::Warning, &palette), calm);
        assert_eq!(
            fill_color(Fill::ByLevel, MeterLevel::Warning, &palette),
            theme::git::orange()
        );
    }
}

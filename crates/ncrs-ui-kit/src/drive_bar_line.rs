//! The line of a drive in the Monitor's drive list.

use iced::widget::{container, row, Row};
use iced::{alignment, Color, Element, Length};

use crate::kit::list_row;
use crate::meter::MeterLevel;
use crate::page_text::{bold_line, ellipsis_line, fitting_line, page_line, CutAt};
use crate::palette::Palette;
use crate::theme::{self, font_size, size, spacing};

const BAR_WIDTH: f32 = 120.0;
/// The bar in a narrow pane: the text keeps its room.
const BAR_WIDTH_SHORT: f32 = 64.0;
const BAR_HEIGHT: f32 = 6.0;
const NAME_WIDTH: f32 = 130.0;
const PERCENT_WIDTH: f32 = 40.0;
const PORTIONS: u16 = 100;

fn fill_color(level: MeterLevel, palette: &Palette) -> Color {
    match level {
        MeterLevel::Normal => palette.primary_button().0,
        MeterLevel::Warning => theme::git::orange(),
        MeterLevel::Critical => palette.error,
    }
}

fn bar<'a, M: 'a>(fraction: f32, level: MeterLevel, palette: &Palette) -> Row<'a, M> {
    let filled = (fraction.clamp(0.0, 1.0) * f32::from(PORTIONS)).round() as u16;
    let part = |portion: u16, tint: Color| {
        container("")
            .width(Length::FillPortion(portion))
            .height(BAR_HEIGHT)
            .style(theme::line(tint))
    };
    let mut strip = row![];
    if filled > 0 {
        strip = strip.push(part(filled, fill_color(level, palette)));
    }
    if filled < PORTIONS {
        strip = strip.push(part(PORTIONS - filled, palette.border_inactive));
    }
    strip
}

/// A drive as one row of a list: name, bar, percentage, what is free and the rate at the right.
#[derive(Debug, Clone)]
pub struct DriveListLine<M> {
    pub name: String,
    /// How full the drive is, `0.0` to `1.0`.
    pub fraction: f32,
    pub level: MeterLevel,
    pub percent: String,
    pub free: String,
    pub transfer: String,
    /// Nothing moves: the rate is drawn faint.
    pub idle: bool,
    pub on_cursor: bool,
    /// A narrow column: a shorter bar and no rate.
    pub narrow: bool,
    pub on_press: M,
}

pub fn drive_line<'a, M: Clone + 'a>(line: DriveListLine<M>, palette: &Palette) -> Element<'a, M> {
    let ink = |plain: Color| {
        if line.on_cursor {
            palette.cursor_text
        } else {
            plain
        }
    };
    let bar_width = if line.narrow {
        BAR_WIDTH_SHORT
    } else {
        BAR_WIDTH
    };
    let percent_ink = match line.level {
        MeterLevel::Normal => palette.text,
        level @ (MeterLevel::Warning | MeterLevel::Critical) => fill_color(level, palette),
    };
    let mut cells = row![
        container(ellipsis_line(
            line.name,
            font_size::BODY,
            crate::APP_FONT,
            ink(palette.text),
            CutAt::End,
        ))
        .width(NAME_WIDTH),
        container(bar(line.fraction, line.level, palette)).width(bar_width),
        container(bold_line(line.percent, font_size::BODY, ink(percent_ink)))
            .align_right(PERCENT_WIDTH),
        page_line(line.free, font_size::BODY, ink(palette.dim_text)),
    ]
    .spacing(spacing::M)
    .height(size::ROW)
    .align_y(alignment::Vertical::Center);
    // A narrow column has no room for the rate; the disk graph's head says it already.
    if !line.narrow {
        let transfer_ink = if line.idle {
            palette.dim_text
        } else {
            palette.text
        };
        cells = cells.push(fitting_line(
            vec![line.transfer],
            font_size::BODY,
            ink(transfer_ink),
        ));
    }
    list_row(
        cells.into(),
        line.on_press,
        line.on_cursor,
        line.on_cursor,
        palette,
    )
}

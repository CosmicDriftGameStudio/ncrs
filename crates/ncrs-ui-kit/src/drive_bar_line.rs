//! The line under a drive of the Monitor's drive table: a short bar, the
//! percentage, how much of the drive is used, and an action at the right end.

use iced::widget::text::Wrapping;
use iced::widget::{container, row, text};
use iced::{alignment, Color, Element, Length};

use crate::meter::MeterLevel;
use crate::palette::Palette;
use crate::theme::{self, font_size, spacing};

const BAR_WIDTH: f32 = 120.0;
/// The bar in a narrow pane or next to a button: the detail text keeps its room.
const BAR_WIDTH_SHORT: f32 = 64.0;
const BAR_HEIGHT: f32 = 6.0;
const PORTIONS: u16 = 100;

pub struct DriveBarLine<'a, M> {
    /// How full the drive is, `0.0` to `1.0`.
    pub fraction: f32,
    pub level: MeterLevel,
    /// "92 %".
    pub value: String,
    /// "814 GB of 926 GB · 78 GB free".
    pub detail: String,
    /// The drive row above is the cursor row: its text takes the cursor ink.
    pub on_cursor: bool,
    /// A narrow pane: a shorter bar, and the action goes on a line of its own under it.
    pub narrow: bool,
    /// A button at the right end, or nothing.
    pub action: Option<Element<'a, M>>,
}

fn fill_color(level: MeterLevel, palette: &Palette) -> Color {
    match level {
        MeterLevel::Normal => palette.primary_button().0,
        MeterLevel::Warning => theme::git::orange(),
        MeterLevel::Critical => palette.error,
    }
}

pub fn drive_bar_line<'a, M: 'a>(line: DriveBarLine<'a, M>, palette: &Palette) -> Element<'a, M> {
    let filled = (line.fraction.clamp(0.0, 1.0) * f32::from(PORTIONS)).round() as u16;
    let part = |portion: u16, tint: Color| {
        container("")
            .width(Length::FillPortion(portion))
            .height(BAR_HEIGHT)
            .style(theme::line(tint))
    };
    let mut bar = row![];
    if filled > 0 {
        bar = bar.push(part(filled, fill_color(line.level, palette)));
    }
    if filled < PORTIONS {
        bar = bar.push(part(PORTIONS - filled, palette.border_inactive));
    }
    let label = |content: String, tint: Color, font: iced::Font| {
        text(content)
            .size(font_size::BODY)
            .font(font)
            .color(tint)
            .wrapping(Wrapping::None)
    };
    let (ink, detail_ink) = if line.on_cursor {
        (palette.cursor_text, palette.cursor_text)
    } else {
        (palette.text, palette.dim_text)
    };
    let strip = row![
        container(bar).width(if line.narrow || line.action.is_some() {
            BAR_WIDTH_SHORT
        } else {
            BAR_WIDTH
        }),
        label(line.value, ink, crate::APP_FONT_BOLD),
        crate::page_text::ellipsis_line(
            line.detail,
            font_size::BODY,
            crate::APP_FONT,
            detail_ink,
            crate::page_text::CutAt::End,
        ),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    let Some(action) = line.action else {
        return strip.into();
    };
    if line.narrow {
        return iced::widget::column![strip, action]
            .spacing(spacing::XS)
            .into();
    }
    strip.push(action).into()
}

impl<M> std::fmt::Debug for DriveBarLine<'_, M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DriveBarLine")
            .field("value", &self.value)
            .finish_non_exhaustive()
    }
}

//! The legend under the bar of a drive: a swatch in the colour of the part, then its words, all in
//! one dim line.

use iced::widget::text::Wrapping;
use iced::widget::{container, row, text};
use iced::{alignment, Background, Border, Color, Element, Theme};

use crate::palette::Palette;
use crate::theme::{font_size, spacing};

const SWATCH: f32 = 8.0;

/// One entry: the colour of the part and the words next to the swatch. `outlined` draws the swatch as an
/// empty box (the free part).
#[derive(Debug, Clone, PartialEq)]
pub struct LegendEntry {
    pub label: String,
    pub color: Color,
    pub outlined: bool,
}

pub fn space_legend<'a, M: 'a>(entries: &[LegendEntry], palette: &Palette) -> Element<'a, M> {
    let edge = palette.border_inactive;
    let mut line = row![]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center);
    for entry in entries {
        let color = entry.color;
        let outlined = entry.outlined;
        let swatch = container("")
            .width(SWATCH)
            .height(SWATCH)
            .style(move |_: &Theme| container::Style {
                background: (!outlined).then_some(Background::Color(color)),
                border: Border {
                    color: if outlined { edge } else { color },
                    width: 1.0,
                    radius: 2.0.into(),
                },
                ..container::Style::default()
            });
        line = line.push(
            row![
                swatch,
                text(entry.label.clone())
                    .size(font_size::SMALL)
                    .color(palette.dim_text)
                    .wrapping(Wrapping::None)
            ]
            .spacing(spacing::XS)
            .align_y(alignment::Vertical::Center),
        );
    }
    line.wrap().vertical_spacing(spacing::XS).into()
}

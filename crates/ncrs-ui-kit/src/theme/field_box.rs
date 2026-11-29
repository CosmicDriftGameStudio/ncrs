//! The box around several things that act as one text field.

use iced::widget::container;
use iced::{Background, Border, Theme};

use super::{control_outline, radius, spacing};
use crate::palette::Palette;

/// The look of [`field_input`](super::field_input) for a container: chips and the input
/// that follows them sit inside one outline.
pub fn field_box(palette: &Palette) -> impl Fn(&Theme) -> container::Style {
    let colors = *palette;
    let outline = control_outline(&colors, colors.status_bar);
    move |_theme| container::Style {
        background: Some(Background::Color(colors.status_bar)),
        border: Border {
            color: outline,
            width: spacing::BORDER_WIDTH,
            radius: radius::CORNER.into(),
        },
        ..container::Style::default()
    }
}

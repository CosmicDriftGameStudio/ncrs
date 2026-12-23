//! How far a rule has come ("OK 2 of 3").

use iced::widget::text::Wrapping;
use iced::widget::{row, text};
use iced::{alignment, Color, Element};

use crate::badge_dot::badge_dot;
use crate::palette::Palette;
use crate::theme::{font_size, spacing};

const STAGE_DOT: f32 = 8.0;

/// The dots of a stage: `done` of `of` filled, and the words after them. A
/// finished stage is drawn in the color of what worked.
pub fn stage_dots<'a, M: 'a>(
    done: usize,
    of: usize,
    label: &str,
    palette: &Palette,
) -> Element<'a, M> {
    let filled: Color = if done >= of {
        palette.success
    } else {
        palette.primary_button().0
    };
    let dots = (0..of).map(|place| {
        badge_dot(
            if place < done {
                filled
            } else {
                palette.border_inactive
            },
            STAGE_DOT,
        )
    });
    row![
        row(dots).spacing(spacing::XS),
        text(label.to_owned())
            .size(font_size::SMALL)
            .color(palette.dim_text)
            .wrapping(Wrapping::None),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center)
    .into()
}

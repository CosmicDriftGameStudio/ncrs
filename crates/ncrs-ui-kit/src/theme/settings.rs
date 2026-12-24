//! The styles of the settings tab: the feature list, the row that has the
//! keyboard focus and the setting a command-list hit brought into view.

use iced::widget::{button, checkbox, container};
use iced::{Background, Border, Color, Theme};

use super::{radius, spacing};
use crate::palette::Palette;

/// How strongly the chosen entry of the feature list is tinted.
const FEATURE_TINT: f32 = 0.2;

/// How much of the cursor ink a hint or a switched-off control keeps on the cursor fill.
const FAINT_ON_CURSOR_ALPHA: f32 = 0.7;

/// The setting a command-list hit brought into view: tinted and outlined like
/// the chosen entry of the feature list.
pub fn marked_setting(palette: &Palette) -> impl Fn(&Theme) -> container::Style {
    let colors = *palette;
    move |_theme| container::Style {
        background: Some(Background::Color(colors.cursor.scale_alpha(FEATURE_TINT))),
        border: Border {
            color: colors.cursor,
            width: spacing::BORDER_WIDTH,
            radius: radius::CORNER.into(),
        },
        ..container::Style::default()
    }
}

/// The row of a settings page that has the keys: a list row under the cursor,
/// filled across the full width.
pub fn focused_setting(palette: &Palette) -> impl Fn(&Theme) -> container::Style {
    let colors = *palette;
    move |_theme| container::Style {
        background: Some(Background::Color(colors.cursor)),
        text_color: Some(colors.cursor_text),
        ..container::Style::default()
    }
}

/// The ink of a hint or of a switched-off control on the cursor row.
pub fn faint_on_cursor(palette: &Palette) -> Color {
    palette.cursor_text.scale_alpha(FAINT_ON_CURSOR_ALPHA)
}

/// The button of the cursor row that Enter presses: the colours of the row the other way round.
pub fn cursor_row_marked_button(
    palette: &Palette,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    let colors = *palette;
    move |_theme, _status| button::Style {
        background: Some(Background::Color(colors.cursor_text)),
        text_color: colors.cursor,
        border: Border {
            color: colors.cursor_text,
            width: spacing::BORDER_WIDTH,
            radius: radius::CORNER.into(),
        },
        ..button::Style::default()
    }
}

/// A tick box on the cursor row: outlined in the ink of the row, filled with it once ticked.
pub fn cursor_row_checkbox(
    palette: &Palette,
) -> impl Fn(&Theme, checkbox::Status) -> checkbox::Style {
    let colors = *palette;
    move |_theme, status| {
        let (checkbox::Status::Active { is_checked }
        | checkbox::Status::Hovered { is_checked }
        | checkbox::Status::Disabled { is_checked }) = status;
        checkbox::Style {
            background: Background::Color(if is_checked {
                colors.cursor_text
            } else {
                colors.cursor
            }),
            icon_color: colors.cursor,
            border: Border {
                color: colors.cursor_text,
                width: spacing::BORDER_WIDTH,
                radius: radius::CORNER.into(),
            },
            text_color: Some(colors.cursor_text),
        }
    }
}

/// The ring around the tick box of the cursor row that Enter presses.
pub fn cursor_row_marked_box(palette: &Palette) -> impl Fn(&Theme) -> container::Style {
    let ink = palette.cursor_text;
    move |_theme| container::Style {
        border: Border {
            color: ink,
            width: spacing::BORDER_WIDTH,
            radius: radius::CORNER.into(),
        },
        ..container::Style::default()
    }
}

/// An entry of the feature list on the settings tab, a list row: the chosen
/// one is filled with the cursor while the list has the keys, and only
/// outlined in the cursor color while the keyboard is on the rows of its page
/// (`dimmed`).
pub fn feature_item(
    palette: &Palette,
    chosen: bool,
    dimmed: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    let colors = *palette;
    move |_theme, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let filled = chosen && !dimmed;
        let outlined = chosen && dimmed;
        let background = if filled {
            Some(Background::Color(colors.cursor))
        } else if hovered {
            Some(super::hover_fill(&colors))
        } else {
            None
        };
        button::Style {
            background,
            text_color: if filled {
                colors.cursor_text
            } else if chosen {
                colors.text
            } else {
                colors.dim_text
            },
            border: Border {
                color: if outlined {
                    colors.cursor
                } else {
                    Color::TRANSPARENT
                },
                width: spacing::BORDER_WIDTH,
                radius: 0.0.into(),
            },
            ..button::Style::default()
        }
    }
}

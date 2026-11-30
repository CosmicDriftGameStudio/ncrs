//! Styles of the search controls and the small icon widgets.

use iced::widget::{button, container};
use iced::{Background, Border, Color, Theme};

use super::{filled, hover_fill, radius, spacing, tagged_text_color, DISABLED_OPACITY};
use crate::palette::Palette;

/// One of the match options next to the search field; lit while it is on,
/// dimmed while it cannot be switched.
pub fn search_toggle(
    palette: &Palette,
    on: bool,
    disabled: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    let colors = *palette;
    move |_theme, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let text_color = if on { colors.cursor_text } else { colors.text };
        button::Style {
            background: (on || hovered).then_some(Background::Color(if on {
                colors.cursor
            } else {
                colors.title
            })),
            text_color: if disabled {
                text_color.scale_alpha(DISABLED_OPACITY)
            } else {
                text_color
            },
            border: Border {
                radius: radius::CORNER.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// A row of the search results. Not a button: a button captures the press, and
/// the double click of the area around it would never be reported.
pub fn search_row(
    palette: &Palette,
    cursor: bool,
    tagged: bool,
    panel_active: bool,
) -> impl Fn(&Theme) -> container::Style {
    let colors = *palette;
    move |_theme| {
        // As in [`row`]: the cursor wins over the tint, and shows in the active
        // panel only.
        if cursor {
            filled(colors.cursor, colors.cursor_text)
        } else if tagged {
            let tint = if panel_active {
                colors.tagged
            } else {
                colors.tagged_inactive
            };
            filled(tint, tagged_text_color(&colors, panel_active))
        } else {
            filled_text_only(colors.text)
        }
    }
}

fn filled_text_only(text: Color) -> container::Style {
    container::Style {
        text_color: Some(text),
        ..container::Style::default()
    }
}

/// A flat icon button; lit while the pointer is over it.
pub fn icon_button(palette: &Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    let colors = *palette;
    move |_theme, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: hovered.then(|| hover_fill(&colors)),
            text_color: colors.text,
            border: Border {
                radius: radius::CORNER.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// One square of the copy icon; `filled` hides what lies behind it.
pub fn icon_square(palette: &Palette, filled: bool) -> impl Fn(&Theme) -> container::Style {
    let colors = *palette;
    move |_theme| container::Style {
        background: filled.then_some(Background::Color(colors.status_bar)),
        border: Border {
            color: colors.text,
            width: spacing::BORDER_WIDTH,
            radius: 1.0.into(),
        },
        ..container::Style::default()
    }
}

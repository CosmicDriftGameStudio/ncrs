//! Colors, spacing and reusable widget styles (dark, in the classic dual-panel style).

use iced::widget::overlay::menu;
use iced::widget::{button, checkbox, container, pick_list, radio, text_input, Space};
use iced::{Background, Border, Color, Element, Length, Theme};

use crate::hermes_state::{FolderRole, HermesFileState};
use crate::palette::{contrast_ratio, Palette};

mod controls;
mod field_box;
pub mod git;
pub mod graph;
mod links;
mod settings;
pub mod space;
pub use controls::{icon_button, icon_square, search_row, search_toggle};
pub use field_box::field_box;
pub use links::{link_button, named_link_button};
pub use settings::{feature_item, focused_setting, marked_setting};

/// Behind a modal dialog: darkens the panels without hiding them. Not part of
/// the palette, so a theme cannot make the dialog's surroundings opaque.
pub const SCRIM: Color = Color {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 0.65,
};

pub mod spacing;

/// Heights and widths of the dialog parts, in pixels.
pub mod size;

pub mod radius;

/// How much of a button's look stays while it is disabled.
pub const DISABLED_OPACITY: f32 = 0.45;

pub mod font_size;

/// Base theme handed to iced (our widgets override most colors).
pub fn app_theme() -> Theme {
    Theme::Dark
}

/// How much of the accent the outline of the element with the keyboard focus
/// keeps; the rest is the panel color.
const FOCUS_ACCENT_SHARE: f32 = 0.6;

/// How strongly the cursor color shows behind a hovered control.
const HOVER_ALPHA: f32 = 0.55;

fn mix(from: Color, to: Color, share: f32) -> Color {
    Color {
        r: from.r * share + to.r * (1.0 - share),
        g: from.g * share + to.g * (1.0 - share),
        b: from.b * share + to.b * (1.0 - share),
        a: from.a * share + to.a * (1.0 - share),
    }
}

/// The one look of keyboard focus: a 1 px outline in the accent, mixed with
/// the panel color. Yellow means focus and nothing else.
pub fn focus_border(palette: &Palette) -> Border {
    Border {
        color: mix(palette.accent, palette.panel, FOCUS_ACCENT_SHARE),
        width: spacing::BORDER_WIDTH,
        radius: radius::CORNER.into(),
    }
}

/// What lies behind a control while the pointer is over it. Hover is not focus,
/// so it never takes the accent.
pub fn hover_fill(palette: &Palette) -> Background {
    Background::Color(palette.cursor.scale_alpha(HOVER_ALPHA))
}

/// The lowest contrast a control outline may have against what it sits on.
const OUTLINE_CONTRAST: f32 = 3.0;

/// The grey outline of a control: the dim text color, or, where that is too
/// faint against `ground`, blended towards the text color in steps of 10 %
/// until it reaches [`OUTLINE_CONTRAST`].
pub fn control_outline(palette: &Palette, ground: Color) -> Color {
    let mut outline = palette.dim_text;
    for step in 1..=10 {
        if contrast_ratio(outline, ground) >= OUTLINE_CONTRAST {
            break;
        }
        outline = mix(palette.text, palette.dim_text, step as f32 / 10.0);
    }
    outline
}

/// The lowest contrast the text of a disabled control may have against what it sits on.
const DISABLED_TEXT_CONTRAST: f32 = 4.5;

/// The ink of a disabled control: the dim text color, or, where that is too
/// faint against `ground`, blended towards the text color in steps of 10 %
/// until it reaches [`DISABLED_TEXT_CONTRAST`]. It stays dimmer than the text.
pub fn disabled_ink(palette: &Palette, ground: Color) -> Color {
    let mut ink = palette.dim_text;
    for step in 1..=10 {
        if contrast_ratio(ink, ground) >= DISABLED_TEXT_CONTRAST {
            break;
        }
        ink = mix(palette.text, palette.dim_text, step as f32 / 10.0);
    }
    ink
}

fn filled(bg: Color, text: Color) -> container::Style {
    container::Style {
        background: Some(Background::Color(bg)),
        text_color: Some(text),
        ..container::Style::default()
    }
}

pub fn root(palette: &Palette) -> impl Fn(&Theme) -> container::Style {
    let colors = *palette;
    move |_theme| filled(colors.background, colors.text)
}

/// The bar across the bottom and the title bar.
pub fn statusbar(palette: &Palette) -> impl Fn(&Theme) -> container::Style {
    let colors = *palette;
    move |_theme| filled(colors.status_bar, colors.text)
}

/// A file panel: flat, the panels are told apart by a line between them.
pub fn panel(palette: &Palette) -> impl Fn(&Theme) -> container::Style {
    let colors = *palette;
    move |_theme| filled(colors.panel, colors.text)
}

/// A 1 px line, drawn as a container of that thickness.
pub fn line(color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_theme| filled(color, color)
}

/// A thin horizontal rule across the full width.
pub fn horizontal_rule<'a, M: 'a>(color: Color) -> Element<'a, M> {
    container(Space::new())
        .width(Length::Fill)
        .height(spacing::BORDER_WIDTH)
        .style(line(color))
        .into()
}

/// A thin vertical rule across the full height.
pub fn vertical_rule<'a, M: 'a>(color: Color) -> Element<'a, M> {
    container(Space::new())
        .width(spacing::BORDER_WIDTH)
        .height(Length::Fill)
        .style(line(color))
        .into()
}

/// The mode field at the left end of the status bar: names the active panel.
/// Filled with the "on" role, like every other thing that is switched on.
pub fn mode_field(palette: &Palette) -> impl Fn(&Theme) -> container::Style {
    let (fill, ink) = palette.primary_button();
    move |_theme| filled(fill, ink)
}

/// The 2 px line across the top of the active tab; the inactive one has none.
pub fn tab_top_line<'a, M: 'a>(palette: &Palette, active: bool) -> Element<'a, M> {
    let color = if active {
        palette.primary_button().0
    } else {
        Color::TRANSPARENT
    };
    container(Space::new())
        .width(Length::Fill)
        .height(TAB_LINE_HEIGHT)
        .style(line(color))
        .into()
}

const TAB_LINE_HEIGHT: f32 = 2.0;

/// A path tab in the title bar: the active one has the panel's fill, the
/// inactive one shows the bar through.
pub fn title_tab(
    palette: &Palette,
    active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    let colors = *palette;
    move |_theme, _status| {
        let (fill, text_color) = if active {
            (Some(Background::Color(colors.panel)), colors.text)
        } else {
            (None, colors.dim_text)
        };
        button::Style {
            background: fill,
            text_color,
            ..button::Style::default()
        }
    }
}

/// A slot of the favourites bar: flat, the label in the text color while the
/// pointer is over it or the slot is the active panel's folder, dim otherwise.
pub fn favourite_slot(
    palette: &Palette,
    is_current: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    let colors = *palette;
    move |_theme, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: hovered.then_some(Background::Color(colors.border_inactive)),
            text_color: if hovered || is_current {
                colors.text
            } else {
                colors.dim_text
            },
            border: Border {
                radius: radius::CORNER.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// A flat button in the title bar; lit in the title colors while the pointer
/// is over it.
pub fn title_button(palette: &Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    let colors = *palette;
    move |_theme, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: hovered.then_some(Background::Color(colors.title)),
            text_color: if hovered {
                colors.title_text
            } else {
                colors.text
            },
            border: Border {
                radius: radius::CORNER.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// Background of a file row (flat button, no hover chrome). The cursor only
/// shows in the active panel; a tagged row is tinted in either.
pub fn row(
    palette: &Palette,
    tagged: bool,
    cursor: bool,
    panel_active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    let colors = *palette;
    move |_theme, _status| {
        let background = match (cursor && panel_active, tagged, panel_active) {
            (true, _, _) => Some(Background::Color(colors.cursor)),
            (false, true, true) => Some(Background::Color(colors.tagged)),
            (false, true, false) => Some(Background::Color(colors.tagged_inactive)),
            (false, false, _) => None,
        };
        // The cursor of the other panel is only outlined, so it can be found
        // without looking active.
        let outline = cursor && !panel_active;
        button::Style {
            background,
            text_color: if cursor && panel_active {
                colors.cursor_text
            } else {
                colors.text
            },
            border: if outline {
                Border {
                    color: colors.cursor,
                    width: spacing::BORDER_WIDTH,
                    radius: 0.0.into(),
                }
            } else {
                Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// Text color for a row depending on entry kind and selection state. A tagged
/// row without the cursor is tinted in the active panel only, and its text
/// follows the tint.
pub fn row_text_color(
    colors: &Palette,
    is_dir: bool,
    selected: bool,
    tagged: bool,
    panel_active: bool,
) -> Color {
    match (selected && panel_active, tagged && panel_active, is_dir) {
        (true, _, _) => colors.cursor_text,
        (false, true, true) => colors.tagged_directory,
        (false, true, false) => colors.tagged_text,
        (false, false, true) => colors.directory,
        (false, false, false) => colors.text,
    }
}

/// The star in front of a tagged row. The tint of the tagged row in the
/// active panel has its own color; on the cursor row the star takes the cursor
/// text and in the inactive panel the plain text color.
pub fn tag_star_color(colors: &Palette, cursor_row: bool, panel_active: bool) -> Color {
    match (cursor_row, panel_active) {
        (true, _) => colors.cursor_text,
        (false, true) => colors.tagged_mark,
        (false, false) => colors.text,
    }
}

/// Plain text on a tagged row: the tint of the active panel needs its own
/// color, the inactive one keeps the normal text.
pub fn tagged_text_color(colors: &Palette, panel_active: bool) -> Color {
    if panel_active {
        colors.tagged_text
    } else {
        colors.text
    }
}

/// The prompt panel: a raised box over the scrim.
pub fn dialog(palette: &Palette) -> impl Fn(&Theme) -> container::Style {
    let colors = *palette;
    move |_theme| container::Style {
        background: Some(Background::Color(colors.dialog)),
        text_color: Some(colors.text),
        border: Border {
            color: colors.border_inactive,
            width: spacing::BORDER_WIDTH,
            radius: radius::CORNER.into(),
        },
        ..container::Style::default()
    }
}

/// Buttons in the prompt. `primary` is the action the user most likely wants
/// and is filled in the "on" role; the others rest in a grey outline and light up
/// with the hover fill. Only a disabled button is dimmed,
/// so a card without a focused button does not look switched off.
pub fn dialog_button(
    palette: &Palette,
    primary: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    let colors = *palette;
    let (fill, text) = colors.primary_button();
    let outline = control_outline(&colors, colors.dialog);
    move |_theme, status| {
        let (background, text_color, border_color) = match status {
            button::Status::Disabled => (None, colors.dim_text, colors.border_inactive),
            _ if primary => (Some(Background::Color(fill)), text, fill),
            button::Status::Hovered | button::Status::Pressed => {
                (Some(hover_fill(&colors)), colors.text, outline)
            }
            button::Status::Active => (None, colors.text, outline),
        };
        button::Style {
            background,
            text_color,
            border: Border {
                color: border_color,
                width: spacing::BORDER_WIDTH,
                radius: radius::CORNER.into(),
            },
            ..button::Style::default()
        }
    }
}

/// A dialog button that Enter presses while another one is the filled action: a secondary
/// button with the focus outline.
pub fn focused_dialog_button(
    palette: &Palette,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    let secondary = dialog_button(palette, false);
    let border = focus_border(palette);
    move |theme, status| {
        let mut style = secondary(theme, status);
        if !matches!(status, button::Status::Disabled) {
            style.border = border;
        }
        style
    }
}

/// The button of a destructive action: filled in the error color.
pub fn danger_button(palette: &Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    let colors = *palette;
    move |_theme, status| {
        let disabled = matches!(status, button::Status::Disabled);
        button::Style {
            background: (!disabled).then_some(Background::Color(colors.error)),
            text_color: if disabled {
                colors.dim_text
            } else {
                colors.cursor_text
            },
            border: Border {
                color: if disabled {
                    colors.border_inactive
                } else {
                    colors.error
                },
                width: spacing::BORDER_WIDTH,
                radius: radius::CORNER.into(),
            },
            ..button::Style::default()
        }
    }
}

/// The button of a destructive action that is not the one the dialog is for:
/// outlined and inked in the error color.
pub fn danger_outline_button(
    palette: &Palette,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    let colors = *palette;
    move |_theme, status| {
        let disabled = matches!(status, button::Status::Disabled);
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: hovered.then(|| Background::Color(colors.error.scale_alpha(HOVER_ALPHA))),
            text_color: if disabled {
                colors.dim_text
            } else {
                colors.error
            },
            border: Border {
                color: if disabled {
                    colors.border_inactive
                } else {
                    colors.error
                },
                width: spacing::BORDER_WIDTH,
                radius: radius::CORNER.into(),
            },
            ..button::Style::default()
        }
    }
}

/// A button on a row filled in the accent: outlined in the ink of the row, lit while the pointer is over it.
pub fn on_accent_button(palette: &Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    let colors = *palette;
    move |_theme, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: hovered
                .then(|| Background::Color(colors.cursor_text.scale_alpha(HOVER_ALPHA))),
            text_color: colors.cursor_text,
            border: Border {
                color: colors.cursor_text,
                width: spacing::BORDER_WIDTH,
                radius: radius::CORNER.into(),
            },
            ..button::Style::default()
        }
    }
}

/// The close cross of a dialog: flat and dimmed, lit while the pointer is over
/// it.
pub fn close_button(palette: &Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    let colors = *palette;
    move |_theme, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: hovered.then_some(Background::Color(colors.title)),
            text_color: if hovered {
                colors.text
            } else {
                colors.dim_text
            },
            border: Border {
                radius: radius::CORNER.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// A key shown as a cap: outlined, small. `on_fill` is a cap drawn on a filled
/// button, so it takes the text color of that button.
pub fn key_cap(palette: &Palette, on_fill: bool) -> impl Fn(&Theme) -> container::Style {
    let colors = *palette;
    let outline = control_outline(&colors, colors.panel);
    move |_theme| container::Style {
        text_color: Some(if on_fill {
            colors.cursor_text
        } else {
            colors.dim_text
        }),
        border: Border {
            color: if on_fill { colors.cursor_text } else { outline },
            width: spacing::BORDER_WIDTH,
            radius: radius::CORNER.into(),
        },
        ..container::Style::default()
    }
}

/// A chip: a short label in a grey outline, no fill. On a filled
/// (highlighted) row it takes the colors of the highlight.
pub fn chip(palette: &Palette, on_fill: bool) -> impl Fn(&Theme) -> container::Style {
    let colors = *palette;
    let grey = control_outline(&colors, colors.panel);
    move |_theme| {
        let (ink, outline) = if on_fill {
            (colors.cursor_text, colors.cursor_text)
        } else {
            (colors.text, grey)
        };
        container::Style {
            text_color: Some(ink),
            border: Border {
                color: outline,
                width: spacing::BORDER_WIDTH,
                radius: radius::CORNER.into(),
            },
            ..container::Style::default()
        }
    }
}

/// A chip the user added himself: outlined in the "on" role instead of grey. On a filled row
/// (the cursor) it takes the row's text color like `chip`, so it stays readable.
pub fn own_chip(palette: &Palette, on_fill: bool) -> impl Fn(&Theme) -> container::Style {
    let colors = *palette;
    let (on, _) = colors.primary_button();
    move |_theme| {
        let (ink, outline) = if on_fill {
            (colors.cursor_text, colors.cursor_text)
        } else {
            (colors.text, on)
        };
        container::Style {
            text_color: Some(ink),
            border: Border {
                color: outline,
                width: spacing::BORDER_WIDTH,
                radius: radius::CORNER.into(),
            },
            ..container::Style::default()
        }
    }
}

/// One option of a segmented control: the chosen one is filled with the "on"
/// role, the others rest as dim text. The outline belongs to the group.
pub fn segment_button(
    palette: &Palette,
    chosen: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    let colors = *palette;
    let (on, on_text) = colors.primary_button();
    move |_theme, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: if chosen {
                Some(Background::Color(on))
            } else {
                hovered.then(|| hover_fill(&colors))
            },
            text_color: if chosen { on_text } else { colors.dim_text },
            border: Border {
                radius: radius::CORNER.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// A segment on the cursor row: the chosen one inverts (the selection's ink as fill, the cursor
/// fill as text) so it still stands out, the others take the selection's ink.
pub fn segment_button_on_cursor(
    palette: &Palette,
    chosen: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    let (fill, ink) = (palette.cursor_text, palette.cursor);
    move |_theme, _status| button::Style {
        background: chosen.then_some(Background::Color(fill)),
        text_color: if chosen { ink } else { fill },
        border: Border {
            radius: radius::CORNER.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// The outline of a group of segments on the cursor row, in the selection's ink.
pub fn segment_group_on_cursor(palette: &Palette) -> impl Fn(&Theme) -> container::Style {
    let outline = palette.cursor_text;
    move |_theme| container::Style {
        border: Border {
            color: outline,
            width: spacing::BORDER_WIDTH,
            radius: radius::CORNER.into(),
        },
        ..container::Style::default()
    }
}

/// The one grey outline around a group of segments.
pub fn segment_group(palette: &Palette) -> impl Fn(&Theme) -> container::Style {
    segment_group_focusable(palette, false)
}

/// [`segment_group`] that takes the focus outline while the keyboard is on it.
pub fn segment_group_focusable(
    palette: &Palette,
    focused: bool,
) -> impl Fn(&Theme) -> container::Style {
    let colors = *palette;
    let outline = control_outline(&colors, colors.panel);
    move |_theme| container::Style {
        border: if focused {
            focus_border(&colors)
        } else {
            Border {
                color: outline,
                width: spacing::BORDER_WIDTH,
                radius: radius::CORNER.into(),
            }
        },
        ..container::Style::default()
    }
}

/// A line between two parts of a dialog.
pub fn divider(palette: &Palette) -> impl Fn(&Theme) -> container::Style {
    let colors = *palette;
    move |_theme| filled(colors.border_inactive, colors.text)
}

/// The side column of a dialog.
pub fn sidebar(palette: &Palette) -> impl Fn(&Theme) -> container::Style {
    let colors = *palette;
    move |_theme| filled(colors.panel, colors.text)
}

/// A note on a muted surface without an outline, so it cannot be taken for an
/// input field.
pub fn note_surface(palette: &Palette) -> impl Fn(&Theme) -> container::Style {
    let colors = *palette;
    move |_theme| container::Style {
        border: Border {
            radius: radius::CORNER.into(),
            ..Border::default()
        },
        ..filled(colors.panel, colors.text)
    }
}

/// A box of the kit with a 1 px outline and no fill: a table or a summary.
pub fn outlined(palette: &Palette) -> impl Fn(&Theme) -> container::Style {
    let colors = *palette;
    move |_theme| container::Style {
        border: Border {
            color: colors.border_inactive,
            width: spacing::BORDER_WIDTH,
            radius: radius::CORNER.into(),
        },
        ..container::Style::default()
    }
}

/// An outlined box whose outline has the given color, for a notice.
pub fn outlined_in(outline: Color) -> impl Fn(&Theme) -> container::Style {
    move |_theme| container::Style {
        border: Border {
            color: outline,
            width: spacing::BORDER_WIDTH,
            radius: radius::CORNER.into(),
        },
        ..container::Style::default()
    }
}

/// A small box filled with a color, outlined so that it shows on a ground of
/// the same color.
pub fn swatch(fill: Color, outline: Color) -> impl Fn(&Theme) -> container::Style {
    move |_theme| container::Style {
        background: Some(fill.into()),
        border: Border {
            color: outline,
            width: spacing::BORDER_WIDTH,
            radius: radius::CORNER.into(),
        },
        ..container::Style::default()
    }
}

/// How much of the dim text color an excluded file keeps.
const EXCLUDED_OPACITY: f32 = 0.55;

/// The color of a Hermes state in the status column. An inquiry has no color of its own: the word is bold and the glyph a question mark, yellow is for the focus.
pub fn hermes_state_color(palette: &Palette, state: HermesFileState) -> Color {
    match state {
        HermesFileState::Unread | HermesFileState::Planned => palette.dim_text,
        HermesFileState::Reading => palette.primary_button().0,
        HermesFileState::Filed => palette.success,
        HermesFileState::Inquiry => palette.text,
        HermesFileState::Error => palette.error,
        HermesFileState::Excluded => Color {
            a: EXCLUDED_OPACITY,
            ..palette.dim_text
        },
    }
}

/// The color of a folder's role tag.
pub fn hermes_role_color(palette: &Palette, role: FolderRole) -> Color {
    match role {
        FolderRole::Source => palette.primary_button().0,
        FolderRole::Target => palette.success,
    }
}

/// A thin progress bar: the track in the border color, the fill in success.
pub fn progress(palette: &Palette) -> impl Fn(&Theme) -> iced::widget::progress_bar::Style {
    let colors = *palette;
    move |_theme| iced::widget::progress_bar::Style {
        background: Background::Color(colors.border_inactive),
        bar: Background::Color(colors.success),
        border: Border {
            radius: radius::CORNER.into(),
            ..Border::default()
        },
    }
}

/// The star in front of a row. Flat, so it does not look like a button until it
/// is one: a tagged row is the only one with a visible mark.
pub fn tag_button(
    palette: &Palette,
    tagged: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    let colors = *palette;
    // A tagged star takes the marked-files color, an untagged one is dim. Which
    // panel is active does not change this — the cursor highlight says that.
    move |_theme, _status| button::Style {
        background: None,
        text_color: if tagged {
            colors.tagged_mark
        } else {
            colors.dim_text
        },
        border: Border::default(),
        ..button::Style::default()
    }
}

/// The "for all files" checkbox in the conflict dialog.
pub fn dialog_checkbox(palette: &Palette) -> impl Fn(&Theme, checkbox::Status) -> checkbox::Style {
    let colors = *palette;
    let (on, on_text) = colors.primary_button();
    move |_theme, status| {
        let checked = match status {
            checkbox::Status::Active { is_checked }
            | checkbox::Status::Hovered { is_checked }
            | checkbox::Status::Disabled { is_checked } => is_checked,
        };
        checkbox::Style {
            background: Background::Color(if checked { on } else { colors.panel }),
            icon_color: on_text,
            border: Border {
                color: if checked { on } else { colors.dim_text },
                width: spacing::BORDER_WIDTH,
                radius: radius::CORNER.into(),
            },
            text_color: Some(colors.text),
        }
    }
}

/// The empty box of something that cannot be chosen.
pub fn unavailable_checkbox(
    palette: &Palette,
) -> impl Fn(&Theme, checkbox::Status) -> checkbox::Style {
    let colors = *palette;
    move |_theme, _status| checkbox::Style {
        background: Background::Color(colors.panel),
        icon_color: colors.dim_text,
        border: Border {
            color: colors.border_inactive,
            width: spacing::BORDER_WIDTH,
            radius: radius::CORNER.into(),
        },
        text_color: Some(colors.dim_text),
    }
}

/// The round button of one choice among several that exclude each other.
pub fn dialog_radio(palette: &Palette) -> impl Fn(&Theme, radio::Status) -> radio::Style {
    let colors = *palette;
    let (on, _) = colors.primary_button();
    move |_theme, status| {
        let (radio::Status::Active { is_selected } | radio::Status::Hovered { is_selected }) =
            status;
        radio::Style {
            background: Background::Color(colors.panel),
            dot_color: on,
            border_width: spacing::BORDER_WIDTH,
            border_color: if is_selected { on } else { colors.dim_text },
            text_color: Some(colors.text),
        }
    }
}

/// The box of the context menu.
pub fn menu(palette: &Palette) -> impl Fn(&Theme) -> container::Style {
    let colors = *palette;
    move |_theme| container::Style {
        background: Some(Background::Color(colors.menu)),
        text_color: Some(colors.text),
        border: Border {
            color: colors.border_inactive,
            width: spacing::BORDER_WIDTH,
            radius: radius::CORNER.into(),
        },
        ..container::Style::default()
    }
}

/// One entry of the context menu: flat, the highlighted one filled like the
/// cursor row of a panel.
pub fn menu_item(
    palette: &Palette,
    selected: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    let colors = *palette;
    move |_theme, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: if selected {
                Some(Background::Color(colors.cursor))
            } else {
                hovered.then(|| hover_fill(&colors))
            },
            text_color: if selected {
                colors.cursor_text
            } else {
                colors.text
            },
            border: Border::default(),
            ..button::Style::default()
        }
    }
}

/// A list row that is in the accent while `chosen` and rests in grey while only
/// `marked`: what it stands for is shown elsewhere, and the keys are not on it.
pub fn marked_menu_item(
    palette: &Palette,
    chosen: bool,
    marked: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    let colors = *palette;
    let plain = menu_item(palette, chosen);
    move |theme, status| {
        let mut style = plain(theme, status);
        if marked && !chosen {
            style.background = Some(Background::Color(colors.border_inactive));
        }
        style
    }
}

/// A list row that is in the accent while `chosen` and tinted like a tagged
/// file while only `tagged`: it is marked for something that acts on all marked rows.
pub fn tagged_menu_item(
    palette: &Palette,
    chosen: bool,
    tagged: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    let colors = *palette;
    let plain = menu_item(palette, chosen);
    move |theme, status| {
        let mut style = plain(theme, status);
        if tagged && !chosen {
            style.background = Some(Background::Color(colors.tagged));
        }
        style
    }
}

/// The line between two groups of the context menu.
pub fn menu_separator(palette: &Palette) -> impl Fn(&Theme) -> container::Style {
    let colors = *palette;
    move |_theme| filled(colors.border, colors.text)
}

/// The path field in the status bar: it looks like the plain text it replaces,
/// focused or not. Only the caret and the selection show that it is a field.
pub fn path_input(palette: &Palette) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    let colors = *palette;
    move |_theme, _status| text_input::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border::default(),
        icon: colors.dim_text,
        placeholder: colors.dim_text,
        value: colors.text,
        selection: colors.cursor,
    }
}

/// A text field of the search view: a plain box, so it reads as an input among
/// the flat rows around it.
pub fn search_input(palette: &Palette) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    let colors = *palette;
    move |_theme, status| text_input::Style {
        background: Background::Color(colors.status_bar),
        border: if matches!(status, text_input::Status::Focused { .. }) {
            focus_border(&colors)
        } else {
            Border {
                color: colors.border_inactive,
                width: spacing::BORDER_WIDTH,
                radius: radius::CORNER.into(),
            }
        },
        icon: colors.dim_text,
        placeholder: colors.dim_text,
        value: colors.text,
        selection: colors.cursor,
    }
}

/// A text field of a dialog: like [`search_input`], with the radius of the
/// kit's controls.
pub fn field_input(palette: &Palette) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    let colors = *palette;
    let base = search_input(palette);
    let outline = control_outline(&colors, colors.status_bar);
    move |theme, status| {
        let mut style = base(theme, status);
        if matches!(status, text_input::Status::Disabled) {
            style.value = colors.dim_text;
        } else if !matches!(status, text_input::Status::Focused { .. }) {
            style.border.color = outline;
        }
        style
    }
}

/// The closed field of a dropdown: outlined in grey like the other controls;
/// open, it has the keys and takes the focus outline.
pub fn dropdown_field(palette: &Palette) -> impl Fn(&Theme, pick_list::Status) -> pick_list::Style {
    let colors = *palette;
    let outline = control_outline(&colors, colors.dialog);
    move |_theme, status| pick_list::Style {
        text_color: colors.text,
        placeholder_color: colors.dim_text,
        handle_color: colors.dim_text,
        background: Background::Color(colors.dialog),
        border: match status {
            pick_list::Status::Opened { .. } => focus_border(&colors),
            pick_list::Status::Active | pick_list::Status::Hovered => Border {
                color: outline,
                width: spacing::BORDER_WIDTH,
                radius: radius::CORNER.into(),
            },
        },
    }
}

/// The open list of a dropdown; the chosen entry in the cursor colors.
pub fn dropdown_menu(palette: &Palette) -> impl Fn(&Theme) -> menu::Style {
    let colors = *palette;
    move |_theme| menu::Style {
        background: Background::Color(colors.menu),
        border: Border {
            color: colors.border_inactive,
            width: spacing::BORDER_WIDTH,
            radius: radius::CORNER.into(),
        },
        text_color: colors.text,
        selected_text_color: colors.cursor_text,
        selected_background: Background::Color(colors.cursor),
        shadow: iced::Shadow::default(),
    }
}

#[cfg(test)]
mod tests;

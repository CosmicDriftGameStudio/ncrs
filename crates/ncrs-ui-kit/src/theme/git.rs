//! The styles of the Git tab and the repository list: the pane splitter, the
//! header pickers, the state chips, the section heads, the ref labels and the
//! rows of the repository list.
//!
//! Purple is the "on" role of the palette ([`Palette::primary_button`]), the
//! same as a chosen segment; yellow stays for keyboard focus alone.

use iced::widget::{button, container};
use iced::{Background, Border, Color, Theme};

use super::{control_outline, focus_border, hover_fill, radius, spacing, DISABLED_OPACITY};
use crate::git_mark::{MODIFIED_ORANGE, UNTRACKED_CYAN};
use crate::palette::Palette;

/// How strongly a filled label shows its color on the ground.
const FILL_TINT: f32 = 0.18;

/// The purple of the palette: the current branch, what is ahead, the splitter
/// while it is dragged.
pub fn purple(palette: &Palette) -> Color {
    palette.primary_button().0
}

/// How much of the dim text a draggable line keeps; the rest is the ground.
const COLUMN_LINE_SHARE: f32 = 0.6;

/// A draggable line at rest (a column edge or a pane splitter): far quieter than
/// the titles, yet seen on the window ground and on a panel in every theme.
pub fn drag_line_at_rest(palette: &Palette) -> Color {
    super::mix(palette.dim_text, palette.background, COLUMN_LINE_SHARE)
}

/// The orange of what is behind, of a detached head and of a skipped repository.
pub const fn orange() -> Color {
    MODIFIED_ORANGE
}

/// The cyan of local changes and of the work in progress.
pub const fn cyan() -> Color {
    UNTRACKED_CYAN
}

/// `ink` as faint as the text of a disabled control.
pub fn faint(ink: Color) -> Color {
    ink.scale_alpha(DISABLED_OPACITY)
}

/// The same for an icon on the cursor row: an icon is drawn without the alpha of its color.
pub fn faint_on_cursor(palette: &Palette) -> Color {
    super::mix(palette.cursor_text, palette.cursor, DISABLED_OPACITY)
}

/// What the pointer does to a splitter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitterLook {
    Idle,
    Hovered,
    Dragged,
}

/// The thin bar between two panes: not filled at rest, purple under the pointer
/// and while it is dragged.
pub fn splitter(palette: &Palette, look: SplitterLook) -> impl Fn(&Theme) -> container::Style {
    let colors = *palette;
    move |_theme| {
        let fill = match look {
            SplitterLook::Idle => None,
            SplitterLook::Hovered | SplitterLook::Dragged => {
                Some(Background::Color(purple(&colors)))
            }
        };
        container::Style {
            background: fill,
            ..container::Style::default()
        }
    }
}

/// The state of a header picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerLook {
    Idle,
    /// The keys are on it.
    Focused,
    /// Its list is open.
    Open,
}

/// The button of a header picker: a small label over the bold value.
pub fn header_picker(
    palette: &Palette,
    look: PickerLook,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    let colors = *palette;
    move |_theme, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let background = match look {
            PickerLook::Open => Some(Background::Color(colors.cursor)),
            PickerLook::Idle | PickerLook::Focused if hovered => Some(hover_fill(&colors)),
            PickerLook::Idle | PickerLook::Focused => None,
        };
        let border = match look {
            PickerLook::Focused => focus_border(&colors),
            PickerLook::Idle | PickerLook::Open => Border {
                radius: radius::CORNER.into(),
                ..Border::default()
            },
        };
        button::Style {
            background,
            text_color: match look {
                PickerLook::Open => colors.cursor_text,
                PickerLook::Idle | PickerLook::Focused => colors.text,
            },
            border,
            ..button::Style::default()
        }
    }
}

/// A chip in the color of what it says, outlined, with that color as its ink.
/// It is a button: a click on a chip asks for what it names.
pub fn state_chip(ink: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: hovered.then(|| Background::Color(ink.scale_alpha(FILL_TINT))),
            text_color: ink,
            border: Border {
                color: ink,
                width: spacing::BORDER_WIDTH,
                radius: radius::CORNER.into(),
            },
            ..button::Style::default()
        }
    }
}

/// The same chip without a click: the text of a state that has no action.
pub fn state_label(ink: Color) -> impl Fn(&Theme) -> container::Style {
    move |_theme| container::Style {
        text_color: Some(ink),
        border: Border {
            color: ink,
            width: spacing::BORDER_WIDTH,
            radius: radius::CORNER.into(),
        },
        ..container::Style::default()
    }
}

/// The dark bar that heads a group of rows. The rules above and below it are
/// the caller's; an empty group is dimmed.
pub fn section_head(palette: &Palette, empty: bool) -> impl Fn(&Theme) -> container::Style {
    let colors = *palette;
    move |_theme| container::Style {
        background: Some(Background::Color(colors.background)),
        text_color: Some(if empty { colors.dim_text } else { colors.text }),
        ..container::Style::default()
    }
}

/// The head of a group while it has the keys.
pub fn section_head_focused(palette: &Palette) -> impl Fn(&Theme) -> container::Style {
    let colors = *palette;
    move |_theme| container::Style {
        background: Some(Background::Color(colors.background)),
        text_color: Some(colors.text),
        border: focus_border(&colors),
        ..container::Style::default()
    }
}

/// What a ref label on a commit stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefLook {
    /// The checked-out branch: filled.
    Head,
    /// A local branch: outlined and inked in purple.
    Local,
    /// A branch of a remote: dim.
    Remote,
    Tag,
    /// Any label on the chosen row: outlined in the ink of that row.
    OnChosen,
}

/// The ink of a ref label.
pub fn ref_ink(palette: &Palette, look: RefLook) -> Color {
    match look {
        RefLook::Head => palette.cursor_text,
        RefLook::Local => purple(palette),
        RefLook::Remote => palette.dim_text,
        RefLook::Tag => orange(),
        RefLook::OnChosen => palette.cursor_text,
    }
}

/// The box of a ref label.
pub fn ref_label(palette: &Palette, look: RefLook) -> impl Fn(&Theme) -> container::Style {
    let colors = *palette;
    move |_theme| {
        let outline = match look {
            RefLook::Head => purple(&colors),
            RefLook::Local => purple(&colors),
            RefLook::Remote => control_outline(&colors, colors.panel),
            RefLook::Tag => orange(),
            RefLook::OnChosen => colors.cursor_text,
        };
        container::Style {
            background: matches!(look, RefLook::Head).then(|| Background::Color(purple(&colors))),
            text_color: Some(ref_ink(&colors, look)),
            border: Border {
                color: outline,
                width: spacing::BORDER_WIDTH,
                radius: radius::CORNER.into(),
            },
            ..container::Style::default()
        }
    }
}

/// The row of the work in progress above the commits: a ring in cyan.
pub fn wip_ring() -> impl Fn(&Theme) -> container::Style {
    move |_theme| container::Style {
        text_color: Some(cyan()),
        border: Border {
            color: cyan(),
            width: spacing::BORDER_WIDTH,
            radius: radius::CORNER.into(),
        },
        ..container::Style::default()
    }
}

/// The bar of a run's result under the header of the repository list.
pub fn result_banner(palette: &Palette) -> impl Fn(&Theme) -> container::Style {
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

/// The 3 px rule at the left of the result banner.
pub fn banner_rule(palette: &Palette) -> impl Fn(&Theme) -> container::Style {
    let colors = *palette;
    move |_theme| container::Style {
        background: Some(Background::Color(purple(&colors))),
        ..container::Style::default()
    }
}

/// The ink of everything on a filled row, the cursor row or a marked one; none on a plain row.
pub fn filled_row_ink(palette: &Palette, cursor: bool, marked: bool) -> Option<Color> {
    if cursor {
        Some(palette.cursor_text)
    } else {
        marked.then_some(palette.tagged_text)
    }
}

/// What a label that keeps its own color stands on in a marked row: the ground of the list.
pub fn label_ground(palette: &Palette) -> impl Fn(&Theme) -> container::Style {
    let ground = palette.background;
    move |_theme| container::Style {
        background: Some(Background::Color(ground)),
        border: Border {
            radius: radius::CORNER.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// A row of a list the user marks rows in: the cursor row and the marked ones are filled as in
/// the file panels.
pub fn marked_row(
    palette: &Palette,
    cursor: bool,
    marked: bool,
) -> impl Fn(&Theme) -> container::Style {
    let ink = filled_row_ink(palette, cursor, marked);
    let fill = if cursor {
        palette.cursor
    } else {
        palette.tagged
    };
    move |_theme| container::Style {
        background: ink.map(|_| Background::Color(fill)),
        text_color: ink,
        ..container::Style::default()
    }
}

// --- splitter, section head, toolbar and menu (#366 panes) ---

/// One dot of the grip of a splitter.
pub fn splitter_dot(palette: &Palette) -> impl Fn(&Theme) -> container::Style {
    let ink = palette.cursor_text;
    move |_theme| container::Style {
        background: Some(Background::Color(ink)),
        border: Border {
            radius: 1.5.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// One dot of the grip of a splitter at rest: quieter than the one on the
/// purple bar, but seen, so that a bar that can be dragged differs from a
/// line that is only drawn.
pub fn splitter_dot_at_rest(palette: &Palette) -> impl Fn(&Theme) -> container::Style {
    let ink = palette.dim_text;
    move |_theme| container::Style {
        background: Some(Background::Color(ink)),
        border: Border {
            radius: 1.5.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

// --- commit rows of the graph (#366 refs) ---

/// How a commit row stands to the cursor and to the range of selected rows.
#[derive(Debug, Clone, Copy, Default)]
pub struct RowMarks {
    /// The row has the keys: it is in the accent.
    pub chosen: bool,
    /// The row is the cursor row while the keys are elsewhere: it rests in grey.
    pub marked: bool,
    /// The row is part of a selected range: it is tinted like a tagged file.
    pub selected: bool,
}

/// A row of the commit list: the cursor row is filled; the rows of a selected
/// range are tinted; the row of the checked-out commit is tinted in purple.
pub fn graph_row(
    palette: &Palette,
    marks: RowMarks,
    head: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    let colors = *palette;
    let plain = super::marked_menu_item(palette, marks.chosen, marks.marked);
    move |theme, status| {
        let mut style = plain(theme, status);
        let resting = !marks.chosen && !marks.marked;
        if marks.selected && resting {
            style.background = Some(Background::Color(colors.tagged));
        } else if head && resting {
            style.background = Some(Background::Color(purple(&colors).scale_alpha(FILL_TINT)));
        }
        style
    }
}

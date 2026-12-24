//! Buttons, key caps, chips and the segmented group.

use iced::widget::button as widget_button;
use iced::widget::text::Wrapping;
use iced::widget::{container, row, text, Row};
use iced::{alignment, Color, Element, Length, Theme};

use crate::palette::Palette;
use crate::theme::{self, font_size, size, spacing};

/// Horizontal room inside a button, either side of the label.
pub(in crate::kit) const BUTTON_PADDING_X: f32 = 10.0;

/// How strongly the outline of a key cap shows on a filled button.
const CAP_OUTLINE_ALPHA: f32 = 0.35;

/// What a button stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// The action the dialog is for: filled.
    Primary,
    /// Everything else: outlined.
    Secondary,
    /// An action that deletes: filled in the error color.
    Danger,
    /// An action that deletes, next to others: outlined in the error color.
    DangerOutline,
    /// On a row filled in the accent: outlined in the ink of that row.
    OnAccent,
    /// On a row filled in the accent, the button Enter presses: filled in the ink of that row.
    OnAccentMarked,
    /// An action that answers a warning: outlined in the warning orange.
    Warning,
    /// The button Enter presses while another one is the filled action: outlined in the focus look.
    Focused,
}

impl Tone {
    /// The button has a fill of its own, so what is drawn on it takes the ink of that fill.
    pub const fn is_filled(self) -> bool {
        matches!(self, Self::Primary | Self::Danger | Self::OnAccentMarked)
    }

    /// Filled for the button that is the focus of the dialog, outlined for the
    /// others.
    pub const fn filled_if(filled: bool) -> Self {
        if filled {
            Self::Primary
        } else {
            Self::Secondary
        }
    }
}

/// A chip the user can take away again: the label and a cross. The chip
/// is outlined in the "on" role.
pub fn removable_chip<'a, M: Clone + 'a>(
    label: &str,
    on_remove: M,
    palette: &Palette,
) -> Element<'a, M> {
    let cross = widget_button(text("×").size(font_size::SMALL))
        .padding([0.0, spacing::XS])
        .on_press(on_remove)
        .style(theme::close_button(palette));
    container(
        row![
            text(label.to_owned())
                .size(font_size::SMALL)
                .wrapping(Wrapping::None),
            cross
        ]
        .spacing(spacing::XS)
        .align_y(alignment::Vertical::Center),
    )
    .padding([1.0, spacing::XS])
    .style(theme::own_chip(palette, false))
    .into()
}

/// Key caps, each with a dim word for what the key does, on one line.
pub fn key_hint_line<'a, M: Clone + 'a>(
    hints: &[(&str, &str)],
    palette: &Palette,
) -> Element<'a, M> {
    let groups = hints.iter().map(|(key, verb)| {
        row![
            key_cap(key, palette),
            text((*verb).to_owned())
                .size(font_size::BODY)
                .color(palette.dim_text)
                .wrapping(Wrapping::None),
        ]
        .spacing(spacing::XS)
        .align_y(alignment::Vertical::Center)
        .into()
    });
    Row::with_children(groups)
        .spacing(spacing::L)
        .align_y(alignment::Vertical::Center)
        .into()
}

/// A key as a small outlined cap.
pub fn key_cap<'a, M: Clone + 'a>(label: &str, palette: &Palette) -> Element<'a, M> {
    cap(label, false, palette)
}

/// A key cap in a menu row; on the highlighted (filled) row it is drawn in
/// the highlight's text color so it stays readable.
pub fn key_cap_in_row<'a, M: Clone + 'a>(
    label: &str,
    highlighted: bool,
    palette: &Palette,
) -> Element<'a, M> {
    cap(label, highlighted, palette)
}

/// The one key cap of a highlighted row that an edit acts on: filled in the
/// highlight's text color, so it stands out from the outlined caps beside it.
pub fn key_cap_focused<'a, M: Clone + 'a>(label: &str, palette: &Palette) -> Element<'a, M> {
    let base = theme::key_cap(palette, true);
    let (fill, ink) = (palette.cursor_text, palette.cursor);
    container(
        text(label.to_owned())
            .size(font_size::KEY_CAP)
            .wrapping(Wrapping::None),
    )
    .padding([0.0, spacing::XS - 1.0])
    .style(move |theme: &Theme| {
        let mut style = base(theme);
        style.background = Some(fill.into());
        style.text_color = Some(ink);
        style
    })
    .into()
}

pub(in crate::kit) fn cap<'a, M: Clone + 'a>(
    label: &str,
    on_fill: bool,
    palette: &Palette,
) -> Element<'a, M> {
    let base = theme::key_cap(palette, on_fill);
    container(
        text(label.to_owned())
            .size(font_size::KEY_CAP)
            .wrapping(Wrapping::None),
    )
    .padding([0.0, spacing::XS - 1.0])
    .style(move |theme: &Theme| {
        let mut style = base(theme);
        if on_fill {
            style.border.color = style.border.color.scale_alpha(CAP_OUTLINE_ALPHA);
        }
        style
    })
    .into()
}

/// The key cap on a button of `tone`: in the ink of the button's text, so it stays readable on
/// the fill; on a disabled button in the readable disabled ink.
fn tone_cap<'a, M: Clone + 'a>(
    label: &str,
    tone: Tone,
    enabled: bool,
    palette: &Palette,
) -> Element<'a, M> {
    let ink = if !enabled {
        off_ink(tone, palette)
    } else {
        match tone {
            Tone::Primary => palette.primary_button().1,
            Tone::Danger | Tone::OnAccent => palette.cursor_text,
            Tone::OnAccentMarked => palette.cursor,
            Tone::Secondary | Tone::Focused | Tone::DangerOutline | Tone::Warning => {
                return cap(label, false, palette);
            }
        }
    };
    let base = theme::key_cap(palette, false);
    container(
        text(label.to_owned())
            .size(font_size::KEY_CAP)
            .wrapping(Wrapping::None),
    )
    .padding([0.0, spacing::XS - 1.0])
    .style(move |theme: &Theme| {
        let mut style = base(theme);
        style.text_color = Some(ink);
        style.border.color = ink.scale_alpha(CAP_OUTLINE_ALPHA);
        style
    })
    .into()
}

/// The ink of a disabled button of `tone` on the ground such a button stands on.
fn off_ink(tone: Tone, palette: &Palette) -> Color {
    match tone {
        Tone::OnAccent | Tone::OnAccentMarked => theme::faint_on_cursor(palette),
        Tone::Primary
        | Tone::Secondary
        | Tone::Danger
        | Tone::DangerOutline
        | Tone::Warning
        | Tone::Focused => theme::disabled_ink(palette, palette.panel),
    }
}

fn tone_style(
    palette: &Palette,
    tone: Tone,
) -> impl Fn(&Theme, widget_button::Status) -> widget_button::Style {
    let primary = theme::dialog_button(palette, true);
    let secondary = theme::dialog_button(palette, false);
    let danger = theme::danger_button(palette);
    let danger_outline = theme::danger_outline_button(palette);
    let on_accent = theme::on_accent_button(palette);
    let on_accent_marked = theme::cursor_row_marked_button(palette);
    let warning = theme::space::warning_outline_button(palette);
    let focused = theme::focused_dialog_button(palette);
    let ink = off_ink(tone, palette);
    let border = if matches!(tone, Tone::OnAccent | Tone::OnAccentMarked) {
        ink.scale_alpha(CAP_OUTLINE_ALPHA)
    } else {
        palette.border_inactive
    };
    move |theme, status| {
        let disabled = matches!(status, widget_button::Status::Disabled);
        // A disabled button keeps its fill and outline, only fainter: without
        // them it reads as plain text.
        let shown = if disabled {
            widget_button::Status::Active
        } else {
            status
        };
        let mut style = match tone {
            Tone::Primary => primary(theme, shown),
            Tone::Secondary => secondary(theme, shown),
            Tone::Danger => danger(theme, shown),
            Tone::DangerOutline => danger_outline(theme, shown),
            Tone::OnAccent => on_accent(theme, shown),
            Tone::OnAccentMarked => on_accent_marked(theme, shown),
            Tone::Warning => warning(theme, shown),
            Tone::Focused => focused(theme, shown),
        };
        if disabled {
            style.background = None;
            style.text_color = ink;
            style.border.color = border;
        }
        style
    }
}

pub(in crate::kit) fn label_text<'a, M: Clone + 'a>(label: &str) -> Element<'a, M> {
    text(label.to_owned())
        .size(font_size::BODY)
        .wrapping(Wrapping::None)
        .into()
}

fn sized_button<'a, M: Clone + 'a>(
    content: Element<'a, M>,
    on_press: Option<M>,
    tone: Tone,
    palette: &Palette,
) -> Element<'a, M> {
    widget_button(container(content).center_y(Length::Fill))
        .padding([0.0, BUTTON_PADDING_X])
        .height(size::BUTTON)
        .on_press_maybe(on_press)
        .style(tone_style(palette, tone))
        .into()
}

/// A button of 24 px. `on_press` of `None` disables it.
pub fn button<'a, M: Clone + 'a>(
    label: &str,
    on_press: Option<M>,
    tone: Tone,
    palette: &Palette,
) -> Element<'a, M> {
    sized_button(label_text(label), on_press, tone, palette)
}

fn shrunk_button<'a, M: Clone + 'a>(
    label: &str,
    on_press: Option<M>,
    tone: Tone,
    height: f32,
    palette: &Palette,
) -> Element<'a, M> {
    widget_button(
        container(
            text(label.to_owned())
                .size(font_size::SMALL)
                .wrapping(Wrapping::None),
        )
        .center_y(Length::Fill),
    )
    .padding([0.0, spacing::M - 2.0])
    .height(height)
    .on_press_maybe(on_press)
    .style(tone_style(palette, tone))
    .into()
}

/// A button of 18 px for rows that carry their own actions. `on_press` of
/// `None` disables it.
pub fn small_button<'a, M: Clone + 'a>(
    label: &str,
    on_press: Option<M>,
    tone: Tone,
    palette: &Palette,
) -> Element<'a, M> {
    shrunk_button(label, on_press, tone, size::BUTTON_SMALL, palette)
}

/// A button of 22 px for the bars of a pane. With `on_press` of `None` it is
/// disabled; `tip` is shown either way, and should say why it is disabled.
pub fn compact_button<'a, M: Clone + 'a>(
    label: &str,
    tip: Option<&str>,
    on_press: Option<M>,
    tone: Tone,
    palette: &Palette,
) -> Element<'a, M> {
    let shown = shrunk_button(label, on_press, tone, size::BUTTON_COMPACT, palette);
    match tip {
        Some(words) => super::tooltip(
            shown,
            words.to_owned(),
            iced::widget::tooltip::Position::Bottom,
            palette,
        ),
        None => shown,
    }
}

/// Like [`button`], with a small Enter cap: the button Enter presses.
pub fn enter_button<'a, M: Clone + 'a>(
    label: &str,
    on_press: Option<M>,
    tone: Tone,
    palette: &Palette,
) -> Element<'a, M> {
    let content = row![
        label_text(label),
        tone_cap(ENTER_KEY, tone, on_press.is_some(), palette)
    ]
    .spacing(spacing::XS)
    .align_y(alignment::Vertical::Center);
    sized_button(content.into(), on_press, tone, palette)
}

/// Like [`button`], with a small cap that names the key that presses it.
pub fn key_button<'a, M: Clone + 'a>(
    label: &str,
    key: &str,
    on_press: Option<M>,
    tone: Tone,
    palette: &Palette,
) -> Element<'a, M> {
    let content = row![
        label_text(label),
        tone_cap(key, tone, on_press.is_some(), palette)
    ]
    .spacing(spacing::XS)
    .align_y(alignment::Vertical::Center);
    sized_button(content.into(), on_press, tone, palette)
}

/// The label of the Enter key, on its cap and in the hints.
pub const ENTER_KEY: &str = "↵";

/// A group of buttons of which one is on, like the load setting of Hermes.
pub fn segmented<'a, M: Clone + 'a>(
    options: &[(&str, M)],
    selected: usize,
    enabled: bool,
    palette: &Palette,
) -> Element<'a, M> {
    focusable_segmented(options, selected, enabled, false, palette)
}

/// [`segmented`] for a dialog the keyboard walks through: `focused` outlines
/// the group in the focus look. At rest it looks exactly like [`segmented`].
pub fn focusable_segmented<'a, M: Clone + 'a>(
    options: &[(&str, M)],
    selected: usize,
    enabled: bool,
    focused: bool,
    palette: &Palette,
) -> Element<'a, M> {
    let buttons = options.iter().enumerate().map(|(index, (label, message))| {
        widget_button(container(label_text(label)).center_y(Length::Fill))
            .padding([0.0, BUTTON_PADDING_X])
            .height(size::ROW)
            .on_press_maybe(enabled.then(|| message.clone()))
            .style(theme::segment_button(palette, index == selected))
            .into()
    });
    container(Row::with_children(buttons))
        .style(theme::segment_group_focusable(palette, focused))
        .into()
}

/// A button with an icon instead of a word, and the tooltip that names what it
/// does. `beside` is the text next to the icon, a number (the commits a pull or
/// push moves) or a word where the icon alone does not say enough.
/// `on_press` of `None` disables it.
pub fn icon_button<'a, M: Clone + 'a>(
    shown: super::Icon,
    beside: Option<String>,
    tooltip_label: &str,
    on_press: Option<M>,
    tone: Tone,
    palette: &Palette,
) -> Element<'a, M> {
    let tone_ink = match tone {
        Tone::Primary => palette.primary_button().1,
        Tone::Secondary | Tone::Focused => palette.text,
        Tone::DangerOutline => palette.error,
        Tone::Warning => theme::git::orange(),
        Tone::Danger | Tone::OnAccent => palette.cursor_text,
        Tone::OnAccentMarked => palette.cursor,
    };
    let ink = if on_press.is_none() {
        off_ink(tone, palette)
    } else {
        tone_ink
    };
    let mut content = Row::new()
        .spacing(spacing::XS)
        .align_y(alignment::Vertical::Center)
        .push(super::icon(shown, ink));
    if let Some(shown_text) = beside {
        content = content.push(
            text(shown_text)
                .size(font_size::BODY)
                .color(ink)
                .wrapping(Wrapping::None),
        );
    }
    super::tooltip(
        sized_button(content.into(), on_press, tone, palette),
        tooltip_label.to_owned(),
        iced::widget::tooltip::Position::Bottom,
        palette,
    )
}

/// A button of the toolbar of a page: the label, the key that does the same
/// dim beside it, and a tooltip with the key. With `on_press` of `None` it is
/// disabled and fainter, and its tooltip, which should say why, stays.
pub fn toolbar_button<'a, M: Clone + 'a>(
    label: &str,
    key: Option<&str>,
    tip: &str,
    on_press: Option<M>,
    tone: Tone,
    palette: &Palette,
) -> Element<'a, M> {
    let tone_ink = match tone {
        Tone::Secondary | Tone::Focused | Tone::DangerOutline | Tone::Warning => palette.dim_text,
        Tone::OnAccent => palette.cursor_text,
        Tone::OnAccentMarked => palette.cursor,
        Tone::Primary => palette.primary_button().1.scale_alpha(KEY_ON_FILL_ALPHA),
        Tone::Danger => palette.cursor_text.scale_alpha(KEY_ON_FILL_ALPHA),
    };
    let key_ink = if on_press.is_none() {
        off_ink(tone, palette)
    } else {
        tone_ink
    };
    let mut content = Row::new()
        .spacing(spacing::XS)
        .align_y(alignment::Vertical::Center)
        .push(label_text(label));
    if let Some(shown_key) = key {
        content = content.push(
            text(shown_key.to_owned())
                .size(font_size::SMALL)
                .color(key_ink)
                .wrapping(Wrapping::None),
        );
    }
    let shown_tip = match key {
        Some(shown_key) => format!("{tip} ({shown_key})"),
        None => tip.to_owned(),
    };
    super::tooltip(
        sized_button(content.into(), on_press, tone, palette),
        shown_tip,
        iced::widget::tooltip::Position::Bottom,
        palette,
    )
}

/// How much of a filled button's ink its key keeps.
const KEY_ON_FILL_ALPHA: f32 = 0.7;

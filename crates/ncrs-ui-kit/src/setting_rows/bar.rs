//! The one-line rows of a page: the bar of a folding section and the line of a value with its
//! label, a short description and its control.

use iced::widget::text::Wrapping;
use iced::widget::{column, container, mouse_area, row, text, Column, Row, Space};
use iced::{alignment, Element, Length};

use super::{ink, status_text, RowButton, RowLayout, SettingRow};
use crate::kit;
use crate::palette::Palette;
use crate::theme::{self, font_size, size, spacing};

impl<'a, M: Clone + 'a> SettingRow<'a, M> {
    /// The bar of a section that folds, on one line over a fill of its own: the arrow, the
    /// title in capitals, `summary` dimmed, the buttons and at the right the key that folds it
    /// with `fold_hint` ("open", "close"). Enter and a click on the bar fold the section.
    pub fn section_bar(
        open: bool,
        label: String,
        summary: String,
        fold_hint: String,
        on_toggle: M,
        buttons: Vec<RowButton<M>>,
        palette: &Palette,
    ) -> Self {
        let arrow = status_text((if open { "▾" } else { "▸" }).to_owned(), palette.text);
        let build = |marked: Option<usize>| {
            let colors = ink(palette, marked.is_some());
            let marked_button = marked.and_then(|at| at.checked_sub(1));
            Row::new()
                .push(super::button_row(None, &buttons, marked_button, palette))
                .push(kit::key_cap(kit::ENTER_KEY, &colors))
                .push(kit::dim_line(fold_hint.clone(), &colors))
                .spacing(spacing::M)
                .align_y(alignment::Vertical::Center)
                .into()
        };
        let mut presses = vec![on_toggle.clone()];
        presses.extend(super::pressable(&buttons));
        Self {
            list_indent: Some(0.0),
            layout: RowLayout::SectionBar,
            ..Self::text(label, Some(summary), build(None))
        }
        .with_buttons(presses, build)
        .with_leading(arrow)
        .with_label_action(on_toggle)
    }

    /// The bar of a section that folds, like [`Self::section_bar`], with the title in running
    /// case and the keys at the right as caps with their words: `hints` are `(key, words)`.
    pub fn fold_bar(
        open: bool,
        label: String,
        summary: String,
        hints: Vec<(String, String)>,
        on_toggle: M,
        palette: &Palette,
    ) -> Self {
        let arrow = status_text((if open { "▾" } else { "▸" }).to_owned(), palette.text);
        let build = |marked: Option<usize>| {
            let colors = ink(palette, marked.is_some());
            let mut keys = Row::new()
                .spacing(spacing::M)
                .align_y(alignment::Vertical::Center);
            for (at, (key, words)) in hints.iter().enumerate() {
                if at > 0 {
                    keys = keys.push(kit::dim_line("\u{b7}".to_owned(), &colors));
                }
                keys = keys
                    .push(kit::key_cap(key, &colors))
                    .push(kit::dim_line(words.clone(), &colors));
            }
            keys.into()
        };
        Self {
            list_indent: Some(0.0),
            layout: RowLayout::FoldBar,
            ..Self::text(label, Some(summary), build(None))
        }
        .with_buttons(vec![on_toggle.clone()], build)
        .with_leading(arrow)
        .with_label_action(on_toggle)
    }

    /// A value on one line: the label in a column of its own, the description after it taking
    /// the rest, the control at the right.
    pub fn line(label: String, description: String, control: Element<'a, M>) -> Self {
        Self {
            layout: RowLayout::Line,
            control_width: None,
            ..Self::text(label, Some(description), control)
        }
    }
}

/// How a section bar is drawn: its title in capitals, and whether the row has the cursor.
#[derive(Clone, Copy)]
pub(in crate::setting_rows) struct BarLook {
    pub capitals: bool,
    pub focused: bool,
}

/// The dim summary of a bar and the optional alert that follows it.
pub(in crate::setting_rows) struct BarCaption {
    pub summary: String,
    pub alert: Option<String>,
}

/// The dim summary of a bar on one line, cut with `…` where it does not fit; `alert` follows it
/// in the error colour and is cut with it.
fn summary_line<'a, M: 'a>(
    summary: String,
    alert: Option<String>,
    palette: &Palette,
) -> Element<'a, M> {
    let (dim, error) = (palette.dim_text, palette.error);
    let line = iced::widget::responsive(move |bounds| {
        let joined = match &alert {
            Some(wrong) => format!("{summary} \u{b7} {wrong}"),
            None => summary.clone(),
        };
        let shown = crate::format::fit_end(&joined, bounds.width, font_size::BODY);
        let whole = shown == joined;
        match &alert {
            Some(wrong) if whole => iced::widget::rich_text([
                iced::widget::span::<(), _>(format!("{summary} \u{b7} ")).color(dim),
                iced::widget::span::<(), _>(wrong.clone()).color(error),
            ])
            .size(font_size::BODY)
            .wrapping(Wrapping::None)
            .into(),
            _ => text(shown)
                .size(font_size::BODY)
                .color(dim)
                .wrapping(Wrapping::None)
                .into(),
        }
    });
    container(line)
        .width(Length::Fill)
        .height(font_size::BODY * 1.3)
        .into()
}

pub(in crate::setting_rows) fn section_bar_row<'a, M: Clone + 'a>(
    arrow: Option<Element<'a, M>>,
    title: String,
    caption: BarCaption,
    control: Element<'a, M>,
    toggle: Option<M>,
    look: BarLook,
    palette: &Palette,
) -> Element<'a, M> {
    let BarCaption { summary, alert } = caption;
    let name = text(if look.capitals {
        title.to_uppercase()
    } else {
        title
    })
    .size(font_size::BODY)
    .font(crate::APP_FONT_BOLD)
    .color(palette.text)
    .wrapping(Wrapping::None);
    let mut bar = Row::new()
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center);
    if let Some(lead) = arrow {
        bar = bar.push(lead);
    }
    let filled = container(
        bar.push(name)
            .push(
                container(summary_line(summary, alert, palette))
                    .width(Length::Fill)
                    .clip(true),
            )
            .push(control),
    )
    .padding([spacing::XS, spacing::M])
    .width(Length::Fill)
    .style(theme::statusbar(palette));
    // On the focused row the bar takes the cursor fill from the row instead of its own.
    let bar_fill = if look.focused {
        filled.style(|_| container::Style::default())
    } else {
        filled
    };
    match toggle {
        Some(message) => mouse_area(bar_fill).on_press(message).into(),
        None => bar_fill.into(),
    }
}

pub(in crate::setting_rows) fn line_row<'a, M: Clone + 'a>(
    title: Element<'a, M>,
    description: String,
    control: Element<'a, M>,
    lines_below: Vec<Element<'a, M>>,
    palette: &Palette,
) -> Element<'a, M> {
    let line = row![
        container(title).width(size::LINE_LABEL_WIDTH),
        container(kit::dim_line(description, palette))
            .width(Length::Fill)
            .clip(true),
        control,
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    if lines_below.is_empty() {
        return line.into();
    }
    let under = row![
        Space::new().width(size::LINE_LABEL_WIDTH + spacing::M),
        Column::with_children(lines_below).spacing(spacing::XS / 2.0),
    ];
    column![line, under].into()
}

//! The strips around a mail list: the one-line head, the hint row under it, the footer with the
//! state of the cursor mail, and the strip of an account that cannot be reached.

use iced::widget::text::Wrapping;
use iced::widget::{column, container, row, text, Space};
use iced::{alignment, Element, Length};
use ncrs_i18n::Language;

use crate::hermes_kit::{chip, ChipKind};
use crate::hermes_state::HermesFileState;
use crate::hermes_state_line::{hermes_state_line, HermesStateLine, StateWord};
use crate::kit::{self, Icon};
use crate::palette::Palette;
use crate::theme::{self, font_size, spacing};
use crate::APP_FONT_BOLD;

const STRIP_HEIGHT: f32 = 28.0;

fn dim_text<'a, M: 'a>(content: String, palette: &Palette) -> Element<'a, M> {
    text(content)
        .size(font_size::SMALL)
        .color(palette.dim_text)
        .wrapping(Wrapping::None)
        .into()
}

fn small_link<'a, M: Clone + 'a>(label: String, on_press: M, palette: &Palette) -> Element<'a, M> {
    iced::widget::button(
        text(label)
            .size(font_size::SMALL)
            .color(palette.accent)
            .wrapping(Wrapping::None),
    )
    .padding(0)
    .on_press(on_press)
    .style(theme::named_link_button(palette))
    .into()
}

/// The head of a list: bold title, dim counts, a chip while it still loads, the sort at the right.
#[derive(Debug, Clone, Copy)]
pub struct MailListHead<'a> {
    pub title: &'a str,
    pub counts: &'a str,
    /// `lädt noch · ab 27.11.2024`; empty when the list is complete.
    pub loading: &'a str,
    pub right: &'a str,
    /// The panel with the cursor gets a line in the accent at its top.
    pub active: bool,
}

pub fn mail_list_head<'a, M: Clone + 'a>(
    head: MailListHead<'_>,
    palette: &Palette,
) -> Element<'a, M> {
    let mut cells = row![
        text(head.title.to_owned())
            .size(font_size::FILE)
            .font(APP_FONT_BOLD)
            .color(palette.text)
            .wrapping(Wrapping::None),
        dim_text(head.counts.to_owned(), palette),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    if !head.loading.is_empty() {
        cells = cells.push(
            row![
                kit::icon(Icon::Loader, palette.accent),
                chip(head.loading, ChipKind::Own, None::<M>, palette)
            ]
            .spacing(spacing::XS)
            .align_y(alignment::Vertical::Center),
        );
    }
    cells = cells
        .push(Space::new().width(Length::Fill))
        .push(dim_text(head.right.to_owned(), palette));
    let line = container(cells)
        .padding([0.0, spacing::PANE_INSET])
        .height(STRIP_HEIGHT)
        .width(Length::Fill)
        .align_y(alignment::Vertical::Center);
    let rule: Element<'a, M> = if head.active {
        theme::horizontal_rule(palette.accent)
    } else {
        Space::new().height(1.0).into()
    };
    column![rule, line].into()
}

/// What waits in the plan and what waits for the user, with the link that opens the plan.
#[derive(Debug, Clone)]
pub struct MailHintRow<'a, M> {
    /// `6 warten im Plan`; empty leaves it out.
    pub planned: &'a str,
    /// `2 warten auf dich`; empty leaves it out.
    pub waiting: &'a str,
    /// `5 einsortiert 14:21`: what the last run of the plan did; empty leaves it out.
    pub done: &'a str,
    /// The link to the activity page, shown after `done`.
    pub activity_link: Option<(&'a str, M)>,
    pub plan_link: Option<(&'a str, &'a str, M)>,
}

pub fn mail_hint_row<'a, M: Clone + 'a>(
    hint: MailHintRow<'_, M>,
    palette: &Palette,
) -> Element<'a, M> {
    let mut cells = row![]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center);
    let plain = |content: &str| -> Element<'a, M> {
        text(content.to_owned())
            .size(font_size::SMALL)
            .color(palette.text)
            .wrapping(Wrapping::None)
            .into()
    };
    if !hint.planned.is_empty() {
        cells = cells.push(kit::icon(
            Icon::CircleArrowRight,
            theme::hermes_state_color(palette, HermesFileState::Planned),
        ));
        cells = cells.push(plain(hint.planned));
    }
    if !hint.waiting.is_empty() {
        if !hint.planned.is_empty() {
            cells = cells.push(dim_text("\u{b7}".to_owned(), palette));
        }
        cells = cells.push(kit::icon(
            Icon::CircleHelp,
            theme::hermes_state_color(palette, HermesFileState::Inquiry),
        ));
        cells = cells.push(plain(hint.waiting));
    }
    if !hint.done.is_empty() {
        if !hint.planned.is_empty() || !hint.waiting.is_empty() {
            cells = cells.push(dim_text("\u{b7}".to_owned(), palette));
        }
        cells = cells.push(dim_text(hint.done.to_owned(), palette));
        if let Some((label, on_press)) = hint.activity_link {
            cells = cells.push(dim_text("\u{b7}".to_owned(), palette));
            cells = cells.push(small_link(label.to_owned(), on_press, palette));
        }
    }
    if let Some((label, key, on_press)) = hint.plan_link {
        if !hint.planned.is_empty() || !hint.waiting.is_empty() || !hint.done.is_empty() {
            cells = cells.push(dim_text("\u{b7}".to_owned(), palette));
        }
        cells = cells.push(small_link(label.to_owned(), on_press, palette));
        if !key.is_empty() {
            cells = cells.push(kit::key_cap(key, palette));
        }
    }
    container(cells)
        .padding([0.0, spacing::PANE_INSET])
        .height(STRIP_HEIGHT)
        .width(Length::Fill)
        .align_y(alignment::Vertical::Center)
        .into()
}

/// The foot of a list: the state of the cursor mail in full, the link to its file, the count marked.
#[derive(Debug, Clone)]
pub struct MailListFooter<'a, M> {
    pub state: Option<HermesFileState>,
    pub note: &'a str,
    pub detail: &'a str,
    /// A plain text in place of the state line (`Absender · Betreff · 1 Anhang`), cut with `…`
    /// before it reaches the marked count; empty leaves it out.
    pub plain: &'a str,
    pub file_link: Option<(&'a str, M)>,
    pub marked: &'a str,
    pub lang: Language,
}

pub fn mail_list_footer<'a, M: Clone + 'a>(
    footer: MailListFooter<'_, M>,
    palette: &Palette,
) -> Element<'a, M> {
    let mut left = row![]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center);
    if !footer.plain.is_empty() {
        left = left.push(crate::page_text::ellipsis_line(
            footer.plain.to_owned(),
            font_size::SMALL,
            crate::APP_FONT,
            palette.dim_text,
            crate::page_text::CutAt::End,
        ));
    } else if let Some(state) = footer.state {
        left = left.push(hermes_state_line(
            HermesStateLine {
                word: StateWord::File(state),
                note: footer.note,
                detail: footer.detail,
                with_icon: false,
                word_ink: None,
                detail_ink: palette.dim_text,
                font: font_size::SMALL,
                lang: footer.lang,
            },
            palette,
        ));
    }
    if let Some((label, on_press)) = footer.file_link {
        left = left.push(small_link(label.to_owned(), on_press, palette));
    }
    let cells = row![
        container(left).width(Length::Fill).clip(true),
        dim_text(footer.marked.to_owned(), palette)
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    column![
        theme::horizontal_rule(palette.border_inactive),
        container(cells)
            .padding([0.0, spacing::L])
            .height(STRIP_HEIGHT)
            .width(Length::Fill)
            .clip(true)
            .align_y(alignment::Vertical::Center)
    ]
    .into()
}

/// A strip under the list head: an account that cannot be reached, with what that means.
#[derive(Debug, Clone)]
pub struct TroubleStrip<'a, M> {
    pub title: &'a str,
    pub reason: &'a str,
    pub link: Option<(&'a str, &'a str, M)>,
    pub note: &'a str,
}

pub fn mail_trouble_strip<'a, M: Clone + 'a>(
    strip: TroubleStrip<'_, M>,
    palette: &Palette,
) -> Element<'a, M> {
    let mut first = row![
        kit::icon(Icon::TriangleAlert, palette.error),
        text(strip.title.to_owned())
            .size(font_size::SMALL)
            .color(palette.error)
            .wrapping(Wrapping::None),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center);
    if !strip.reason.is_empty() {
        first = first.push(dim_text(format!("\u{b7} {}", strip.reason), palette));
    }
    first = first.push(Space::new().width(Length::Fill));
    if let Some((label, key, on_press)) = strip.link {
        first = first.push(small_link(label.to_owned(), on_press, palette));
        if !key.is_empty() {
            first = first.push(kit::key_cap(key, palette));
        }
    }
    let mut lines = column![first].spacing(spacing::XS);
    if !strip.note.is_empty() {
        lines = lines.push(
            text(strip.note.to_owned())
                .size(font_size::SMALL)
                .color(palette.dim_text)
                .wrapping(Wrapping::Word),
        );
    }
    container(
        container(lines)
            .padding([spacing::M, spacing::L])
            .width(Length::Fill)
            .style(theme::outlined_in(palette.error)),
    )
    .padding([spacing::XS, 0.0])
    .width(Length::Fill)
    .into()
}

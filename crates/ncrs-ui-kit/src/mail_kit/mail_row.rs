//! One row of a mail list: two lines in the grid of a file row.

use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, mouse_area, row, text, Space};
use iced::{alignment, Color, Element, Font, Length};
use ncrs_core::Selection;
use ncrs_i18n::Language;

use crate::file_row::{state_glyph, tag_star, RowClick};
use crate::format::{ellipsize_end, MONOSPACE_EM};
use crate::hermes_state::{state_label, HermesFileState};
use crate::hermes_state_line::{hermes_state_line, HermesStateLine, StateWord};
use crate::kit::{self, Icon};
use crate::layout::{HERMES_CELL_GAP, HERMES_COLUMN_WIDTH, TAG_COLUMN_WIDTH};
use crate::palette::Palette;
use crate::theme::{self, font_size, size, spacing};
use crate::{APP_FONT, APP_FONT_BOLD};

const DOT_DIAMETER: f32 = 7.0;
const DOT_SLOT: f32 = 14.0;
const MARK_GAP: f32 = 2.0;
const SUBJECT_MARGIN: f32 = 12.0;
const SPINNER_REST: f32 = 0.0;

/// What the mark column of a row says.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MailMarks {
    pub unread: bool,
    pub answered: bool,
    pub attachments: u32,
}

/// How a row stands against the server: gone from it, or its account cannot
/// be reached right now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MailRowState {
    #[default]
    Normal,
    Deleted,
    Stale,
}

#[derive(Debug, Clone, Copy)]
pub struct MailRow<'a> {
    pub marks: MailMarks,
    pub sender: &'a str,
    pub subject: &'a str,
    /// The short account name; empty leaves the column out (one account, or one folder).
    pub account: &'a str,
    pub date: &'a str,
    /// The second line behind the state word: what Hermes did or waits for.
    pub detail: &'a str,
    /// Written in the colour of the state right after the word, with its separator: `: passt in zwei Ziele`.
    pub state_note: &'a str,
    /// `Stand 13:58` at the right end of line 2 of a row from an account that cannot be reached; empty otherwise.
    pub stand: &'a str,
    /// `None` reads as not read yet: line 2 always starts with a state word.
    pub status: Option<HermesFileState>,
    pub state: MailRowState,
    pub mark: Selection,
    pub lang: Language,
}

pub(in crate::mail_kit) fn mark_column<'a, M: 'a>(
    marks: MailMarks,
    deleted: bool,
    ink: Color,
    dot: Color,
) -> Element<'a, M> {
    let dot_slot: Element<'a, M> = if marks.unread {
        crate::badge_dot::badge_dot(dot, DOT_DIAMETER)
    } else {
        Space::new().into()
    };
    let reply_slot: Element<'a, M> = if marks.answered {
        kit::icon(Icon::Reply, ink)
    } else {
        Space::new().into()
    };
    let clip_slot: Element<'a, M> = if deleted {
        kit::icon(Icon::Trash, ink)
    } else if marks.attachments > 0 {
        row![
            kit::icon(Icon::Paperclip, ink),
            text(marks.attachments.to_string())
                .size(font_size::SMALL)
                .color(ink)
                .wrapping(Wrapping::None),
        ]
        .align_y(alignment::Vertical::Center)
        .into()
    } else {
        Space::new().into()
    };
    row![
        container(dot_slot)
            .width(DOT_SLOT)
            .align_x(alignment::Horizontal::Center),
        container(reply_slot).width(size::ICON),
        clip_slot,
    ]
    .spacing(MARK_GAP)
    .align_y(alignment::Vertical::Center)
    .width(size::MAIL_MARK_COLUMN)
    .into()
}

pub fn mail_row<'a, 'text, M: Clone + 'a>(
    mail: MailRow<'text>,
    panel_active: bool,
    palette: &Palette,
    on_click: impl Fn(RowClick) -> M,
) -> Element<'a, M> {
    mail_row_fitted(mail, None, panel_active, palette, on_click)
}

/// Characters of the monospace font that fit in `pixels` at `size`.
fn chars_in(pixels: f32, size: f32) -> usize {
    (pixels / (size * MONOSPACE_EM)).floor().max(1.0) as usize
}

/// The sender and subject cut with an ellipsis to the room a list `list_width` wide leaves them.
fn fitted_texts(mail: &MailRow<'_>, list_width: f32) -> (String, String) {
    let sender = ellipsize_end(
        mail.sender,
        chars_in(size::MAIL_SENDER_COLUMN, font_size::FILE),
    );
    let (gaps, account) = if mail.account.is_empty() {
        (2.0, 0.0)
    } else {
        (3.0, size::MAIL_ACCOUNT_COLUMN)
    };
    let beside = TAG_COLUMN_WIDTH
        + size::MAIL_MARK_COLUMN
        + HERMES_COLUMN_WIDTH
        + 2.0 * spacing::CELL_PADDING_X
        + size::MAIL_SENDER_COLUMN
        + account
        + size::MAIL_DATE_COLUMN
        + gaps * size::COLUMN_GAP
        + SUBJECT_MARGIN;
    let subject = ellipsize_end(mail.subject, chars_in(list_width - beside, font_size::FILE));
    (sender, subject)
}

/// [`mail_row`] with the sender and subject cut by an ellipsis instead of clipped, for a list
/// `list_width` pixels wide.
pub fn mail_row_fitted<'a, 'text, M: Clone + 'a>(
    mail: MailRow<'text>,
    list_width: Option<f32>,
    panel_active: bool,
    palette: &Palette,
    on_click: impl Fn(RowClick) -> M,
) -> Element<'a, M> {
    let (sender_text, subject_text) = match list_width {
        Some(width) => fitted_texts(&mail, width),
        None => (mail.sender.to_owned(), mail.subject.to_owned()),
    };
    let highlighted = mail.mark.cursor && panel_active;
    let faded = mail.state != MailRowState::Normal && !highlighted;
    let ink = if faded {
        palette.dim_text
    } else {
        theme::row_text_color(palette, false, highlighted, mail.mark.tagged, panel_active)
    };
    let quiet = if highlighted { ink } else { palette.dim_text };
    let dot = if highlighted {
        ink
    } else {
        palette.primary_button().0
    };
    let sender_font = if mail.marks.unread {
        APP_FONT_BOLD
    } else {
        APP_FONT
    };
    let line = |content: &str, font: Font, color: Color| -> Element<'a, M> {
        text(content.to_owned())
            .size(font_size::FILE)
            .font(font)
            .color(color)
            .wrapping(Wrapping::None)
            .into()
    };
    let flexible = |content: Element<'a, M>, portion: u16| {
        container(content)
            .width(Length::FillPortion(portion))
            .clip(true)
    };
    let fixed = |content: Element<'a, M>, width: f32| container(content).width(width).clip(true);
    let mut first_line = row![
        fixed(
            line(&sender_text, sender_font, ink),
            size::MAIL_SENDER_COLUMN
        ),
        flexible(line(&subject_text, APP_FONT, ink), 1),
    ]
    .spacing(size::COLUMN_GAP);
    if !mail.account.is_empty() {
        first_line = first_line.push(fixed(
            crate::hermes_kit::chip(
                mail.account,
                crate::hermes_kit::ChipKind::Automatic,
                None::<M>,
                palette,
            ),
            size::MAIL_ACCOUNT_COLUMN,
        ));
    }
    first_line = first_line.push(
        fixed(line(mail.date, APP_FONT, quiet), size::MAIL_DATE_COLUMN)
            .align_x(alignment::Horizontal::Right),
    );
    let shown_state = mail.status.unwrap_or(HermesFileState::Unread);
    let second_text = container(hermes_state_line(
        HermesStateLine {
            word: StateWord::File(shown_state),
            note: mail.state_note,
            detail: mail.detail,
            with_icon: false,
            word_ink: highlighted.then_some(ink),
            detail_ink: quiet,
            font: font_size::SMALL,
            lang: mail.lang,
        },
        palette,
    ))
    .width(Length::Fill)
    .clip(true);
    let second_line = row![
        second_text,
        text(mail.stand.to_owned())
            .size(font_size::SMALL)
            .color(quiet)
            .wrapping(Wrapping::None)
    ]
    .align_y(alignment::Vertical::Center)
    .width(Length::Fill);
    let status: Element<'a, M> = kit::tooltip(
        state_glyph(shown_state, palette, SPINNER_REST),
        state_label(shown_state, mail.lang).to_owned(),
        iced::widget::tooltip::Position::Top,
        palette,
    );
    let content = row![
        tag_star(
            mail.mark,
            panel_active,
            palette,
            size::MAIL_ROW,
            on_click(RowClick::Tag)
        ),
        mark_column(mail.marks, mail.state == MailRowState::Deleted, quiet, dot),
        column![first_line, second_line]
            .spacing(spacing::XS)
            .width(Length::Fill),
        container(status)
            .padding(iced::Padding::ZERO.left(HERMES_CELL_GAP))
            .width(HERMES_COLUMN_WIDTH)
            .clip(true),
    ]
    .align_y(alignment::Vertical::Center);
    let clicks = mouse_area(content.width(Length::Fill))
        .on_press(on_click(RowClick::Cursor))
        .on_double_click(on_click(RowClick::Open));
    let built = button(clicks)
        .padding([0.0, spacing::CELL_PADDING_X])
        .height(size::MAIL_ROW)
        .width(Length::Fill)
        .style(theme::row(
            palette,
            mail.mark.tagged,
            mail.mark.cursor,
            panel_active,
        ));
    column![built, theme::horizontal_rule(palette.border_inactive)].into()
}

/// The titles over a mail list, in the columns of [`mail_row`].
#[derive(Debug, Clone, Copy)]
pub struct MailColumnTitles<'a> {
    pub sender: &'a str,
    pub subject: &'a str,
    /// Empty leaves the column out, as in the rows.
    pub account: &'a str,
    pub date: &'a str,
    pub hermes: &'a str,
}

pub fn mail_column_titles<'a, M: 'a>(
    titles: MailColumnTitles<'_>,
    palette: &Palette,
) -> Element<'a, M> {
    let title = |content: &str| -> Element<'a, M> {
        text(content.to_owned())
            .size(font_size::SMALL)
            .color(palette.dim_text)
            .wrapping(Wrapping::None)
            .into()
    };
    let fixed = |content: Element<'a, M>, width: f32| container(content).width(width).clip(true);
    let mut cells = row![
        Space::new().width(TAG_COLUMN_WIDTH + size::MAIL_MARK_COLUMN),
        row![
            fixed(title(titles.sender), size::MAIL_SENDER_COLUMN),
            container(title(titles.subject))
                .width(Length::Fill)
                .clip(true),
        ]
        .spacing(size::COLUMN_GAP)
        .width(Length::Fill),
    ];
    let mut columns = row![].spacing(size::COLUMN_GAP);
    if !titles.account.is_empty() {
        columns = columns.push(fixed(title(titles.account), size::MAIL_ACCOUNT_COLUMN));
    }
    columns = columns.push(
        fixed(title(titles.date), size::MAIL_DATE_COLUMN).align_x(alignment::Horizontal::Right),
    );
    cells = cells.push(columns).push(
        container(title(titles.hermes))
            .padding(iced::Padding::ZERO.left(HERMES_CELL_GAP))
            .width(HERMES_COLUMN_WIDTH)
            .clip(true),
    );
    container(cells.align_y(alignment::Vertical::Center))
        .padding([0.0, spacing::CELL_PADDING_X])
        .height(size::COLUMN_HEADER)
        .width(Length::Fill)
        .into()
}

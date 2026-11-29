//! One mail of the filing plan for a mailbox: the sender and what the rule does with the
//! attachment on line one, the subject and what was recognised on line two, the lines of a
//! problem or a choice under them, and the buttons that answer it.

use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, mouse_area, row, text, Space};
use iced::{alignment, Color, Element, Length};
use ncrs_core::Selection;

use super::mail_row::{mark_column, MailMarks};
use crate::file_row::{state_glyph, tag_star, RowClick};
use crate::hermes_kit::{chip, target_chip, ChipKind};
use crate::hermes_state::HermesFileState;
use crate::kit::{self, Icon, Tone};
use crate::layout::{HERMES_CELL_GAP, TAG_COLUMN_WIDTH};
use crate::palette::Palette;
use crate::theme::{self, font_size, size, spacing};
use crate::{APP_FONT, APP_FONT_BOLD};

const NAME_COLUMN: f32 = 258.0;
const DATE_COLUMN: f32 = 90.0;
const OK_CHIP_GAP: f32 = 8.0;
/// The room of the state glyph after the date: the glyph and its gap.
const GLYPH_COLUMN: f32 = 32.0;
/// What the `OK 2 von 3` chip takes with its gap.
const OK_CHIP_WIDTH: f32 = 112.0;
/// The width of a character of `what`, which is set in the file size.
const WHAT_GLYPH_WIDTH: f32 = 7.3;
/// What a scrollbar and the row's own padding take at the end.
const ROW_RESERVE: f32 = 14.0;
const LINE_GAP: f32 = 2.0;
const ROW_PADDING_Y: f32 = 3.0;

/// The colour a piece of text of a plan row is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanInk {
    Plain,
    /// A file that comes new into its target.
    New,
    /// Waits for the user.
    Warn,
    /// Cannot be done.
    Error,
    Dim,
}

impl PlanInk {
    pub fn color(self, palette: &Palette) -> Color {
        match self {
            Self::Plain => palette.text,
            Self::New => theme::hermes_state_color(palette, HermesFileState::Filed),
            Self::Warn => theme::hermes_state_color(palette, HermesFileState::Inquiry),
            Self::Error => palette.error,
            Self::Dim => palette.dim_text,
        }
    }
}

/// One target a mail fits: its chip, where the file would go, and where the mail would go.
#[derive(Debug, Clone)]
pub struct PlanCandidate {
    pub chip_index: usize,
    pub chip: String,
    pub text: String,
    pub mail_note: String,
}

/// A button under the row.
#[derive(Debug)]
pub struct PlanAction<M> {
    pub label: String,
    pub key: Option<&'static str>,
    pub on_press: M,
    /// The keyboard is on it.
    pub marked: bool,
}

#[derive(Debug)]
pub struct PlanMailRow<M> {
    pub marks: MailMarks,
    pub account: String,
    pub sender: String,
    pub subject: String,
    /// Line one, right of the sender: what happens to the attachment.
    pub what: String,
    pub what_ink: PlanInk,
    /// `OK 2 von 3`; empty leaves the chip out.
    pub ok: String,
    /// The date, or `Stand 13:58` for a mail of an account that cannot be reached.
    pub date: String,
    pub status: HermesFileState,
    /// Line two, right of the subject.
    pub recognised: String,
    /// A dim line in the name column under the subject, as `2. Anhang x.pdf`.
    pub name_extra: String,
    /// Lines under line two, in the column of `what`.
    pub extra: Vec<(String, PlanInk)>,
    pub candidates: Vec<PlanCandidate>,
    pub actions: Vec<PlanAction<M>>,
    /// The run leaves the mail alone: its texts are dim.
    pub left_alone: bool,
    pub mark: Selection,
}

fn piece<'a, M: 'a>(content: &str, size: f32, color: Color, font: iced::Font) -> Element<'a, M> {
    text(content.to_owned())
        .size(size)
        .font(font)
        .color(color)
        .wrapping(Wrapping::None)
        .into()
}

fn cell<'a, M: 'a>(content: Element<'a, M>, width: f32) -> Element<'a, M> {
    container(content).width(width).clip(true).into()
}

fn stretch<'a, M: 'a>(content: Element<'a, M>) -> Element<'a, M> {
    container(content).width(Length::Fill).clip(true).into()
}

fn lead_space<'a, M: 'a>() -> Element<'a, M> {
    Space::new()
        .width(TAG_COLUMN_WIDTH + size::MAIL_MARK_COLUMN + spacing::CELL_PADDING_X)
        .into()
}

fn tail_space<'a, M: 'a>() -> Element<'a, M> {
    Space::new().width(DATE_COLUMN + GLYPH_COLUMN).into()
}

/// How many characters `what` (line one, right of the name) has room for in a pane of
/// `pane_width`; a longer text is to be cut in the middle by the caller.
pub fn plan_what_chars(pane_width: f32, has_ok: bool) -> usize {
    let taken = TAG_COLUMN_WIDTH
        + size::MAIL_MARK_COLUMN
        + 2.0 * spacing::CELL_PADDING_X
        + NAME_COLUMN
        + DATE_COLUMN
        + GLYPH_COLUMN
        + ROW_RESERVE
        + if has_ok { OK_CHIP_WIDTH } else { 0.0 };
    ((pane_width - taken) / WHAT_GLYPH_WIDTH).floor().max(1.0) as usize
}

/// The titles over the rows, in their columns.
pub fn plan_mail_header<'a, M: Clone + 'a>(
    name: &str,
    what: &str,
    palette: &Palette,
) -> Element<'a, M> {
    container(
        row![
            lead_space(),
            cell(
                piece(name, font_size::SMALL, palette.dim_text, APP_FONT),
                NAME_COLUMN
            ),
            piece(what, font_size::SMALL, palette.dim_text, APP_FONT),
        ]
        .align_y(alignment::Vertical::Center),
    )
    .height(size::COLUMN_HEADER)
    .width(Length::Fill)
    .align_y(alignment::Vertical::Center)
    .into()
}

/// The heading over a group of rows: an icon in the colour of the state, the words and the count.
pub fn plan_group_head<'a, M: Clone + 'a>(
    state: HermesFileState,
    label: &str,
    palette: &Palette,
) -> Element<'a, M> {
    let color = theme::hermes_state_color(palette, state);
    container(
        row![
            kit::icon(Icon::CircleHelp, color),
            piece(label, font_size::SMALL, color, APP_FONT),
        ]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center),
    )
    .padding([spacing::XS, spacing::CELL_PADDING_X])
    .width(Length::Fill)
    .style(move |_| container::background(palette_ground(color)))
    .into()
}

fn palette_ground(accent: Color) -> Color {
    Color { a: 0.08, ..accent }
}

pub fn plan_mail_row<'a, M: Clone + 'a>(
    mail: PlanMailRow<M>,
    panel_active: bool,
    palette: &Palette,
    on_click: impl Fn(RowClick) -> M,
) -> Element<'a, M> {
    let highlighted = mail.mark.cursor && panel_active;
    let faded = mail.left_alone && !highlighted;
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

    let mut name = row![]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center);
    if !mail.account.is_empty() {
        name = name.push(chip::<M>(&mail.account, ChipKind::Automatic, None, palette));
    }
    name = name.push(piece(&mail.sender, font_size::FILE, ink, APP_FONT_BOLD));

    let mut what = row![stretch(piece(
        &mail.what,
        font_size::FILE,
        mail.what_ink.color(palette),
        APP_FONT
    ))]
    .spacing(OK_CHIP_GAP)
    .align_y(alignment::Vertical::Center);
    if !mail.ok.is_empty() {
        what = what.push(chip::<M>(&mail.ok, ChipKind::Automatic, None, palette));
    }
    let first_line = row![
        cell(name.into(), NAME_COLUMN),
        stretch(what.into()),
        container(piece(&mail.date, font_size::SMALL, quiet, APP_FONT))
            .width(DATE_COLUMN)
            .align_x(alignment::Horizontal::Right),
        container(state_glyph(mail.status, palette, 0.0))
            .padding(iced::Padding::ZERO.left(HERMES_CELL_GAP))
            .width(GLYPH_COLUMN)
            .clip(true),
    ]
    .align_y(alignment::Vertical::Center);
    let second_line = row![
        cell(
            piece(&mail.subject, font_size::FILE, ink, APP_FONT),
            NAME_COLUMN
        ),
        stretch(piece(&mail.recognised, font_size::SMALL, quiet, APP_FONT)),
        tail_space(),
    ]
    .align_y(alignment::Vertical::Center);

    let mut lines = column![first_line, second_line].spacing(LINE_GAP);
    if !mail.name_extra.is_empty() || !mail.extra.is_empty() {
        let words: Vec<Element<'a, M>> = mail
            .extra
            .iter()
            .map(|(shown, wanted)| piece(shown, font_size::SMALL, wanted.color(palette), APP_FONT))
            .collect();
        lines = lines.push(
            row![
                cell(
                    piece(
                        &mail.name_extra,
                        font_size::SMALL,
                        palette.dim_text,
                        APP_FONT
                    ),
                    NAME_COLUMN
                ),
                stretch(column(words).into()),
                tail_space(),
            ]
            .align_y(alignment::Vertical::Center),
        );
    }
    let marks = row![
        tag_star(
            mail.mark,
            panel_active,
            palette,
            size::MAIL_ROW,
            on_click(RowClick::Tag)
        ),
        mark_column(mail.marks, false, quiet, dot),
    ];
    let content = row![marks, lines.width(Length::Fill)].align_y(alignment::Vertical::Top);
    let clicks = mouse_area(content.width(Length::Fill))
        .on_press(on_click(RowClick::Cursor))
        .on_double_click(on_click(RowClick::Open));
    let built = button(clicks)
        .padding([ROW_PADDING_Y, spacing::CELL_PADDING_X])
        .width(Length::Fill)
        .style(theme::row(
            palette,
            mail.mark.tagged,
            mail.mark.cursor,
            panel_active,
        ));
    let mut page = column![built];
    for candidate in mail.candidates {
        page = page.push(
            container(
                row![
                    lead_space(),
                    target_chip::<M>(candidate.chip_index, &candidate.chip, palette),
                    piece(&candidate.text, font_size::SMALL, palette.text, APP_FONT),
                    piece(
                        &candidate.mail_note,
                        font_size::SMALL,
                        palette.dim_text,
                        APP_FONT
                    ),
                ]
                .spacing(spacing::M)
                .align_y(alignment::Vertical::Center),
            )
            .padding([LINE_GAP, 0.0]),
        );
    }
    if !mail.actions.is_empty() {
        let mut buttons = row![lead_space()]
            .spacing(spacing::M)
            .align_y(alignment::Vertical::Center);
        for action in mail.actions {
            let tone = if action.marked {
                Tone::Primary
            } else {
                Tone::Secondary
            };
            buttons = buttons.push(match action.key {
                Some(key) => {
                    kit::key_button(&action.label, key, Some(action.on_press), tone, palette)
                }
                None => kit::button(&action.label, Some(action.on_press), tone, palette),
            });
        }
        page = page.push(container(buttons).padding([spacing::XS, 0.0]));
    }
    column![page, theme::horizontal_rule(palette.border_inactive)].into()
}

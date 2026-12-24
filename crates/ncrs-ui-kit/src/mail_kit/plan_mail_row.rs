//! One mail of the filing plan for a mailbox: the sender and what the rule does with the
//! attachment on line one, the subject and what was recognised on line two, the lines of a
//! problem or a choice under them, and the buttons that answer it.

use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, mouse_area, row, text, Space};
use iced::{alignment, Color, Element, Length};
use ncrs_core::Selection;

use super::mail_row::{compact_marks, MailMarks, COMPACT_MARKS_WIDTH};
use crate::file_row::{state_glyph_inked, tag_star_of_width, RowClick};
use crate::hermes_kit::{chip, chip_on_row, target_chip, ChipKind};
use crate::hermes_state::HermesFileState;
use crate::kit::{self, Tone};
use crate::layout::HERMES_CELL_GAP;
use crate::palette::Palette;
use crate::theme::{self, font_size, size, spacing};
use crate::{APP_FONT, APP_FONT_BOLD};

const DATE_COLUMN: f32 = 90.0;
const OK_CHIP_GAP: f32 = 8.0;
/// The room of the state glyph after the date: the glyph and its gap.
const GLYPH_COLUMN: f32 = 32.0;
/// The star column and the marks behind it, as the board packs them.
const PLAN_STAR_COLUMN: f32 = 12.0;
const PLAN_MARKS_WIDTH: f32 = PLAN_STAR_COLUMN + COMPACT_MARKS_WIDTH;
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
    /// Waits for the user: in plain light text, the amber stays for the keyboard focus.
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
            Self::Warn => palette.text,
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
    /// What a hover over the `OK` chip explains.
    pub ok_tip: String,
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

fn stretch<'a, M: 'a>(content: Element<'a, M>) -> Element<'a, M> {
    container(content).width(Length::Fill).clip(true).into()
}

fn lead_space<'a, M: 'a>() -> Element<'a, M> {
    Space::new()
        .width(PLAN_MARKS_WIDTH + spacing::CELL_PADDING_X)
        .into()
}

fn tail_space<'a, M: 'a>() -> Element<'a, M> {
    Space::new().width(DATE_COLUMN + GLYPH_COLUMN).into()
}

/// How many characters the text and the note of a candidate line have beside its target chip in
/// a pane of `pane_width`.
pub fn plan_candidate_chars(pane_width: f32, chip: &str) -> usize {
    let chip_width = chip.chars().count() as f32 * WHAT_GLYPH_WIDTH + 4.0 * spacing::XS;
    let taken = PLAN_MARKS_WIDTH
        + 2.0 * spacing::CELL_PADDING_X
        + chip_width
        + 2.0 * spacing::M
        + ROW_RESERVE;
    ((pane_width - taken) / WHAT_GLYPH_WIDTH).floor().max(1.0) as usize
}

/// What stays of the rule name when the path needs the room.
const MIN_RULE_CHARS: usize = 12;
/// The arrow between the rule and the path in the text of a candidate.
const RULE_ARROW: &str = " \u{2192} ";

/// The rule name is cut first, then the middle folders of the path; the last folder and the
/// file name stay readable.
fn rule_and_path_cut(rule: &str, path: &str, max_chars: usize) -> String {
    let arrow = RULE_ARROW.chars().count();
    let path_chars = path.chars().count();
    let rule_room = max_chars.saturating_sub(arrow + path_chars);
    if rule_room >= MIN_RULE_CHARS {
        let shown_rule = crate::format::ellipsize_end(rule, rule_room);
        return format!("{shown_rule}{RULE_ARROW}{path}");
    }
    let short_rule = crate::format::ellipsize_end(rule, MIN_RULE_CHARS);
    let path_room = max_chars.saturating_sub(arrow + short_rule.chars().count());
    let shown_path = match path.rsplit_once(['/', '\\']) {
        Some((folders, name)) if name.chars().count() + MIN_FOLDER_CHARS < path_room => {
            let sep = &path[folders.len()..folders.len() + 1];
            let folders_room = path_room - name.chars().count() - 1;
            format!(
                "{}{sep}{name}",
                crate::format::ellipsize_path_middle(folders, folders_room)
            )
        }
        _ => crate::format::ellipsize_keeping_folder(path, path_room),
    };
    format!("{short_rule}{RULE_ARROW}{shown_path}")
}

/// The least room the folders of a path get before the file name is cut instead.
const MIN_FOLDER_CHARS: usize = 6;

/// `what` cut to `max_chars`: the rule name gives way first, then the middle folders of the
/// target, and the last folder and the file name stay; a text without a path gives up the
/// same share of its middle.
pub fn plan_what_cut(what: &str, max_chars: usize) -> String {
    let count = what.chars().count();
    if count <= max_chars {
        return what.to_owned();
    }
    if let Some((rule, path)) = what
        .split_once(RULE_ARROW)
        .filter(|(_, path)| path.contains(['/', '\\']))
    {
        return rule_and_path_cut(rule, path, max_chars);
    }
    if what.contains(['/', '\\']) {
        return crate::format::ellipsize_keeping_folder(what, max_chars);
    }
    let kept = max_chars.saturating_sub(1);
    let head = kept.div_ceil(2);
    let tail = kept - head;
    let mut cut: String = what.chars().take(head).collect();
    cut.push('\u{2026}');
    cut.extend(what.chars().skip(count - tail));
    cut
}

#[derive(Debug)]
pub struct PlanGroupHead<'a, M> {
    pub state: HermesFileState,
    pub label: &'a str,
    pub open: bool,
    pub has_focus: bool,
    pub on_toggle: M,
}

/// The heading over a group of rows, which folds it: an arrow, an icon in the colour of the
/// state, the words and the count.
pub fn plan_group_head<'a, M: Clone + 'a>(
    head: PlanGroupHead<'_, M>,
    palette: &Palette,
) -> Element<'a, M> {
    let color = theme::hermes_state_color(palette, head.state);
    let arrow = if head.open { "\u{25be}" } else { "\u{25b8}" };
    let line = container(
        row![
            piece(arrow, font_size::SMALL, color, APP_FONT),
            kit::icon(crate::hit_card::state_icon(head.state), color),
            piece(head.label, font_size::SMALL, color, APP_FONT),
        ]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center),
    )
    .padding([spacing::XS, spacing::CELL_PADDING_X])
    .width(Length::Fill);
    let ground = if head.has_focus {
        line.style(theme::git::section_head_focused(palette))
    } else {
        line.style(move |_| container::background(palette_ground(color)))
    };
    mouse_area(ground)
        .interaction(iced::mouse::Interaction::Pointer)
        .on_press(head.on_toggle)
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
    let on_tint = highlighted || (mail.mark.tagged && panel_active);
    let faded = mail.left_alone && !on_tint;
    let ink = if faded {
        palette.dim_text
    } else {
        theme::row_text_color(palette, false, highlighted, mail.mark.tagged, panel_active)
    };
    let quiet = if on_tint { ink } else { palette.dim_text };
    let dot = if on_tint {
        ink
    } else {
        palette.primary_button().0
    };

    let mut name = row![]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center);
    if !mail.account.is_empty() {
        name = name.push(if on_tint {
            chip_on_row::<M>(&mail.account, ink)
        } else {
            chip::<M>(&mail.account, ChipKind::Automatic, None, palette)
        });
    }
    name = name.push(piece(&mail.sender, font_size::FILE, ink, APP_FONT_BOLD));
    name = name.push(stretch(piece(
        &format!("\u{b7} {}", mail.subject),
        font_size::FILE,
        ink,
        APP_FONT,
    )));
    let first_line = row![
        stretch(name.into()),
        container(piece(&mail.date, font_size::SMALL, quiet, APP_FONT))
            .width(DATE_COLUMN)
            .align_x(alignment::Horizontal::Right),
        container(state_glyph_inked(
            mail.status,
            palette,
            0.0,
            on_tint.then_some(ink)
        ))
        .padding(iced::Padding::ZERO.left(HERMES_CELL_GAP))
        .width(GLYPH_COLUMN)
        .clip(true),
    ]
    .align_y(alignment::Vertical::Center);
    // The target has a line of its own over the full width: the file name is shown whole.
    let target_line = row![
        stretch(piece(
            &mail.what,
            font_size::FILE,
            if on_tint {
                ink
            } else {
                mail.what_ink.color(palette)
            },
            APP_FONT
        )),
        tail_space(),
    ]
    .align_y(alignment::Vertical::Center);
    let mut third = row![stretch(piece(
        &mail.recognised,
        font_size::SMALL,
        quiet,
        APP_FONT
    ))]
    .spacing(OK_CHIP_GAP)
    .align_y(alignment::Vertical::Center);
    if !mail.ok.is_empty() {
        let ok_chip = if on_tint {
            chip_on_row::<M>(&mail.ok, ink)
        } else {
            chip::<M>(&mail.ok, ChipKind::Automatic, None, palette)
        };
        third = third.push(kit::tooltip(
            ok_chip,
            mail.ok_tip.clone(),
            iced::widget::tooltip::Position::Bottom,
            palette,
        ));
    }
    let third_line = row![third, tail_space()].align_y(alignment::Vertical::Center);

    let mut lines = column![first_line, target_line].spacing(LINE_GAP);
    for (shown, wanted) in &mail.extra {
        lines = lines.push(row![
            stretch(piece(
                shown,
                font_size::SMALL,
                if on_tint { ink } else { wanted.color(palette) },
                APP_FONT
            )),
            tail_space(),
        ]);
    }
    lines = lines.push(third_line);
    if !mail.name_extra.is_empty() {
        lines = lines.push(row![
            stretch(piece(&mail.name_extra, font_size::SMALL, quiet, APP_FONT)),
            tail_space(),
        ]);
    }
    let marks = row![
        tag_star_of_width(
            mail.mark,
            panel_active,
            palette,
            size::MAIL_ROW,
            PLAN_STAR_COLUMN,
            on_click(RowClick::Tag)
        ),
        container(compact_marks(mail.marks, quiet, dot))
            .height(size::MAIL_ROW)
            .align_y(alignment::Vertical::Center),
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

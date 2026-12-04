//! The compact dialog in which a rule proposed from mail is confirmed: a few fields in one
//! line each, the dry run over the mails above the fold and the two buttons. It sits at the
//! top right so the page it came from stays in view.

use iced::widget::text::Wrapping;
use iced::widget::{column, container, row, text, Column, Row};
use iced::{alignment, Element, Length, Padding};

use crate::hermes_kit::{self as page_kit, ProbeRow, CONTROL_HEIGHT, GAP_S, GAP_XS};
use crate::kit;
use crate::palette::Palette;
use crate::theme::{self, font_size, spacing};
use crate::APP_FONT_BOLD;

const CARD_WIDTH: f32 = 724.0;
const LABEL_WIDTH: f32 = 110.0;
const OFFSET_TOP: f32 = 40.0;
const OFFSET_RIGHT: f32 = 32.0;

/// A field of the dialog with its label.
pub struct MailConfirmRow<'a, M> {
    pub label: String,
    pub control: Element<'a, M>,
}

/// The mails and files of a dry run, already worded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailProbeResult {
    /// In the colour of success, after the heading.
    pub good: String,
    /// Dimmed after `good`.
    pub rest: String,
    pub explain: String,
    /// The heads of the two columns of the table.
    pub heads: (String, String),
    pub rows: Vec<ProbeRow>,
    pub more: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MailProbe {
    /// Waiting for the dry run, or what went wrong with it.
    Note {
        text: String,
        is_error: bool,
    },
    Result(MailProbeResult),
}

pub struct MailConfirm<'a, M> {
    pub title: String,
    pub subtitle: String,
    /// Where the rule comes from, above the fields.
    pub intro: Option<String>,
    pub rows: Vec<MailConfirmRow<'a, M>>,
    pub probe_heading: String,
    pub probe: MailProbe,
    /// The buttons from left to right, the primary one last.
    pub buttons: Vec<Element<'a, M>>,
}

fn field_row<'a, M: Clone + 'a>(
    row_of: MailConfirmRow<'a, M>,
    palette: &Palette,
) -> Element<'a, M> {
    row![
        container(page_kit::value_dim(row_of.label, palette))
            .width(LABEL_WIDTH)
            .height(CONTROL_HEIGHT)
            .align_y(alignment::Vertical::Center),
        container(row_of.control).width(Length::Fill),
    ]
    .spacing(GAP_S)
    .align_y(alignment::Vertical::Center)
    .into()
}

fn probe_view<'a, M: 'a>(heading: String, probe: MailProbe, palette: &Palette) -> Element<'a, M> {
    let mut body = Column::new().spacing(GAP_XS);
    let title = text(heading)
        .font(APP_FONT_BOLD)
        .size(font_size::BODY)
        .color(palette.text)
        .wrapping(Wrapping::None);
    match probe {
        MailProbe::Note { text, is_error } => {
            body = body.push(title).push(if is_error {
                page_kit::error_line(text, palette)
            } else {
                page_kit::hint(text, palette)
            });
        }
        MailProbe::Result(result) => {
            body = body
                .push(
                    Row::new()
                        .push(title)
                        .push(page_kit::value_in(result.good, palette.success))
                        .push(page_kit::value_dim(result.rest, palette))
                        .spacing(GAP_S)
                        .align_y(alignment::Vertical::Center)
                        .wrap()
                        .vertical_spacing(GAP_XS),
                )
                .push(page_kit::hint(result.explain, palette));
            body = body.push(page_kit::probe_table(result.heads, result.rows, palette));
            if let Some(more) = result.more {
                body = body.push(page_kit::hint(more, palette));
            }
        }
    }
    body.into()
}

pub fn mail_confirm_dialog<'a, M: Clone + 'a>(
    confirm: MailConfirm<'a, M>,
    palette: &Palette,
) -> Element<'a, M> {
    let header = row![
        text(confirm.title)
            .font(APP_FONT_BOLD)
            .size(font_size::HEADER)
            .color(palette.text)
            .wrapping(Wrapping::None),
        text(confirm.subtitle)
            .size(font_size::HEADER)
            .color(palette.dim_text)
            .wrapping(Wrapping::None),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center)
    .padding(Padding {
        left: spacing::L,
        right: spacing::M,
        top: spacing::M,
        bottom: spacing::M,
    });
    let mut fields = Column::new().spacing(GAP_XS);
    if let Some(intro) = confirm.intro {
        fields = fields.push(page_kit::hint(intro, palette));
    }
    for field in confirm.rows {
        fields = fields.push(field_row(field, palette));
    }
    let buttons = Row::with_children(confirm.buttons)
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center);
    let card = container(column![
        header,
        kit::divider(palette),
        container(fields).padding(spacing::XL),
        kit::divider(palette),
        container(probe_view(confirm.probe_heading, confirm.probe, palette))
            .padding(spacing::XL)
            .width(Length::Fill),
        kit::divider(palette),
        container(buttons)
            .padding(spacing::M)
            .width(Length::Fill)
            .align_x(alignment::Horizontal::Right),
    ])
    .width(CARD_WIDTH)
    .style(theme::dialog(palette));
    container(card)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(alignment::Horizontal::Right)
        .align_y(alignment::Vertical::Top)
        .padding(Padding {
            top: OFFSET_TOP,
            right: OFFSET_RIGHT,
            ..Padding::ZERO
        })
        .into()
}

impl<M> std::fmt::Debug for MailConfirmRow<'_, M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MailConfirmRow")
            .field("label", &self.label)
            .finish_non_exhaustive()
    }
}

impl<M> std::fmt::Debug for MailConfirm<'_, M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MailConfirm")
            .field("title", &self.title)
            .finish_non_exhaustive()
    }
}

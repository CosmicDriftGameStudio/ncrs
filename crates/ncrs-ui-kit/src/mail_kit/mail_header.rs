//! The head of a mail: subject, the facts about it and its attachments.

use iced::widget::text::Wrapping;
use iced::widget::{column, container, row, text};
use iced::{alignment, Element, Length};

use crate::palette::Palette;
use crate::theme::{font_size, size, spacing};
use crate::APP_FONT_BOLD;

/// One line of the facts: From, To, Date, Account and folder.
#[derive(Debug, Clone, Copy)]
pub struct MailFact<'a> {
    pub label: &'a str,
    pub value: &'a str,
    /// A neutral chip before the value (the account); empty leaves it out.
    pub chip: &'a str,
    /// A word in the alert colour before the value (`Passwort abgelehnt`); empty leaves it out.
    pub alert: &'a str,
}

pub struct MailHeader<'a, M> {
    pub subject: &'a str,
    pub facts: Vec<MailFact<'a>>,
    /// What Hermes did with the mail, between the facts and the attachments.
    pub state: Option<Element<'a, M>>,
    /// The title over the attachments, with their count and size.
    pub attachments_title: &'a str,
    /// The attachments as file rows, built by the caller.
    pub attachments: Vec<Element<'a, M>>,
}

impl<M> std::fmt::Debug for MailHeader<'_, M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MailHeader")
            .field("subject", &self.subject)
            .finish_non_exhaustive()
    }
}

pub fn mail_header<'a, M: Clone + 'a>(
    header: MailHeader<'a, M>,
    palette: &Palette,
) -> Element<'a, M> {
    let subject = text(header.subject.to_owned())
        .size(font_size::TITLE)
        .font(APP_FONT_BOLD)
        .wrapping(Wrapping::Word);
    let facts = column(header.facts.into_iter().map(|fact| {
        let shown_value = if fact.alert.is_empty() {
            fact.value.to_owned()
        } else {
            format!("\u{b7} {}", fact.value)
        };
        let mut cells = row![]
            .spacing(spacing::M)
            .align_y(alignment::Vertical::Center);
        if !fact.chip.is_empty() {
            cells = cells.push(crate::hermes_kit::chip(
                fact.chip,
                crate::hermes_kit::ChipKind::Automatic,
                None::<M>,
                palette,
            ));
        }
        if !fact.alert.is_empty() {
            cells = cells.push(
                text(fact.alert.to_owned())
                    .size(font_size::BODY)
                    .color(palette.error)
                    .wrapping(Wrapping::None),
            );
        }
        let value: Element<'a, M> = cells
            .push(
                text(shown_value)
                    .size(font_size::BODY)
                    .wrapping(Wrapping::Word),
            )
            .into();
        row![
            container(
                text(fact.label.to_owned())
                    .size(font_size::BODY)
                    .color(palette.dim_text)
                    .wrapping(Wrapping::None)
            )
            .width(size::FACT_LABEL),
            value,
        ]
        .align_y(alignment::Vertical::Top)
        .into()
    }))
    .spacing(spacing::XS);
    let mut head = column![column![subject, facts].spacing(spacing::HEAD_GAP)]
        .spacing(spacing::SECTION_GAP)
        .width(Length::Fill);
    if let Some(state) = header.state {
        head = head.push(state);
    }
    if !header.attachments.is_empty() {
        head = head.push(
            column![
                text(header.attachments_title)
                    .size(font_size::SMALL)
                    .color(palette.dim_text)
                    .wrapping(Wrapping::None),
                column(header.attachments),
            ]
            .spacing(spacing::HEAD_GAP),
        );
    }
    container(head)
        .padding(spacing::PANE_INSET)
        .width(Length::Fill)
        .into()
}

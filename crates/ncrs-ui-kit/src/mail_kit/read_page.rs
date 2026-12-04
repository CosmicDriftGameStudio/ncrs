//! The parts of a mail read big (F3): the head with its buttons, the band that says what Hermes
//! did, the section bars, an attachment as one line, the pill for blocked images and the table
//! of the sender's earlier mails.

use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, row, text, Row, Space};
use iced::{alignment, Color, Element, Length};

use super::MailFact;
use crate::file_row::state_glyph;
use crate::hermes_state::HermesFileState;
use crate::palette::Palette;
use crate::theme::{self, font_size, size, spacing};
use crate::APP_FONT_BOLD;

const EARLIER_DATE_WIDTH: f32 = 100.0;
const EARLIER_SUBJECT_WIDTH: f32 = 270.0;
const EARLIER_PLACE_WIDTH: f32 = 170.0;
const FACT_VALUE_WIDTH: f32 = 520.0;

fn plain<'a, M: 'a>(content: String, color: Color, font_size: f32) -> Element<'a, M> {
    text(content)
        .size(font_size)
        .color(color)
        .wrapping(Wrapping::None)
        .into()
}

fn fact_line<'a, M: Clone + 'a>(fact: &MailFact<'_>, palette: &Palette) -> Element<'a, M> {
    let mut value_cells = row![]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center);
    if !fact.chip.is_empty() {
        value_cells = value_cells.push(crate::hermes_kit::chip(
            fact.chip,
            crate::hermes_kit::ChipKind::Automatic,
            None::<M>,
            palette,
        ));
    }
    if !fact.alert.is_empty() {
        value_cells =
            value_cells.push(plain(fact.alert.to_owned(), palette.error, font_size::BODY));
    }
    value_cells = value_cells.push(plain(fact.value.to_owned(), palette.text, font_size::BODY));
    let value: Element<'a, M> = value_cells.into();
    row![
        container(plain(
            fact.label.to_owned(),
            palette.dim_text,
            font_size::BODY
        ))
        .width(size::FACT_LABEL),
        value,
    ]
    .align_y(alignment::Vertical::Center)
    .into()
}

pub struct MailReadHead<'a, 'f, M> {
    pub subject: &'f str,
    /// Von and An, in the left column.
    pub left: Vec<MailFact<'f>>,
    /// Datum and Konto, in the right column.
    pub right: Vec<MailFact<'f>>,
    /// The segment and the buttons at the right end of the title line.
    pub actions: Vec<Element<'a, M>>,
}

impl<M> std::fmt::Debug for MailReadHead<'_, '_, M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MailReadHead")
            .field("subject", &self.subject)
            .finish_non_exhaustive()
    }
}

/// The title with the buttons at its right, below it the facts in two columns.
pub fn mail_read_head<'a, M: Clone + 'a>(
    head: MailReadHead<'a, '_, M>,
    palette: &Palette,
) -> Element<'a, M> {
    let title = row![
        container(
            text(head.subject.to_owned())
                .size(font_size::TITLE)
                .font(APP_FONT_BOLD)
                .wrapping(Wrapping::None)
        )
        .width(Length::Fill),
        Row::with_children(head.actions)
            .spacing(spacing::M)
            .align_y(alignment::Vertical::Center),
    ]
    .align_y(alignment::Vertical::Center);
    let column_of = |facts: &[MailFact<'_>]| {
        column(facts.iter().map(|fact| fact_line(fact, palette))).spacing(spacing::XS)
    };
    let facts = row![
        container(column_of(&head.left)).width(Length::Fixed(FACT_VALUE_WIDTH)),
        column_of(&head.right),
    ]
    .spacing(spacing::L);
    container(column![title, facts].spacing(spacing::M))
        .padding([spacing::L, spacing::XL])
        .width(Length::Fill)
        .into()
}

/// A band the width of the page with a rule below it.
fn band<'a, M: 'a>(content: Element<'a, M>, palette: &Palette) -> Element<'a, M> {
    column![
        container(content)
            .padding([spacing::M, spacing::XL])
            .width(Length::Fill),
        theme::horizontal_rule(palette.border_inactive),
    ]
    .into()
}

pub struct MailStateBand<'a, 'f, M> {
    pub state: HermesFileState,
    /// The state word, in the colour of the state.
    pub word: &'f str,
    /// What follows the word, in the plain ink.
    pub rest: &'f str,
    /// The dim line below, empty for none.
    pub detail: &'f str,
    /// A link at the right end of the first line.
    pub link: Option<Element<'a, M>>,
    /// A button after the first line (the waiting state's "suggest a rule").
    pub action: Option<Element<'a, M>>,
}

/// What Hermes did with the mail: icon, state word, what and where, and what it recognised.
pub fn mail_state_band<'a, M: Clone + 'a>(
    band_of: MailStateBand<'a, '_, M>,
    palette: &Palette,
) -> Element<'a, M> {
    let ink = theme::hermes_state_color(palette, band_of.state);
    let mut first = Row::new()
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center)
        .push(state_glyph(band_of.state, palette, 0.0))
        .push(
            text(band_of.word.to_owned())
                .size(font_size::BODY)
                .font(APP_FONT_BOLD)
                .color(ink)
                .wrapping(Wrapping::None),
        )
        .push(plain(
            band_of.rest.to_owned(),
            palette.text,
            font_size::BODY,
        ));
    if let Some(action) = band_of.action {
        first = first.push(action);
    }
    first = first.push(Space::new().width(Length::Fill));
    if let Some(link) = band_of.link {
        first = first.push(link);
    }
    let mut lines = column![first].spacing(spacing::XS);
    if !band_of.detail.is_empty() {
        lines = lines.push(row![
            Space::new().width(size::ICON + spacing::M),
            plain(
                band_of.detail.to_owned(),
                palette.dim_text,
                font_size::SMALL
            ),
        ]);
    }
    band(lines.into(), palette)
}

/// "ANHÄNGE  1 · 184 KB": a bar the width of the page with rules above and below.
pub fn mail_section_bar<'a, M: Clone + 'a>(
    title: &str,
    detail: &str,
    right: Option<Element<'a, M>>,
    palette: &Palette,
) -> Element<'a, M> {
    let mut line = Row::new()
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center)
        .push(
            text(title.to_uppercase())
                .size(font_size::SMALL)
                .font(APP_FONT_BOLD)
                .wrapping(Wrapping::None),
        )
        .push(plain(detail.to_owned(), palette.dim_text, font_size::SMALL))
        .push(Space::new().width(Length::Fill));
    if let Some(end) = right {
        line = line.push(end);
    }
    column![
        theme::horizontal_rule(palette.border_inactive),
        container(line)
            .padding([0.0, spacing::XL])
            .height(size::SECTION_HEAD)
            .align_y(alignment::Vertical::Center)
            .width(Length::Fill),
        theme::horizontal_rule(palette.border_inactive),
    ]
    .into()
}

pub struct MailAttachmentLine<'a, M> {
    /// The width of the file row with its size.
    pub file_width: f32,
    /// The file row: icon and name.
    pub file: Element<'a, M>,
    /// The size as the boards write it, right-aligned at the end of the file row.
    pub size: String,
    /// The colour of the size and of the dim texts: the cursor text on the row under the cursor.
    pub dim_ink: Color,
    /// What Hermes did with the file, after the row: state word, target, the link.
    pub after: Vec<Element<'a, M>>,
}

/// An attachment as one line: the file row, then what became of it.
pub fn mail_attachment_line<'a, M: Clone + 'a>(line: MailAttachmentLine<'a, M>) -> Element<'a, M> {
    row![
        container(
            row![
                container(line.file).width(Length::Fill),
                plain(line.size, line.dim_ink, font_size::BODY),
            ]
            .spacing(spacing::M)
            .align_y(alignment::Vertical::Center),
        )
        .width(Length::Fixed(line.file_width)),
        Row::with_children(line.after)
            .spacing(spacing::M)
            .align_y(alignment::Vertical::Center),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center)
    .padding([0.0, spacing::M])
    .into()
}

/// The pill above the text: blocked images, "once" and "always" as links.
pub fn mail_images_pill<'a, M: Clone + 'a>(
    blocked: &str,
    once: (&str, M),
    always: (&str, M),
    palette: &Palette,
) -> Element<'a, M> {
    let dot = || plain("\u{b7}".to_owned(), palette.dim_text, font_size::SMALL);
    let link = |label: &str, message: M| -> Element<'a, M> {
        button(
            text(label.to_owned())
                .size(font_size::SMALL)
                .color(palette.accent)
                .wrapping(Wrapping::None),
        )
        .padding(0)
        .on_press(message)
        .style(theme::named_link_button(palette))
        .into()
    };
    container(
        row![
            // The words give way: they wrap, the two links keep their room.
            text(blocked.to_owned())
                .size(font_size::SMALL)
                .color(palette.dim_text)
                .width(Length::Fill),
            dot(),
            link(once.0, once.1),
            dot(),
            link(always.0, always.1),
        ]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center),
    )
    .padding([spacing::XS, spacing::M])
    .style(theme::outlined_in(palette.border_inactive))
    .into()
}

pub struct MailEarlierRow<'a, 'f, M> {
    pub state: Option<HermesFileState>,
    pub date: &'f str,
    pub subject: &'f str,
    /// "Privat › Rechnungen", or "gelöscht 12.03.2026" for a mail gone from the server.
    pub place: &'f str,
    pub place_is_gone: bool,
    /// The file the attachment became, with the link after it for a gone mail.
    pub file: &'f str,
    pub link: Option<Element<'a, M>>,
    pub on_open: M,
}

/// "FRÜHERE MAILS VON …" with a row per mail: state icon, date, subject, place, file.
pub fn mail_earlier_table<'a, M: Clone + 'a>(
    title: &str,
    hint: &str,
    rows: Vec<MailEarlierRow<'a, '_, M>>,
    palette: &Palette,
) -> Element<'a, M> {
    let head = container(
        row![
            text(title.to_uppercase())
                .size(font_size::SMALL)
                .font(APP_FONT_BOLD)
                .wrapping(Wrapping::None),
            plain(hint.to_owned(), palette.dim_text, font_size::SMALL),
        ]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center),
    )
    .padding([0.0, spacing::XL])
    .height(size::SECTION_HEAD)
    .align_y(alignment::Vertical::Center);
    let lines = rows.into_iter().map(|earlier| {
        let icon: Element<'a, M> = earlier.state.map_or_else(
            || Space::new().width(size::ICON).into(),
            |state| state_glyph(state, palette, 0.0),
        );
        let place_ink = if earlier.place_is_gone {
            palette.text
        } else {
            palette.dim_text
        };
        let mut line = Row::new()
            .spacing(spacing::M)
            .align_y(alignment::Vertical::Center)
            .push(icon)
            .push(
                container(plain(
                    earlier.date.to_owned(),
                    palette.dim_text,
                    font_size::SMALL,
                ))
                .width(EARLIER_DATE_WIDTH),
            )
            .push(
                container(plain(
                    earlier.subject.to_owned(),
                    palette.text,
                    font_size::SMALL,
                ))
                .width(EARLIER_SUBJECT_WIDTH),
            )
            .push(
                container(plain(earlier.place.to_owned(), place_ink, font_size::SMALL))
                    .width(EARLIER_PLACE_WIDTH),
            )
            .push(plain(
                earlier.file.to_owned(),
                palette.text,
                font_size::SMALL,
            ));
        if let Some(link) = earlier.link {
            line = line.push(link);
        }
        button(line)
            .padding([0.0, spacing::XL])
            .height(size::ROW_TALL)
            .width(Length::Fill)
            .on_press(earlier.on_open)
            .style(theme::row(palette, false, false, true))
            .into()
    });
    column![
        theme::horizontal_rule(palette.border_inactive),
        head,
        theme::horizontal_rule(palette.border_inactive),
        column(lines),
    ]
    .into()
}

impl<M> std::fmt::Debug for MailStateBand<'_, '_, M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MailStateBand")
            .field("word", &self.word)
            .finish_non_exhaustive()
    }
}

impl<M> std::fmt::Debug for MailAttachmentLine<'_, M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MailAttachmentLine").finish_non_exhaustive()
    }
}

impl<M> std::fmt::Debug for MailEarlierRow<'_, '_, M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MailEarlierRow")
            .field("subject", &self.subject)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::ThemePreset;
    use iced::Size;
    use iced_test::Simulator;

    fn left_edge(simulator: &mut Simulator<'_, ()>, content: &str) -> f32 {
        simulator.find(content).unwrap().bounds().x
    }

    #[test]
    fn a_fact_shows_the_chip_then_the_alert_then_the_value() {
        let palette = ThemePreset::Cosmic.palette();
        let fact = MailFact {
            label: "Konto",
            value: "Stand 13:58",
            chip: "Firma",
            alert: "Passwort abgelehnt",
        };
        let mut simulator = Simulator::with_size(
            iced::Settings::default(),
            Size::new(900.0, 60.0),
            fact_line::<()>(&fact, &palette),
        );
        let chip = left_edge(&mut simulator, "Firma");
        let alert = left_edge(&mut simulator, "Passwort abgelehnt");
        let value = left_edge(&mut simulator, "Stand 13:58");
        assert!(chip < alert, "the alert follows the chip");
        assert!(alert < value, "the value follows the alert");
    }

    #[test]
    fn the_waiting_headline_names_the_state_before_what_is_missing() {
        let palette = ThemePreset::Cosmic.palette();
        let band_of = MailStateBand {
            state: HermesFileState::Inquiry,
            word: "Wartet auf dich:",
            rest: "keine Regel passt",
            detail: "",
            link: None,
            action: None,
        };
        let mut simulator = Simulator::with_size(
            iced::Settings::default(),
            Size::new(900.0, 80.0),
            mail_state_band::<()>(band_of, &palette),
        );
        let word = left_edge(&mut simulator, "Wartet auf dich:");
        let rest = left_edge(&mut simulator, "keine Regel passt");
        assert!(word < rest, "the state word leads the headline");
    }
}

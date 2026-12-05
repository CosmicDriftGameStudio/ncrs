//! The filter row of the search: the filters of the files, then account and mailbox of the mails.

use iced::widget::Row;
use iced::{alignment, Element, Length};
use ncrs_i18n::{Language, Msg};
use ncrs_ui_kit::format;
use ncrs_ui_kit::hermes_kit::{self, MenuItem};
use ncrs_ui_kit::palette::Palette;
use ncrs_ui_kit::theme::font_size;

use super::mail::mail_filter_controls;
use crate::filters::{Facet, FacetValue, MailFilters, SearchFilters};
use crate::message::SearchMessage;

/// A filter of the row: what it is called, what is chosen and what it offers.
pub(in crate::view) struct FilterControl {
    pub label: Msg,
    pub clear: SearchMessage,
    pub chosen: Option<String>,
    pub items: Vec<MenuItem<SearchMessage>>,
}

/// Number of filters of the files that stay in the row: kind, year, sender, tags. The recipient
/// that comes after them is folded away with the rest.
const ROW_FILTERS: usize = 4;

/// The five filters of the files: the four of the row, then the recipient.
fn filter_controls(filters: &SearchFilters, lang: Language) -> Vec<FilterControl> {
    let counts = filters.counts();
    let selection = filters.selection();
    let kinds = filters.kinds();
    let item = |label: String, count: usize, value: FacetValue| {
        let mark = if selection.holds(&value, kinds) {
            "✓ "
        } else {
            ""
        };
        MenuItem::new(
            format!("{mark}{label} ({count})"),
            SearchMessage::ToggleFacet(value),
        )
    };
    let chosen_tags = (!selection.tags.is_empty()).then(|| {
        selection
            .tags
            .iter()
            .map(|tag| lang.tag_label(kinds, tag))
            .collect::<Vec<_>>()
            .join(", ")
    });
    let mut controls = vec![
        FilterControl {
            label: Msg::DocumentSearchFacetTags,
            clear: SearchMessage::ClearFacet(Facet::Tags),
            chosen: chosen_tags,
            items: counts
                .tags
                .iter()
                .map(|(tag, count)| {
                    item(
                        lang.tag_label(kinds, tag),
                        *count,
                        FacetValue::Tag(tag.clone()),
                    )
                })
                .collect(),
        },
        FilterControl {
            label: Msg::DocumentSearchFacetKind,
            clear: SearchMessage::ClearFacet(Facet::Kind),
            chosen: selection
                .kind
                .as_deref()
                .map(|kind| lang.kind_label(kinds, kind).into_owned()),
            items: counts
                .kinds
                .iter()
                .map(|(kind, count)| {
                    item(
                        lang.kind_label(kinds, kind).into_owned(),
                        *count,
                        FacetValue::Kind(kind.clone()),
                    )
                })
                .collect(),
        },
        FilterControl {
            label: Msg::DocumentSearchFacetYear,
            clear: SearchMessage::ClearFacet(Facet::Year),
            chosen: selection.year.map(|year| year.to_string()),
            items: counts
                .years
                .iter()
                .map(|(year, count)| item(year.to_string(), *count, FacetValue::Year(*year)))
                .collect(),
        },
        FilterControl {
            label: Msg::DocumentSearchFacetSender,
            clear: SearchMessage::ClearFacet(Facet::Sender),
            chosen: selection.sender.clone(),
            items: counts
                .senders
                .iter()
                .map(|(name, count)| item(name.clone(), *count, FacetValue::Sender(name.clone())))
                .collect(),
        },
        FilterControl {
            label: Msg::DocumentSearchFacetRecipient,
            clear: SearchMessage::ClearFacet(Facet::Recipient),
            chosen: selection.recipient.clone(),
            items: counts
                .recipients
                .iter()
                .map(|(name, count)| {
                    item(name.clone(), *count, FacetValue::Recipient(name.clone()))
                })
                .collect(),
        },
    ];
    if let Some(row_filters) = controls.get_mut(..ROW_FILTERS) {
        row_filters.rotate_left(1);
    }
    controls
}

/// The filters that are folded away: the recipient, then account and mailbox while mails are
/// listed.
pub(in crate::view) fn more_filter_controls(
    filters: &SearchFilters,
    mail: Option<&MailFilters>,
    lang: Language,
) -> Vec<FilterControl> {
    filter_controls(filters, lang)
        .into_iter()
        .skip(ROW_FILTERS)
        .chain(
            mail.map(|mail_filters| mail_filter_controls(mail_filters, lang))
                .unwrap_or_default(),
        )
        .collect()
}

/// Padding, arrow or cross of a filter beside its text, so each gets a share of the row by what it shows.
const FILTER_CHROME_WIDTH: f32 = 48.0;

/// The four filters of the row, always: one without values is shown dimmed. A folded-away filter
/// with a value shows as a chip behind them.
pub(in crate::view) fn filter_row<'a>(
    filters: &'a SearchFilters,
    mail: Option<&MailFilters>,
    lang: Language,
    palette: &Palette,
) -> Element<'a, SearchMessage> {
    let chips = more_filter_controls(filters, mail, lang)
        .into_iter()
        .filter(|control| control.chosen.is_some());
    let controls = filter_controls(filters, lang)
        .into_iter()
        .take(ROW_FILTERS)
        .chain(chips);
    Row::with_children(controls.map(|control| {
        let caption = match control.chosen.as_deref() {
            Some(value) => format!("{}: {value}", lang.text(control.label)),
            None => lang.text(control.label).to_owned(),
        };
        let wanted = format::estimated_width(&caption, font_size::ROW) + FILTER_CHROME_WIDTH;
        hermes_kit::filter(
            lang.text(control.label),
            control.chosen.as_deref(),
            &control.items,
            Length::FillPortion(wanted as u16),
            control.clear,
            palette,
        )
    }))
    .spacing(hermes_kit::GAP_S)
    .align_y(alignment::Vertical::Center)
    .into()
}

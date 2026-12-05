//! The box that stands in the list when a finished search found nothing: what was asked and
//! searched, what was not, and the buttons that bring hits.

use std::path::Path;

use iced::widget::{column, container, row, text, Column};
use iced::{alignment, Element, Length};

use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::format;
use ncrs_ui_kit::hermes_kit;
use ncrs_ui_kit::info_card::{card_note, card_text, dot_line, info_card, key_row};
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::palette::Palette;
use ncrs_ui_kit::theme::{font_size, spacing};

use crate::ctx::BlockedMailbox;
use crate::filters::Facet;
use crate::message::SearchMessage;
use crate::view_state::{EmptyFix, RegexProblem, SearchView};

/// What was typed into the name and content fields, in one line.
fn asked_text(search: &SearchView) -> String {
    let names = search.names.trim();
    let content = search.content_text();
    match (names.is_empty(), content.is_empty()) {
        (false, false) => format!("{names}, {content}"),
        (false, true) => names.to_owned(),
        _ => content.to_owned(),
    }
}

fn facet_label(facet: Facet) -> Msg {
    match facet {
        Facet::Year => Msg::DocumentSearchFacetYear,
        Facet::Sender => Msg::DocumentSearchFacetSender,
        Facet::Recipient => Msg::DocumentSearchFacetRecipient,
        Facet::Kind => Msg::DocumentSearchFacetKind,
        Facet::Tags => Msg::DocumentSearchFacetTags,
    }
}

/// The chosen filter values with the name of each, in one line.
fn chosen_values(search: &SearchView, lang: Language) -> Option<String> {
    let filters = search.filters.as_ref().filter(|_| search.is_filtered())?;
    let chosen = filters.selection();
    let named = |facet: Facet, value: String| format!("{} {value}", lang.text(facet_label(facet)));
    let values: Vec<String> = chosen
        .kind
        .iter()
        .map(|kind| named(Facet::Kind, kind.clone()))
        .chain(chosen.year.map(|year| named(Facet::Year, year.to_string())))
        .chain(
            chosen
                .sender
                .iter()
                .map(|name| named(Facet::Sender, name.clone())),
        )
        .chain(
            chosen
                .recipient
                .iter()
                .map(|name| named(Facet::Recipient, name.clone())),
        )
        .chain(
            chosen
                .tags
                .iter()
                .map(|tag| named(Facet::Tags, tag.clone())),
        )
        .collect();
    (!values.is_empty()).then(|| values.join(", "))
}

fn title(search: &SearchView, lang: Language) -> String {
    if let Some(problem) = search.invalid_regex() {
        return fill_template(
            lang.text(Msg::SearchErrorRegex),
            &[("{reason}", &RegexProblem::parse(problem).reason)],
        );
    }
    let query = asked_text(search);
    match chosen_values(search, lang) {
        Some(values) => fill_template(
            lang.text(Msg::SearchNoResultsFiltered),
            &[("{query}", &query), ("{values}", &values)],
        ),
        None => fill_template(
            lang.text(Msg::SearchEmptyTitlePlain),
            &[("{query}", &query)],
        ),
    }
}

fn searched_line(search: &SearchView, lang: Language, home: &Path) -> String {
    let path = format::home_relative(&search.root, home);
    let msg = match (
        search.origin.includes_files(),
        search.origin.includes_mails(),
    ) {
        (true, true) => Msg::SearchEmptySearchedBoth,
        (true, false) => Msg::SearchEmptySearchedFiles,
        (false, _) => Msg::SearchEmptySearchedMails,
    };
    fill_template(lang.text(msg), &[("{path}", &path)])
}

fn blocked_text(blocked: &BlockedMailbox, lang: Language) -> String {
    let msg = if blocked.password_rejected {
        Msg::SearchEmptySkipMailboxPassword
    } else {
        Msg::SearchEmptySkipMailboxOther
    };
    fill_template(lang.text(msg), &[("{account}", &blocked.account)])
}

fn not_searched(search: &SearchView, blocked: &[BlockedMailbox], lang: Language) -> Vec<String> {
    let mut items = Vec::new();
    if search.origin.includes_mails() {
        items.extend(blocked.iter().map(|one| blocked_text(one, lang)));
    }
    if search.origin.includes_files() {
        items.push(lang.text(Msg::SearchEmptySkipLinks).to_owned());
    }
    if search.is_filtered() {
        items.push(lang.text(Msg::SearchEmptySkipUnread).to_owned());
    }
    if search.origin.includes_mails() {
        items.push(lang.text(Msg::SearchEmptySkipMailScope).to_owned());
    }
    items
}

fn fix_label(fix: EmptyFix, lang: Language) -> String {
    match fix {
        EmptyFix::SearchLiterally => lang.text(Msg::SearchEmptyRegexOff).to_owned(),
        EmptyFix::DropFacet(facet) => fill_template(
            lang.text(Msg::SearchEmptyWithout),
            &[("{facet}", lang.text(facet_label(facet)))],
        ),
        EmptyFix::DropAllFilters => lang.text(Msg::SearchRemoveFilters).to_owned(),
    }
}

/// The pattern with a caret under the fault, for a pattern that does not compile.
fn pattern_lines<'a>(problem: &RegexProblem, palette: &Palette) -> Vec<Element<'a, SearchMessage>> {
    let Some((pattern, column)) = problem.pattern.as_ref() else {
        return Vec::new();
    };
    let caret = format!("{}^", " ".repeat(*column));
    vec![
        hermes_kit::mono(pattern.clone(), font_size::BODY, palette.text),
        hermes_kit::mono(caret, font_size::BODY, palette.error),
    ]
}

/// Whether the box stands where the hits would: the search is over and listed nothing, or the
/// pattern does not compile.
pub(in crate::view) fn shows_box(search: &SearchView) -> bool {
    search.invalid_regex().is_some() || search.is_empty_result()
}

/// What the box reads from the app besides the search.
pub(in crate::view) struct BoxCtx<'c> {
    pub lang: Language,
    pub palette: &'c Palette,
    pub home: &'c Path,
    pub side_is_remote: bool,
    pub mail_blocked: &'c [BlockedMailbox],
    pub next_field_key: Option<&'c str>,
}

pub(in crate::view) fn empty_box<'a>(
    search: &SearchView,
    ctx: BoxCtx<'_>,
) -> Element<'a, SearchMessage> {
    let BoxCtx {
        lang,
        palette,
        home,
        side_is_remote,
        mail_blocked,
        next_field_key,
    } = ctx;
    let fix = search.empty_fix();
    let mut lines: Vec<Element<'a, SearchMessage>> = Vec::new();
    if let Some(message) = search.invalid_regex() {
        let problem = RegexProblem::parse(message);
        lines.extend(pattern_lines(&problem, palette));
        lines.push(card_note(lang.text(Msg::SearchRegexErrorNote), palette));
    } else {
        lines.push(card_text(searched_line(search, lang, home), palette));
        let skipped = not_searched(search, mail_blocked, lang);
        if !skipped.is_empty() {
            let mut list = Column::new().spacing(spacing::XS).push(
                text(lang.text(Msg::SearchEmptyNotSearched).to_owned())
                    .size(font_size::BODY)
                    .color(palette.text),
            );
            for item in skipped {
                list = list.push(dot_line(card_text(item, palette), palette));
            }
            lines.push(list.into());
        }
    }
    let mut buttons = row![]
        .spacing(hermes_kit::GAP_S)
        .align_y(alignment::Vertical::Center);
    if let Some(chosen) = fix {
        buttons = buttons.push(hermes_kit::primary(
            &fix_label(chosen, lang),
            Some("\u{23ce}"),
            Some(chosen.message()),
            palette,
        ));
    }
    if search.invalid_regex().is_none() {
        if search.origin.includes_files() && !side_is_remote {
            buttons = buttons.push(kit::button(
                lang.text(Msg::SearchEmptyOtherFolder),
                Some(SearchMessage::ChooseFolder),
                Tone::Secondary,
                palette,
            ));
        }
        if search.origin.includes_mails() {
            buttons = buttons.push(kit::button(
                lang.text(Msg::SearchOpenAccounts),
                Some(SearchMessage::OpenAccounts),
                Tone::Secondary,
                palette,
            ));
        }
    }
    lines.push(buttons.into());
    if fix.is_some() {
        lines.push(card_note(lang.text(Msg::SearchEmptyKeys), palette));
        if let Some(key) = next_field_key {
            lines.push(key_row(key, lang.text(Msg::SearchEmptyKeyJump), palette));
        }
        lines.push(key_row(
            "\u{23ce}",
            lang.text(Msg::SearchEmptyKeyPress),
            palette,
        ));
    }
    if matches!(fix, Some(EmptyFix::DropFacet(_) | EmptyFix::DropAllFilters)) {
        lines.push(card_note(lang.text(Msg::SearchEmptyRemoveOne), palette));
    }
    if search.invalid_regex().is_none() {
        lines.push(card_note(lang.text(Msg::SearchEmptyTip), palette));
    }
    container(column![info_card(
        &title(search, lang),
        None,
        lines,
        palette
    )])
    .padding(spacing::CELL_PADDING_X)
    .width(Length::Fill)
    .into()
}

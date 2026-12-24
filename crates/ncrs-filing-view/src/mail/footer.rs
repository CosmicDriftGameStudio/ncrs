//! The bar under both halves for a mailbox.

use std::collections::BTreeSet;

use iced::{Color, Element};
use ncrs_filing::sorting::RowState;
use ncrs_i18n::{Language, Msg};
use ncrs_ui_kit::compare_bar::{mode_tally_bar, Tally};
use ncrs_ui_kit::format::target_number;
use ncrs_ui_kit::kit::{button, key_button, Tone};
use ncrs_ui_kit::palette::Palette;

use super::state::{Kind, MailSession};
use crate::message::Message;
use crate::status::file_all_key;
use crate::texts::{count, open_color, say};
use ncrs_intake::LocationTransfer;

/// `T6 und T7`, `T1, T3 und T6`.
pub(in crate::mail) fn targets_and(lang: Language, names: &[String]) -> String {
    match names.split_last() {
        Some((last, head)) if !head.is_empty() => say(
            lang,
            Msg::FilingViewMailTargetsList,
            &[("head", &head.join(", ")), ("last", last)],
        ),
        Some((last, _)) => last.clone(),
        None => String::new(),
    }
}

/// The targets the mails that fit several have in common, in the order of the targets.
pub(in crate::mail) fn several_targets(session: &MailSession, lang: Language) -> Vec<String> {
    let mut found: BTreeSet<usize> = BTreeSet::new();
    for row in session.listed_rows() {
        if super::state::kind_of(row) != Kind::Several {
            continue;
        }
        for attachment in &row.attachments {
            if let RowState::Several(places) = &attachment.state {
                found.extend(
                    places.iter().filter_map(|place| {
                        session.targets.iter().position(|t| t.id == place.target)
                    }),
                );
            }
        }
    }
    found
        .into_iter()
        .map(|index| target_number(index, lang))
        .collect()
}

/// The figures of the bar, in the order shown.
pub fn figures(session: &MailSession, lang: Language, palette: &Palette) -> Vec<(String, Color)> {
    if let Some(running) = &session.running {
        return vec![(
            say(
                lang,
                Msg::FilingViewMailRunning,
                &[
                    ("done", &running.done().to_string()),
                    ("total", &running.total().to_string()),
                ],
            ),
            palette.text,
        )];
    }
    if let Some(outcome) = &session.outcome {
        let mut shown = vec![(
            count(lang, Msg::FilingViewMailFiled, outcome.filed),
            palette.success,
        )];
        for (number, msg) in [
            (outcome.changed, Msg::FilingViewMailChanged),
            (outcome.server_failed, Msg::FilingViewMailServerFailed),
            (outcome.move_failed, Msg::FilingViewMailMoveFailed),
        ] {
            if number > 0 {
                shown.push((count(lang, msg, number), palette.error));
            }
        }
        let waiting = session.listed().1.len();
        if waiting > 0 {
            shown.push((
                count(lang, Msg::FilingViewMailFigureWaiting, waiting),
                open_color(palette),
            ));
        }
        return shown;
    }
    let mut by_rule = 0;
    let mut present = 0;
    let mut waiting = 0;
    for row in session.listed_rows() {
        match (session.effective(row), super::state::kind_of(row)) {
            (None, _) if session.asks(row) && session.blocked_since(row).is_some() => waiting += 1,
            (None, _) => {}
            (Some(Kind::Ready), _) => by_rule += 1,
            (Some(_), Kind::Present) => present += 1,
            (Some(_), Kind::Several | Kind::Open | Kind::Taken) => waiting += 1,
            (Some(_), Kind::Ready) => {}
        }
    }
    let mut shown = vec![(
        count(lang, Msg::SortingFigureRead, session.listed_rows().len()),
        palette.text,
    )];
    for (number, msg, color) in [
        (by_rule, Msg::SortingFigureByRule, palette.success),
        (present, Msg::SortingFigurePresent, palette.dim_text),
        (
            waiting,
            Msg::FilingViewMailFigureWaiting,
            open_color(palette),
        ),
    ] {
        if number > 0 {
            shown.push((count(lang, msg, number), color));
        }
    }
    let marked = session.marked().len();
    if marked > 0 {
        shown.push((
            count(lang, Msg::FilingViewMailFigureTagged, marked),
            palette.dim_text,
        ));
    }
    if waiting > 0 {
        shown.push((
            lang.text(Msg::FilingViewMailLeftComeBack).to_owned(),
            palette.dim_text,
        ));
    }
    shown
}

pub fn footer<'a>(
    session: &MailSession,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let tallies = figures(session, lang, palette)
        .into_iter()
        .map(|(text, color)| Tally { text, color })
        .collect();
    let mails = session.entries().len();
    let mut controls: Vec<Element<'a, Message>> = Vec::new();
    controls.push(button(
        lang.text(Msg::FilingViewRecheck),
        (!session.planning && !session.is_busy()).then_some(Message::Recheck),
        Tone::Secondary,
        palette,
    ));
    controls.push(button(
        lang.text(if session.outcome.is_some() {
            Msg::DialogClose
        } else {
            Msg::FilingViewMailLeaveAll
        }),
        Some(Message::Cancel),
        Tone::Secondary,
        palette,
    ));
    if session.outcome.is_none() {
        controls.push(key_button(
            &count(lang, Msg::FilingViewMailButtonMove, mails),
            &file_all_key(),
            session
                .can_file()
                .then_some(Message::File(LocationTransfer::Move)),
            Tone::Primary,
            palette,
        ));
    }
    mode_tally_bar(lang.text(Msg::FilingViewMode), tallies, controls, palette)
}

//! The bar under both halves for a mailbox.

use std::collections::BTreeSet;

use iced::{Color, Element};
use ncrs_i18n::{Language, Msg};
use ncrs_ui_kit::format::target_number;
use ncrs_ui_kit::kit::{button, key_button, Tone};
use ncrs_ui_kit::palette::Palette;

use super::state::{candidates, kind_of, Kind, MailSession};
use crate::footer::{figure_bar, progress, recheck_button};
use crate::message::Message;
use crate::status::file_all_key;
use crate::texts::{count, list_of, open_color};
use ncrs_intake::LocationTransfer;

/// The targets the mails that fit several could go to, in the order of the targets.
pub(in crate::mail) fn several_targets(session: &MailSession, lang: Language) -> String {
    let rows = session.listed_rows().into_iter();
    let found: BTreeSet<usize> = rows
        .filter(|row| kind_of(row) == Kind::Several)
        .flat_map(candidates)
        .flatten()
        .filter_map(|place| session.targets.iter().position(|t| t.id == place.target))
        .collect();
    let numbers: Vec<String> = found
        .into_iter()
        .map(|at| target_number(at, lang))
        .collect();
    list_of(lang, &numbers)
}

/// The figures of the bar, in the order shown.
pub fn figures(session: &MailSession, lang: Language, palette: &Palette) -> Vec<(String, Color)> {
    if let Some(running) = &session.running {
        return vec![(
            progress(
                lang,
                Msg::FilingViewMailRunning,
                running.done(),
                running.total(),
            ),
            palette.text,
        )];
    }
    if let Some(outcome) = &session.outcome {
        let mut shown = vec![(
            count(lang, Msg::FilingViewMailFiled, outcome.filed),
            palette.success,
        )];
        let waiting = session.listed().1.len();
        let failed = palette.error;
        let further = [
            (outcome.changed, Msg::FilingViewMailChanged, failed),
            (
                outcome.server_failed,
                Msg::FilingViewMailServerFailed,
                failed,
            ),
            (outcome.move_failed, Msg::FilingViewMailMoveFailed, failed),
            (
                waiting,
                Msg::FilingViewMailFigureWaiting,
                open_color(palette),
            ),
        ];
        shown.extend(those_counted(further, lang));
        return shown;
    }
    let mut by_rule = 0;
    let mut present = 0;
    let mut waiting = 0;
    let rows = session.listed_rows();
    for row in &rows {
        match session.effective(row) {
            Some(Kind::Ready) => by_rule += 1,
            Some(Kind::Present) => present += 1,
            Some(Kind::Several | Kind::Open | Kind::Taken) => waiting += 1,
            None if session.asks(row) && session.blocked_since(row).is_some() => waiting += 1,
            None => {}
        }
    }
    let mut shown = vec![(
        count(lang, Msg::SortingFigureRead, rows.len()),
        palette.text,
    )];
    let further = [
        (by_rule, Msg::SortingFigureByRule, palette.success),
        (present, Msg::SortingFigurePresent, palette.dim_text),
        (
            waiting,
            Msg::FilingViewMailFigureWaiting,
            open_color(palette),
        ),
        (
            session.marked().len(),
            Msg::FilingViewMailFigureTagged,
            palette.dim_text,
        ),
    ];
    shown.extend(those_counted(further, lang));
    if waiting > 0 {
        shown.push((
            lang.text(Msg::FilingViewMailLeftComeBack).to_owned(),
            palette.dim_text,
        ));
    }
    shown
}

/// The figures that are not nought.
fn those_counted<const N: usize>(
    figures: [(usize, Msg, Color); N],
    lang: Language,
) -> impl Iterator<Item = (String, Color)> {
    let counted = figures.into_iter().filter(|(number, ..)| *number > 0);
    counted.map(move |(number, msg, color)| (count(lang, msg, number), color))
}

pub fn footer<'a>(
    session: &MailSession,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let close = if session.outcome.is_some() {
        Msg::DialogClose
    } else {
        Msg::FilingViewMailLeaveAll
    };
    let mut controls = vec![
        recheck_button(!session.planning && !session.is_busy(), lang, palette),
        button(
            lang.text(close),
            Some(Message::Cancel),
            Tone::Secondary,
            palette,
        ),
    ];
    if session.outcome.is_none() || session.can_file() {
        let mails = session.entries().len();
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
    figure_bar(figures(session, lang, palette), controls, lang, palette)
}

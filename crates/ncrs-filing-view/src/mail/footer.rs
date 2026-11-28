//! The bar under both halves for a mailbox.

use iced::{Color, Element};
use ncrs_i18n::{Language, Msg};
use ncrs_ui_kit::compare_bar::{mode_tally_bar, Tally};
use ncrs_ui_kit::kit::{button, key_button, Tone, ENTER_KEY};
use ncrs_ui_kit::palette::Palette;

use super::state::{Kind, MailSession};
use crate::message::Message;
use crate::texts::{count, open_color, say};
use ncrs_intake::LocationTransfer;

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
        return shown;
    }
    let mut by_rule = 0;
    let mut present = 0;
    let mut open = 0;
    let mut several = 0;
    for row in session.listed_rows() {
        match (session.effective(row), super::state::kind_of(row)) {
            (None, _) => {}
            (Some(Kind::Ready), _) => by_rule += 1,
            (Some(_), Kind::Present) => present += 1,
            (Some(_), Kind::Several) => several += 1,
            (Some(_), Kind::Open) => open += 1,
            (Some(_), Kind::Taken | Kind::Ready) => {}
        }
    }
    let mut shown = vec![(
        count(lang, Msg::SortingFigureRead, session.rows.len()),
        palette.text,
    )];
    for (number, msg, color) in [
        (by_rule, Msg::SortingFigureByRule, palette.success),
        (present, Msg::SortingFigurePresent, palette.dim_text),
        (open, Msg::SortingFigureNoRule, open_color(palette)),
        (
            several,
            Msg::FilingViewMailFigureSeveral,
            open_color(palette),
        ),
    ] {
        if number > 0 {
            shown.push((count(lang, msg, number), color));
        }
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
    if !session.waiting.is_empty() || session.error.is_some() || session.outcome.is_some() {
        controls.push(button(
            lang.text(Msg::FilingViewRecheck),
            (!session.planning && !session.is_busy()).then_some(Message::Recheck),
            Tone::Secondary,
            palette,
        ));
    }
    controls.push(key_button(
        lang.text(if session.outcome.is_some() {
            Msg::DialogClose
        } else {
            Msg::FilingViewMailLeaveAll
        }),
        "Esc",
        Some(Message::Cancel),
        Tone::Secondary,
        palette,
    ));
    if session.outcome.is_none() {
        controls.push(key_button(
            &count(lang, Msg::FilingViewMailButtonMove, mails),
            ENTER_KEY,
            session
                .can_file()
                .then_some(Message::File(LocationTransfer::Move)),
            Tone::Primary,
            palette,
        ));
    }
    mode_tally_bar(lang.text(Msg::FilingViewMode), tallies, controls, palette)
}

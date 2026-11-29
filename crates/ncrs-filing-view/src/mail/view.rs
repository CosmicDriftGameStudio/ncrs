//! The filing tab for a mailbox: the same two halves and bar as for a folder.

use iced::widget::{column, container, row, text};
use iced::{Element, Length};
use ncrs_i18n::{fill_template, Msg};
use ncrs_ui_kit::activity_rows::{inline_question, InlineQuestion, QuestionTone};
use ncrs_ui_kit::kit::{dim_line, enter_button, error_line, key_button, Tone};
use ncrs_ui_kit::plan_rows::plan_side_line;
use ncrs_ui_kit::theme;

use super::footer::footer;
use super::left::left;
use super::message::MailMessage;
use super::right::right;
use super::state::AutomaticQuestion;
use crate::ctx::ViewCtx;
use crate::message::Message;
use crate::state::State;

/// What is wrong, one line each.
pub fn trouble(state: &State, ctx: ViewCtx<'_>) -> Vec<String> {
    let Some(session) = state.mail.as_ref() else {
        return Vec::new();
    };
    let mut lines: Vec<String> = session
        .waiting
        .iter()
        .map(|(id, reason)| crate::run::waiting_line(ctx.lang, &session.target_number(id), *reason))
        .collect();
    for blocked in &session.blocked {
        let others: Vec<&str> = session
            .accounts
            .iter()
            .filter(|(id, _)| session.blocked.iter().all(|other| other.account != *id))
            .map(|(_, name)| name.as_str())
            .collect();
        lines.push(crate::texts::say(
            ctx.lang,
            Msg::FilingViewMailAccountBlocked,
            &[
                ("account", session.account_label(&blocked.account)),
                (
                    "time",
                    &ncrs_ui_kit::format::clock_minutes(Some(blocked.since)),
                ),
                ("others", &others.join(" \u{b7} ")),
                ("count", &session.entries().len().to_string()),
            ],
        ));
    }
    lines.extend(session.error.clone());
    if let Some(outcome) = &session.outcome {
        lines.extend(outcome.problems.iter().take(5).cloned());
    }
    lines
}

pub fn view<'a>(state: &'a State, ctx: ViewCtx<'_>) -> Element<'a, Message> {
    let Some(session) = state.mail.as_ref() else {
        return text("").into();
    };
    let halves = row![
        container(left(state, ctx)).width(Length::FillPortion(1)),
        theme::vertical_rule(ctx.palette.border),
        container(right(state, ctx)).width(Length::FillPortion(1)),
    ]
    .height(Length::Fill);
    let mut page = column![halves];
    for line in trouble(state, ctx) {
        page = page.push(plan_side_line(error_line(line, ctx.palette)));
    }
    if let Some(note) = &session.notice {
        page = page.push(plan_side_line(dim_line(note.clone(), ctx.palette)));
    }
    if let Some(asked) = session.questions.first() {
        page = page.push(automatic_ask(asked, session.questions.len() > 1, ctx));
    }
    page.push(footer(session, ctx.lang, ctx.palette)).into()
}

/// The question under the halves whether a rule that was confirmed often enough may run by itself.
fn automatic_ask<'a>(
    asked: &AutomaticQuestion,
    more: bool,
    ctx: ViewCtx<'_>,
) -> Element<'a, Message> {
    let lang = ctx.lang;
    let times = if asked.oks == 3 {
        lang.text(Msg::RulesTimesThree).to_owned()
    } else {
        fill_template(
            lang.text(Msg::RulesTimesN),
            &[("{count}", &asked.oks.to_string())],
        )
    };
    let title = fill_template(
        lang.text(Msg::ActivityAskTitleConfirmed),
        &[("{rule}", &asked.name), ("{times}", &times)],
    );
    let mut fine_print = vec![asked.detail.clone()];
    if more {
        fine_print.push(lang.text(Msg::FilingViewMailAskNext).to_owned());
    }
    plan_side_line(inline_question(
        InlineQuestion {
            tone: QuestionTone::Warning,
            title,
            detail: None,
            lines: Vec::new(),
            fine_print,
            note: Some(lang.text(Msg::ActivityAskNoteConfirmed).to_owned()),
            buttons: vec![
                key_button(
                    lang.text(Msg::FilingViewMailAskNotNow),
                    "Esc",
                    Some(Message::Mail(MailMessage::Automatic(false))),
                    Tone::Secondary,
                    ctx.palette,
                ),
                enter_button(
                    lang.text(Msg::ActivityAskYes),
                    Some(Message::Mail(MailMessage::Automatic(true))),
                    Tone::Primary,
                    ctx.palette,
                ),
            ],
        },
        ctx.palette,
    ))
}

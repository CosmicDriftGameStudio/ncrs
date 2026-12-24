//! The filing tab for a mailbox: the same two halves and bar as for a folder.

use iced::widget::{column, container, text};
use iced::{Element, Length};
use ncrs_i18n::{fill_template, Msg};
use ncrs_ui_kit::activity_rows::{inline_question, InlineQuestion, QuestionTone};
use ncrs_ui_kit::confirm::{focus_ring, ConfirmFocus};
use ncrs_ui_kit::kit::{button, dim_line, enter_button, error_line, key_button, Tone};
use ncrs_ui_kit::page::view::with_row_menu;
use ncrs_ui_kit::plan_rows::plan_side_line;
use ncrs_ui_kit::theme::spacing;

use super::footer::footer;
use super::left::left;
use super::message::MailMessage;
use super::right::right;
use super::state::{AutomaticQuestion, MailSession};
use crate::ctx::ViewCtx;
use crate::message::Message;
use crate::panes::STOPS;
use crate::state::State;
use crate::status::{key_bar, AUTOMATIC_KEY};
use crate::texts::say;

/// The line for the accounts that cannot be reached, for the red bar over the list: one bar that
/// names all of them, or none.
pub(in crate::mail) fn blocked_lines(session: &MailSession, ctx: ViewCtx<'_>) -> Vec<String> {
    let Some(since) = session.blocked.iter().map(|blocked| blocked.since).min() else {
        return Vec::new();
    };
    let filed_accounts: Vec<&str> = session
        .entries()
        .iter()
        .filter_map(|entry| session.rows.iter().find(|row| row.mail == entry.mail))
        .map(|row| row.facts.account.as_str())
        .collect();
    let blocked_names: Vec<String> = session
        .blocked
        .iter()
        .map(|blocked| session.account_label(&blocked.account).to_owned())
        .collect();
    let others: Vec<String> = session
        .accounts
        .iter()
        .filter(|(id, _)| session.blocked.iter().all(|other| other.account != *id))
        .filter(|(id, _)| filed_accounts.contains(&id.as_str()))
        .map(|(_, name)| name.clone())
        .collect();
    let count = filed_accounts
        .iter()
        .filter(|account| {
            session
                .blocked
                .iter()
                .all(|other| other.account != **account)
        })
        .count();
    let message = if count == 0 {
        Msg::FilingViewMailAccountBlockedAlone
    } else {
        Msg::FilingViewMailAccountBlocked
    };
    vec![crate::texts::say(
        ctx.lang,
        message,
        &[
            (
                "account",
                &super::footer::targets_and(ctx.lang, &blocked_names),
            ),
            ("time", &ncrs_ui_kit::format::clock_minutes(Some(since))),
            ("others", &super::footer::targets_and(ctx.lang, &others)),
            ("count", &count.to_string()),
        ],
    )]
}

/// What else is wrong, one line each.
pub fn trouble(state: &State, ctx: ViewCtx<'_>) -> Vec<String> {
    let Some(session) = state.mail.as_ref() else {
        return Vec::new();
    };
    let mut lines: Vec<String> = session
        .waiting
        .iter()
        .map(|(id, reason)| {
            crate::run::waiting_line(ctx.lang, &session.target_number(id, ctx.lang), *reason)
        })
        .collect();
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
    let left_width = crate::panes::left_width(&state.split, ctx.window.width, ctx.saved_left);
    // The question sits fixed at the foot of the left half, so the tree on the right stays whole.
    let mut left_half = column![container(left(state, ctx, left_width)).height(Length::Fill)];
    if let Some(asked) = session.questions.first() {
        left_half = left_half.push(
            container(automatic_ask(
                asked,
                session.questions.get(1).map(|next| next.name.as_str()),
                session.questions.len(),
                session.ask.focus(),
                ctx,
            ))
            .padding(spacing::M),
        );
    }
    let halves = crate::view::halves_with_bar(
        &state.split,
        state.focus.bar(&STOPS).is_some(),
        container(left_half).width(left_width),
        container(right(state, ctx)).width(Length::Fill),
        ctx,
    );
    let mut page = column![halves];
    for line in trouble(state, ctx) {
        page = page.push(plan_side_line(error_line(line, ctx.palette)));
    }
    if let Some(note) = &session.notice {
        page = page.push(plan_side_line(dim_line(note.clone(), ctx.palette)));
    }
    let whole = page
        .push(key_bar(state, ctx))
        .push(footer(session, ctx.lang, ctx.palette));
    with_row_menu(
        whole.into(),
        &session.page,
        Message::Page,
        ctx.window,
        ctx.lang,
        ctx.palette,
    )
    .into()
}

/// The box over the right half asking whether a rule that was confirmed often enough may run by
/// itself; `next` is the rule that is asked after it, `total` how many questions wait.
fn automatic_ask<'a>(
    asked: &AutomaticQuestion,
    next: Option<&str>,
    total: usize,
    focus: ConfirmFocus,
    ctx: ViewCtx<'_>,
) -> Element<'a, Message> {
    let lang = ctx.lang;
    let times = fill_template(
        lang.text(Msg::RulesTimesN),
        &[("{count}", &asked.oks.to_string())],
    );
    let question = say(
        lang,
        Msg::FilingViewMailAskBody,
        &[("rule", &asked.name), ("times", &times)],
    );
    let progress = next.map(|name| {
        fill_template(
            lang.text(Msg::FilingViewMailAskNext),
            &[("{rule}", name), ("{total}", &total.to_string())],
        )
    });
    let palette = ctx.palette;
    let not_now = lang.text(Msg::FilingViewMailAskNotNow);
    let yes = lang.text(Msg::ActivityAskYes);
    let says_no = Some(Message::Mail(MailMessage::Automatic(false)));
    let says_yes = Some(Message::Mail(MailMessage::Automatic(true)));
    let on_yes = focus == ConfirmFocus::Confirm;
    // The cap of Enter is on the button it presses.
    let (not_now, yes) = if on_yes {
        (
            button(not_now, says_no, Tone::Primary, palette),
            enter_button(yes, says_yes, Tone::Secondary, palette),
        )
    } else {
        (
            enter_button(not_now, says_no, Tone::Primary, palette),
            key_button(yes, AUTOMATIC_KEY, says_yes, Tone::Secondary, palette),
        )
    };
    let ground = palette.background;
    container(inline_question(
        InlineQuestion {
            tone: QuestionTone::Accent,
            title: lang.text(Msg::FilingViewMailAskTitle).to_owned(),
            detail: progress,
            lines: vec![question],
            fine_print: vec![asked.example.clone()],
            head_link: Some((
                fill_template(
                    lang.text(Msg::FilingViewMailAskHead),
                    &[("{rule}", &asked.name)],
                ),
                Message::Mail(MailMessage::EditRule(asked.rule)),
            )),
            note: None,
            buttons: vec![
                focus_ring(not_now, !on_yes, palette),
                focus_ring(yes, on_yes, palette),
            ],
        },
        ctx.palette,
    ))
    .width(Length::Fill)
    .style(move |_| container::background(ground))
    .into()
}

//! The filing tab for a mailbox: the same two halves and bar as for a folder.

use iced::widget::{column, container, text};
use iced::{Element, Length};
use ncrs_i18n::{fill_template, Msg};
use ncrs_ui_kit::activity_rows::{inline_question, InlineQuestion, QuestionTone};
use ncrs_ui_kit::fkeys_hinted::{view_hinted, SideHint};
use ncrs_ui_kit::kit::{dim_line, enter_button, error_line, key_button, Tone, ENTER_KEY};
use ncrs_ui_kit::layout::FUNCTION_KEY_COUNT;
use ncrs_ui_kit::plan_rows::plan_side_line;
use ncrs_ui_kit::theme::spacing;

use super::footer::footer;
use super::left::left;
use super::message::MailMessage;
use super::right::right;
use super::state::{AutomaticQuestion, MailSession};
use crate::ctx::ViewCtx;
use crate::message::Message;
use crate::state::State;
use crate::texts::{count, say};

const AUTOMATIC_KEY: &str = "A";
const ENTER_ESC_KEYS: &str = "\u{21b5} Esc";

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
                ctx,
            ))
            .padding(spacing::M),
        );
    }
    let halves = crate::view::halves_with_bar(
        &state.split,
        state.bar_has_focus,
        container(left_half).width(left_width),
        container(right(state, ctx)).width(Length::Fill),
        ctx,
    );
    let mut page = column![halves];
    for line in trouble(state, ctx) {
        page = page.push(plan_side_line(error_line(line, ctx.palette)));
    }
    if state.bar_has_focus {
        page = page.push(crate::view::bar_status(ctx));
    }
    if let Some(note) = &session.notice {
        page = page.push(plan_side_line(dim_line(note.clone(), ctx.palette)));
    }
    page.push(function_keys(session, ctx))
        .push(footer(session, ctx.lang, ctx.palette))
        .into()
}

/// The line of function keys above the bar: what the numbered keys do here, and at the right end
/// the other keys of the tab.
fn function_keys<'a>(session: &MailSession, ctx: ViewCtx<'_>) -> Element<'a, Message> {
    let lang = ctx.lang;
    let mut labels: [Option<&'static str>; FUNCTION_KEY_COUNT] = [None; FUNCTION_KEY_COUNT];
    labels[2] = Some(lang.text(Msg::ShortcutView));
    labels[5] = Some(lang.text(Msg::FilingViewMailPickTargetShort));
    labels[9] = Some(lang.text(Msg::ShortcutQuit));
    let digits = format!(
        "1\u{2013}{}",
        session
            .selected_row()
            .map_or(0, |row| session.links(row).len())
    );
    let mut hints = Vec::new();
    if !session.questions.is_empty() {
        hints.push((
            ENTER_ESC_KEYS,
            lang.text(Msg::FilingViewMailAskNotNow).to_owned(),
        ));
        hints.push((
            AUTOMATIC_KEY,
            lang.text(Msg::FilingViewMailHintAutomatic).to_owned(),
        ));
        let side: Vec<SideHint<'_>> = hints
            .iter()
            .map(|(key, label)| SideHint { key, label })
            .collect();
        return view_hinted(&labels, &[false; FUNCTION_KEY_COUNT], &side, ctx.palette);
    }
    if session.selected_asks_taken() {
        hints.push((
            digits.as_str(),
            lang.text(Msg::FilingViewMailHintAnswer).to_owned(),
        ));
        hints.push((
            "\u{2191}\u{2193}",
            lang.text(Msg::FilingViewMailHintNextMail).to_owned(),
        ));
    }
    if session.outcome.is_some() {
        hints.push(("Esc", lang.text(Msg::DialogClose).to_owned()));
    } else {
        let move_label = count(lang, Msg::FilingViewMailButtonMove, session.entries().len());
        hints.push((ENTER_KEY, move_label));
        hints.push(("Esc", lang.text(Msg::FilingViewMailLeaveAll).to_owned()));
    }
    hints.push((
        lang.text(Msg::MailViewHintSpaceKey),
        lang.text(Msg::MailViewHintMark).to_owned(),
    ));
    hints.push(("Tab", lang.text(Msg::FilingViewMailHintSides).to_owned()));
    if session.last_run.is_some() {
        hints.push((
            "\u{2318}Z",
            lang.text(Msg::FilingViewMailHintUndo).to_owned(),
        ));
    }
    let side: Vec<SideHint<'_>> = hints
        .iter()
        .map(|(key, label)| SideHint { key, label })
        .collect();
    view_hinted(&labels, &[false; FUNCTION_KEY_COUNT], &side, ctx.palette)
}

/// The box over the right half asking whether a rule that was confirmed often enough may run by
/// itself; `next` is the rule that is asked after it, `total` how many questions wait.
fn automatic_ask<'a>(
    asked: &AutomaticQuestion,
    next: Option<&str>,
    total: usize,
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
    let ground = ctx.palette.background;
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
                enter_button(
                    lang.text(Msg::FilingViewMailAskNotNow),
                    Some(Message::Mail(MailMessage::Automatic(false))),
                    Tone::Primary,
                    ctx.palette,
                ),
                key_button(
                    lang.text(Msg::ActivityAskYes),
                    AUTOMATIC_KEY,
                    Some(Message::Mail(MailMessage::Automatic(true))),
                    Tone::Secondary,
                    ctx.palette,
                ),
            ],
        },
        ctx.palette,
    ))
    .width(Length::Fill)
    .style(move |_| container::background(ground))
    .into()
}

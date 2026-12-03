//! The filing tab for a mailbox: the same two halves and bar as for a folder.

use iced::widget::{column, container, row, stack, text};
use iced::{alignment, Element, Length};
use ncrs_i18n::{fill_template, Msg};
use ncrs_ui_kit::activity_rows::{inline_question, InlineQuestion, QuestionTone};
use ncrs_ui_kit::fkeys_hinted::{view_hinted, SideHint};
use ncrs_ui_kit::kit::{dim_line, enter_button, error_line, key_button, Tone, ENTER_KEY};
use ncrs_ui_kit::layout::FUNCTION_KEY_COUNT;
use ncrs_ui_kit::plan_rows::plan_side_line;
use ncrs_ui_kit::theme::{self, spacing};

use super::footer::footer;
use super::left::left;
use super::message::MailMessage;
use super::right::right;
use super::state::{AutomaticQuestion, MailSession};
use crate::ctx::ViewCtx;
use crate::message::Message;
use crate::state::State;
use crate::texts::{count, say};

/// What is wrong, one line each.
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
    let filed_accounts: Vec<&str> = session
        .entries()
        .iter()
        .filter_map(|entry| session.rows.iter().find(|row| row.mail == entry.mail))
        .map(|row| row.facts.account.as_str())
        .collect();
    for blocked in &session.blocked {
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
        lines.push(crate::texts::say(
            ctx.lang,
            message,
            &[
                ("account", session.account_label(&blocked.account)),
                (
                    "time",
                    &ncrs_ui_kit::format::clock_minutes(Some(blocked.since)),
                ),
                ("others", &super::footer::targets_and(ctx.lang, &others)),
                ("count", &count.to_string()),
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
    let panes: Element<'a, Message> = row![
        container(left(state, ctx)).width(Length::FillPortion(1)),
        theme::vertical_rule(ctx.palette.border),
        container(right(state, ctx)).width(Length::FillPortion(1)),
    ]
    .height(Length::Fill)
    .into();
    let halves = match session.questions.first() {
        Some(asked) => stack![
            panes,
            container(automatic_ask(
                asked,
                session.questions.get(1).map(|next| next.name.as_str()),
                ctx
            ))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(alignment::Horizontal::Right)
            .align_y(alignment::Vertical::Bottom)
            .padding(spacing::L)
        ]
        .into(),
        None => panes,
    };
    let mut page = column![halves];
    for line in trouble(state, ctx) {
        page = page.push(plan_side_line(error_line(line, ctx.palette)));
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
    let mut hints = Vec::new();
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

/// How much of the right half the box that asks about a rule takes.
const ASK_SHARE_OF_PANE: f32 = 0.82;

/// The box over the right half asking whether a rule that was confirmed often enough may run by
/// itself; `next` is the rule that is asked after it.
fn automatic_ask<'a>(
    asked: &AutomaticQuestion,
    next: Option<&str>,
    ctx: ViewCtx<'_>,
) -> Element<'a, Message> {
    let lang = ctx.lang;
    let times = fill_template(
        lang.text(Msg::RulesTimesN),
        &[("{count}", &asked.oks.to_string())],
    );
    let question = fill_template(
        lang.text(Msg::ActivityAskTitleConfirmed),
        &[("{rule}", &asked.name), ("{times}", &times)],
    );
    let mut fine_print = vec![
        asked.detail.clone(),
        lang.text(Msg::FilingViewMailAskConsequence).to_owned(),
    ];
    if let Some(name) = next {
        fine_print.push(fill_template(
            lang.text(Msg::FilingViewMailAskNext),
            &[("{rule}", name)],
        ));
    }
    let ground = ctx.palette.background;
    container(inline_question(
        InlineQuestion {
            tone: QuestionTone::Accent,
            title: fill_template(
                lang.text(Msg::FilingViewMailAskHead),
                &[("{rule}", &asked.name)],
            ),
            detail: Some(say(
                lang,
                Msg::FilingViewMailStageOk,
                &[("done", &asked.oks.min(3).to_string())],
            )),
            lines: vec![question],
            fine_print,
            note: None,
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
    .width(ctx.window.width / 2.0 * ASK_SHARE_OF_PANE)
    .style(move |_| container::background(ground))
    .into()
}

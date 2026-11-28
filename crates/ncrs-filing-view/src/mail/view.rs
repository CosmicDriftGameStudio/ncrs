//! The filing tab for a mailbox: the same two halves and bar as for a folder.

use iced::widget::{column, container, row, text};
use iced::{Element, Length};
use ncrs_ui_kit::kit::{dim_line, error_line};
use ncrs_ui_kit::plan_rows::plan_side_line;
use ncrs_ui_kit::theme;

use super::footer::footer;
use super::left::left;
use super::right::right;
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
    page.push(footer(session, ctx.lang, ctx.palette)).into()
}

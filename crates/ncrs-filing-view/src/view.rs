//! The filing tab: two halves side by side, the bar below, and a question over
//! them.

use iced::widget::{column, container, row, text, Stack};
use iced::{Element, Length};
use ncrs_i18n::Msg;
use ncrs_ui_kit::kit::error_line;
use ncrs_ui_kit::page::view::with_row_menu;
use ncrs_ui_kit::plan_rows::plan_side_line;
use ncrs_ui_kit::splitter::{handle, with_split_layer, Axis};

use crate::ctx::ViewCtx;
use crate::footer::footer;
use crate::left::left;
use crate::list::PlanPage;
use crate::message::Message;
use crate::panes::{self, Bar, STOPS};
use crate::question::question_dialog;
use crate::right::right;
use crate::run::waiting_line;
use crate::state::{Session, State};
use crate::status::key_bar;
use crate::texts::count;

/// How many files that were not filed are named; the rest is a figure.
const PROBLEMS_SHOWN: usize = 5;

/// What is wrong, one line each.
pub fn trouble(session: &Session, ctx: ViewCtx<'_>) -> Vec<String> {
    let mut lines: Vec<String> = session
        .waiting
        .iter()
        .map(|(id, reason)| waiting_line(ctx.lang, &session.target_number(id, ctx.lang), *reason))
        .collect();
    lines.extend(session.error.clone());
    let problems = session
        .outcome
        .as_ref()
        .map_or(&[][..], |outcome| outcome.problems.as_slice());
    lines.extend(problems.iter().take(PROBLEMS_SHOWN).cloned());
    if problems.len() > PROBLEMS_SHOWN {
        lines.push(count(
            ctx.lang,
            Msg::FilingViewProblemsMore,
            problems.len() - PROBLEMS_SHOWN,
        ));
    }
    lines
}

/// The two halves with the bar between them, then what is wrong, the keys and the figures, with the
/// menu of the row over them. The halves are wrapped so a drag is followed anywhere.
pub fn filing_page<'a>(
    state: &'a State,
    page: &'a PlanPage,
    [left, right, footer]: [Element<'a, Message>; 3],
    trouble: Vec<String>,
    ctx: ViewCtx<'_>,
) -> Stack<'a, Message> {
    let split = &state.split;
    let left_width = panes::left_width(split, ctx.window.width, ctx.saved_left);
    let side_by_side = row![
        container(left).width(left_width),
        handle(
            split,
            Bar::Between,
            Axis::Columns,
            state.focus.bar(&STOPS).is_some(),
            Message::Split,
            ctx.lang,
            ctx.palette
        ),
        container(right).width(Length::Fill),
    ]
    .height(Length::Fill);
    let halves = with_split_layer(
        side_by_side,
        split,
        Message::Split,
        None,
        ctx.lang,
        ctx.palette,
    );
    let whole = column![halves]
        .extend(
            trouble
                .into_iter()
                .map(|line| plan_side_line(error_line(line, ctx.palette))),
        )
        .push(key_bar(state, ctx))
        .push(footer);
    with_row_menu(
        whole.into(),
        page,
        Message::Page,
        ctx.window,
        ctx.lang,
        ctx.palette,
    )
}

pub fn view<'a>(state: &'a State, ctx: ViewCtx<'_>) -> Element<'a, Message> {
    if state.mail.is_some() {
        return crate::mail::view(state, ctx);
    }
    let Some(session) = state.session.as_ref() else {
        return text("").into();
    };
    let left_width = panes::left_width(&state.split, ctx.window.width, ctx.saved_left);
    let right_width = panes::right_width(&state.split, ctx.window.width, ctx.saved_left);
    let parts = [
        left(session, left_width, ctx),
        right(session, right_width, ctx),
        footer(session, ctx.lang, ctx.palette),
    ];
    let question = session.question.as_ref();
    filing_page(state, &session.page, parts, trouble(session, ctx), ctx)
        .push(question.map(|open| question_dialog(open, ctx)))
        .into()
}

//! The filing tab: two halves side by side, the bar below, and a question over
//! them.

use iced::widget::{column, container, row, text};
use iced::{Element, Length};
use ncrs_i18n::Msg;
use ncrs_ui_kit::kit::error_line;
use ncrs_ui_kit::page::view::with_row_menu;
use ncrs_ui_kit::plan_rows::plan_side_line;
use ncrs_ui_kit::splitter::{handle, with_split_layer, Axis, SplitState};

use crate::ctx::ViewCtx;
use crate::footer::footer;
use crate::left::left;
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

/// The two halves with the bar between them, the whole wrapped so a drag is followed anywhere.
pub fn halves_with_bar<'a>(
    split: &SplitState<Bar>,
    has_focus: bool,
    left_half: impl Into<Element<'a, Message>>,
    right_half: impl Into<Element<'a, Message>>,
    ctx: ViewCtx<'_>,
) -> Element<'a, Message> {
    let halves = row![
        left_half.into(),
        handle(
            split,
            Bar::Between,
            Axis::Columns,
            has_focus,
            Message::Split,
            ctx.lang,
            ctx.palette
        ),
        right_half.into(),
    ]
    .height(Length::Fill);
    with_split_layer(halves, split, Message::Split, None, ctx.lang, ctx.palette)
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
    let halves = halves_with_bar(
        &state.split,
        state.focus.bar(&STOPS).is_some(),
        container(left(session, left_width, ctx)).width(left_width),
        container(right(session, right_width, ctx)).width(Length::Fill),
        ctx,
    );
    let mut page = column![halves];
    for line in trouble(session, ctx) {
        page = page.push(plan_side_line(error_line(line, ctx.palette)));
    }
    let whole = page
        .push(key_bar(state, ctx))
        .push(footer(session, ctx.lang, ctx.palette));
    let question = session.question.as_ref();
    with_row_menu(
        whole.into(),
        &session.page,
        Message::Page,
        ctx.window,
        ctx.lang,
        ctx.palette,
    )
    .push(question.map(|question| question_dialog(question, ctx)))
    .into()
}

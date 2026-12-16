//! The filing tab: two halves side by side, the bar below, and a question over
//! them.

use iced::widget::{column, container, row, stack, text};
use iced::{Element, Length};
use ncrs_i18n::{fill_template, Msg};
use ncrs_ui_kit::kit::{dim_line, error_line};
use ncrs_ui_kit::plan_rows::plan_side_line;
use ncrs_ui_kit::splitter::{handle, with_split_layer, Axis, SplitState};

use crate::ctx::ViewCtx;
use crate::footer::footer;
use crate::left::left;
use crate::message::Message;
use crate::panes::{self, Bar};
use crate::question::question_dialog;
use crate::right::right;
use crate::run::waiting_line;
use crate::state::{Session, State};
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

/// What the keys do while the bar has them.
pub fn bar_status<'a>(ctx: ViewCtx<'_>) -> Element<'a, Message> {
    let text = fill_template(
        ctx.lang.text(Msg::SplitterStatus),
        &[("{escape}", ctx.lang.text(Msg::SplitterEscapeBack))],
    );
    plan_side_line(dim_line(text, ctx.palette))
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
        state.bar_has_focus,
        container(left(session, left_width, ctx)).width(left_width),
        container(right(session, right_width, ctx)).width(Length::Fill),
        ctx,
    );
    let mut page = column![halves];
    for line in trouble(session, ctx) {
        page = page.push(plan_side_line(error_line(line, ctx.palette)));
    }
    if state.bar_has_focus {
        page = page.push(bar_status(ctx));
    }
    let page_with_footer = page.push(footer(session, ctx.lang, ctx.palette));
    match &session.question {
        Some(question) => stack![page_with_footer, question_dialog(question, ctx)].into(),
        None => page_with_footer.into(),
    }
}

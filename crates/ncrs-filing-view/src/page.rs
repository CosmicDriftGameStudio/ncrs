//! What a key or a click does in the list on the left.

use iced::Task;
use ncrs_ui_kit::page::keys::{KeyMode, PageKey};
use ncrs_ui_kit::page::list_page::{Asked, PageMessage};
use ncrs_ui_kit::page::question::Answer;
use ncrs_ui_kit::page::tab_stops::BarKey;

use crate::action::Action;
use crate::ctx::Ctx;
use crate::list::PlanStop;
use crate::mail::MailMessage;
use crate::menu;
use crate::message::Message;
use crate::panes::STOPS;
use crate::state::State;
use crate::update::{nothing, only, split, step, Step};

pub fn update(state: &mut State, message: PageMessage<PlanStop>, ctx: &Ctx) -> Step {
    match message {
        PageMessage::Key(key) => key_pressed(state, key, ctx),
        other => in_the_list(state, other, ctx),
    }
}

/// A key goes to what lies on top: a question, the field of a name, the menu, the bar, the answers
/// of the row, then the list.
fn key_pressed(state: &mut State, key: PageKey, ctx: &Ctx) -> Step {
    let open = |session: &&mut crate::state::Session| {
        session.question.is_some() || session.renaming.is_some()
    };
    if let Some(session) = state.session.as_mut().filter(open) {
        if key == PageKey::Escape && session.question.take().is_none() {
            session.renaming = None;
        }
        return nothing();
    }
    if let Some(mail) = state
        .mail
        .as_mut()
        .filter(|mail| !mail.questions.is_empty())
    {
        let yes = match mail.ask.key(key) {
            Answer::Yes => true,
            Answer::No => false,
            Answer::Open => return nothing(),
        };
        return step(state, Message::Mail(MailMessage::Automatic(yes)), ctx);
    }
    if state.key_mode() == KeyMode::List {
        match state.focus.key(key, &STOPS) {
            BarKey::Done => return nothing(),
            BarKey::Split(bar) => return split(state, bar, ctx),
            BarKey::NotMine => {}
        }
        if let PageKey::Side { right, .. } = key {
            if marks_answer(state, right, ctx) {
                return nothing();
            }
        }
    }
    in_the_list(state, PageMessage::Key(key), ctx)
}

/// Right and Left walk the answers of the row; Left before the first one is for the list.
fn marks_answer(state: &mut State, right: bool, ctx: &Ctx) -> bool {
    let count = menu::answers(state, ctx.lang).len();
    let next = match state.marked_link() {
        _ if count == 0 => return false,
        None if !right => return false,
        None => Some(0),
        Some(at) if right => Some((at + 1).min(count - 1)),
        Some(at) => at.checked_sub(1),
    };
    state.mark_link(next);
    true
}

fn in_the_list(state: &mut State, message: PageMessage<PlanStop>, ctx: &Ctx) -> Step {
    // The field of the name loses the keys to the list, so what is typed next would be lost.
    if message.goes_to_the_list() {
        if let Some(session) = &mut state.session {
            session.renaming = None;
        }
    }
    let stops = state.stops();
    let Some(page) = state.page_mut() else {
        return nothing();
    };
    // The line for the rest goes when it opens; the cursor then takes the row at its place, which
    // the list only knows of a head the cursor has been on.
    if let PageMessage::Folded(head) = &message {
        if stops.iter().any(|stop| stop.key == *head) {
            page.list_mut().move_to(head.clone());
            page.settle(&stops);
        }
    }
    let (heard, asked) = page.update(message, &stops);
    let (started, action) = answered(state, asked, ctx);
    (Task::batch([heard.map(Message::Page), started]), action)
}

fn answered(state: &mut State, asked: Asked<PlanStop, Message>, ctx: &Ctx) -> Step {
    match asked {
        Asked::Nothing => nothing(),
        Asked::Open(_) => open_row(state, ctx),
        Asked::MarkGroup(head) => {
            if let Some(mail) = &mut state.mail {
                let rows = mail.rows_under(&head);
                mail.page.list_mut().toggle_rows(&rows);
            }
            nothing()
        }
        // The question about a rule leaves the list in reach of the pointer, but it has the keys.
        Asked::MenuFor(_) if state.key_mode() != KeyMode::List => nothing(),
        Asked::MenuFor(_) => {
            let items = menu::menu_items(state, ctx.lang);
            only(
                state
                    .page_mut()
                    .map_or_else(Task::none, |page| page.show_menu(items).map(Message::Page)),
            )
        }
        // The row may have changed since the menu opened, or another may stand in its place.
        Asked::Send(_) if state.chosen(state.cursor().as_ref()).is_none() => nothing(),
        Asked::Send(picked) => {
            let items = menu::menu_items(state, ctx.lang);
            let mut offered = items.iter().flatten();
            if offered.any(|item| item.message.as_ref() == Some(&picked)) {
                step(state, picked, ctx)
            } else {
                nothing()
            }
        }
        Asked::Escape => {
            let had_mark = state.marked_link().is_some();
            state.mark_link(None);
            let leaves = state.page_mut().is_some_and(|page| page.leaves(had_mark));
            (Task::none(), leaves.then_some(Action::ToPanels))
        }
    }
}

/// Enter on a row: the first press only marks an answer, so that none is given by habit.
fn open_row(state: &mut State, ctx: &Ctx) -> Step {
    let answers = menu::answers(state, ctx.lang);
    if answers.is_empty() {
        let shown = if state.mail.is_some() {
            Message::Mail(MailMessage::ShowSelected)
        } else {
            Message::StartRename
        };
        return step(state, shown, ctx);
    }
    let marked = state
        .marked_link()
        .and_then(|at| answers.into_iter().nth(at));
    match marked {
        Some(answer) => step(state, answer.message, ctx),
        None => {
            state.mark_link(Some(0));
            nothing()
        }
    }
}

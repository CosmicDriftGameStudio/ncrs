//! The menu of the row under the cursor.

use iced::Task;
use ncrs_ui_kit::row_scroll::{row_in_window, FOCUSED_ROW_ID};

use super::{apply, ask, nothing, plan_source, quiet, Outcome, LIST_ID};
use crate::action::Action;
use crate::ctx::Ctx;
use crate::menu::{menu_items, next_enabled, MenuItem};
use crate::message::{Message, RowEntry};
use crate::state::{Mode, RowMenu, State};

pub(in crate::update) fn row_menu_items(state: &State, ctx: &Ctx) -> Vec<MenuItem> {
    menu_items(state.current(), plan_source(&state.scope, ctx).is_some())
}

pub(in crate::update) fn open_row_menu(state: &mut State, ctx: &Ctx) -> Outcome {
    let free = state.mode == Mode::List
        && !state.boxes_open
        && state.confirm.is_none()
        && state.move_picker.is_none();
    if !free || state.current().is_none() {
        return nothing();
    }
    let items = row_menu_items(state, ctx);
    let cursor = items.iter().position(|item| item.enabled).unwrap_or(0);
    state.row_menu = Some(RowMenu { cursor, row: None });
    quiet(measure_row())
}

pub(in crate::update) fn measure_row() -> Task<Message> {
    row_in_window(LIST_ID, FOCUSED_ROW_ID).map(Message::RowMeasured)
}

pub(in crate::update) fn step_row_menu(state: &mut State, step: isize, ctx: &Ctx) {
    let items = row_menu_items(state, ctx);
    if let Some(menu) = state.row_menu.as_mut() {
        menu.cursor = next_enabled(&items, menu.cursor, step);
    }
}

pub(in crate::update) fn pick_row_entry(state: &mut State, entry: RowEntry, ctx: &Ctx) -> Outcome {
    state.row_menu = None;
    match (entry.command(), state.current()) {
        (Some(command), _) => apply(state, command, ctx),
        (None, Some(item)) => ask(Action::RuleFromMail(item.reference())),
        (None, None) => nothing(),
    }
}

pub(in crate::update) fn enter_row_menu(state: &mut State, ctx: &Ctx) -> Outcome {
    let cursor = state.row_menu.map_or(0, |menu| menu.cursor);
    let picked = row_menu_items(state, ctx)
        .into_iter()
        .nth(cursor)
        .filter(|item| item.enabled)
        .map(|item| item.entry);
    match picked {
        Some(entry) => pick_row_entry(state, entry, ctx),
        None => nothing(),
    }
}

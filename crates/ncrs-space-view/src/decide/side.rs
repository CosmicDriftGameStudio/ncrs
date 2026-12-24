//! The overview beside the decide list: which line the keys are on, and which folder opens.

use std::path::{Path, PathBuf};

use iced::Task;
use ncrs_space::Group;
use ncrs_ui_kit::page::list_model::Stop;
use ncrs_ui_kit::page::list_page::{Asked, PageMessage};

use super::DecideArea;
use crate::ctx::Ctx;
use crate::message::Message;
use crate::rows::{RowKind, GROUP_ORDER};
use crate::state::State;
use crate::update::{nothing, Outcome};

/// One stop for each line drawn: the merged worktrees are one line, known by its first folder.
pub fn stops(state: &State) -> Vec<Stop<PathBuf>> {
    let lines = GROUP_ORDER.into_iter().flat_map(|group| {
        let lines = if group == Group::Worktrees {
            1
        } else {
            usize::MAX
        };
        state.group_rows(group).take(lines)
    });
    lines
        .map(|row| Stop::row(row.path.clone(), 0, None))
        .collect()
}

/// Enter and a click open the folder of the line.
pub fn update(state: &mut State, message: PageMessage<PathBuf>, ctx: &Ctx) -> Outcome {
    let stops = stops(state);
    let Some(pane) = state.decide.as_mut() else {
        return nothing();
    };
    let clicked = match &message {
        PageMessage::Pressed(path) => Some(path.clone()),
        _ => None,
    };
    let (list_task, asked) = pane.side.update(message, &stops);
    let task = list_task.map(Message::Side);
    let wanted = match asked {
        Asked::Open(path) => Some(path),
        _ => clicked,
    };
    let Some(path) = wanted else {
        return (task, Vec::new());
    };
    let (opened, actions) = open_row(state, &path, ctx);
    (Task::batch([task, opened]), actions)
}

/// Opens the folder of a row to decide on and gives its list the keys; any other row, and the
/// folder that is open, stay.
pub fn open_row(state: &mut State, path: &Path, ctx: &Ctx) -> Outcome {
    let Some(row) = state.row_by_path(path) else {
        return nothing();
    };
    let is_downloads = row.kind == RowKind::Downloads;
    let opens = row.group == Group::Decide && row.can_trash();
    if !opens
        || state
            .decide
            .as_ref()
            .is_some_and(|pane| pane.folder == path)
    {
        return nothing();
    }
    state.focus.go_to(DecideArea::List);
    super::open(&mut state.decide, path.to_path_buf(), is_downloads, ctx)
}

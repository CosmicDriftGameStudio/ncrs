//! Local branches marked in the left list and deleted together.

use iced::Task;
use ncrs_git::{ActionError, DeletedBranches};

use crate::actions::{Notice, Question};
use crate::handlers::{self, current_branch};
use crate::job::Job;
use crate::state::{SidebarItem, State};
use crate::update::{quiet, step, Outcome};

/// The name of the local branch a row of the left list stands for.
fn branch_at(state: &State, row: usize) -> Option<String> {
    let SidebarItem::Local(index) = state.sidebar_items().get(row).copied()? else {
        return None;
    };
    Some(state.overview.as_ref()?.local.get(index)?.name.clone())
}

/// Space: marks the branch under the cursor, or lifts its mark.
pub fn toggle(state: &mut State) -> Task<crate::message::Message> {
    if let Some(name) = branch_at(state, state.sidebar_cursor) {
        if !state.marked_branches.remove(&name) {
            state.marked_branches.insert(name);
        }
    }
    Task::none()
}

/// Shift with an arrow: marks the row it leaves and the one it reaches.
pub fn extend(state: &mut State, delta: isize) -> Task<crate::message::Message> {
    let marked = |list: &mut State, row: usize| {
        if let Some(name) = branch_at(list, row) {
            list.marked_branches.insert(name);
        }
    };
    marked(state, state.sidebar_cursor);
    let rows = state.sidebar_items().len();
    state.sidebar_cursor = step(state.sidebar_cursor, delta, rows);
    marked(state, state.sidebar_cursor);
    Task::none()
}

/// Lifts every mark; whether there was one.
pub fn clear(state: &mut State) -> bool {
    let had = !state.marked_branches.is_empty();
    state.marked_branches.clear();
    had
}

/// The branches git would refuse to delete now: the checked-out one and those
/// checked out in a worktree.
fn is_checked_out(state: &State, name: &str) -> bool {
    name == current_branch(state)
        || state.overview.as_ref().is_some_and(|overview| {
            overview
                .worktrees
                .iter()
                .any(|worktree| worktree.branch.as_deref() == Some(name))
        })
}

/// The marked branches that still exist, split into those that can be deleted and
/// those that are checked out somewhere: `(names, skipped)`.
fn marked_split(state: &State) -> (Vec<String>, Vec<String>) {
    let Some(overview) = state.overview.as_ref() else {
        return (Vec::new(), Vec::new());
    };
    let (skipped, names): (Vec<String>, Vec<String>) = overview
        .local
        .iter()
        .filter(|branch| state.marked_branches.contains(&branch.name))
        .map(|branch| branch.name.clone())
        .partition(|name| is_checked_out(state, name));
    (names, skipped)
}

/// How many marked branches the delete would take.
pub fn deletable_count(state: &State) -> usize {
    marked_split(state).0.len()
}

/// The delete key or entry while branches are marked: one question for all of
/// them. `None` where nothing is marked, so the row alone is deleted.
pub fn ask_delete(state: &mut State) -> Option<Outcome> {
    let (names, skipped) = marked_split(state);
    if names.is_empty() && skipped.is_empty() {
        return None;
    }
    if names.is_empty() {
        state.actions.notice = Some(Notice::BranchesCheckedOut { branches: skipped });
        return Some(quiet(Task::none()));
    }
    Some(handlers::ask(
        state,
        Some(Question::DeleteBranches { names, skipped }),
    ))
}

/// What came of the delete: keeps the way back and turns the unmerged ones into
/// the one notice. A failure that is not "unmerged" is handed on, or shown in
/// that notice when there is one: the offer to delete the rest must not vanish.
pub fn deleted(state: &mut State, result: DeletedBranches) -> Option<ActionError> {
    let DeletedBranches {
        undo,
        unmerged,
        failure,
    } = result;
    state.marked_branches.clear();
    if undo.is_some() {
        state.actions.undo = undo.clone();
    }
    if unmerged.is_empty() {
        return failure;
    }
    state.actions.notice = Some(Notice::BranchesNotMerged {
        branches: unmerged,
        earlier: undo,
        failure: failure.map(|error| error.to_string()),
    });
    None
}

/// "Delete anyway" on the notice: force-deletes exactly the unmerged branches.
pub fn delete_anyway(state: &mut State) -> Outcome {
    let Some(Notice::BranchesNotMerged {
        branches, earlier, ..
    }) = state.actions.notice.clone()
    else {
        return quiet(Task::none());
    };
    // The way back of the first go only counts while it is still the one on offer.
    let still_offered = earlier.filter(|record| state.actions.undo.as_ref() == Some(record));
    handlers::start(
        state,
        Job::DeleteBranches {
            names: branches,
            force: true,
            earlier: still_offered,
        },
    )
}

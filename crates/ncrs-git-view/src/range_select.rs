//! A range of commits selected in the middle: the right side sums what the
//! range changed.

use std::ops::RangeInclusive;

use iced::Task;
use ncrs_git::{ChangedFile, LogCommit, EMPTY_TREE};

use crate::branch_marks;
use crate::ctx::Ctx;
use crate::state::{Detail, State, Subject};
use crate::update::{failed, quiet, show_detail, Outcome};

/// How many characters of an id the header writes.
const SHORT: usize = 7;

/// The two ends of the range for the header of the detail pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RangeEnds {
    /// How many commits the range holds, the local changes not counted.
    pub commits: usize,
    pub with_working: bool,
    /// The short id of the oldest commit.
    pub oldest: String,
    /// The short id of the newest commit; `None` where the local changes are the newest.
    pub newest: Option<String>,
}

/// The rows of the selected range, newest first; `None` while only one row is chosen.
pub fn rows(state: &State) -> Option<RangeInclusive<usize>> {
    let anchor = state.place_of(state.commit_anchor.as_ref()?)?;
    let cursor = state.commit_place();
    (anchor != cursor).then(|| anchor.min(cursor)..=anchor.max(cursor))
}

/// The range can be summed: see [`subject`].
pub fn is_active(state: &State) -> bool {
    subject(state).is_some()
}

/// A range is selected but cannot be summed: the right side stays with the commit under the cursor.
pub fn is_blocked(state: &State) -> bool {
    rows(state).is_some() && subject(state).is_none()
}

pub fn contains(state: &State, row: usize) -> bool {
    rows(state).is_some_and(|range| range.contains(&row))
}

/// The rows run down one line of history: each commit is the first parent of the one
/// above it, and the local changes sit on HEAD. Only then the commits between the two
/// ends are exactly the rows the user sees.
fn follows_one_line(state: &State, range: &RangeInclusive<usize>) -> bool {
    let mut above: Option<&LogCommit> = None;
    let mut working_above = false;
    for row in range.clone() {
        let Some(commit) = state.commit_at(row) else {
            working_above = true;
            continue;
        };
        let fits = match above {
            Some(newer) => newer.parents.first() == Some(&commit.id),
            None if working_above => {
                state.log.as_ref().and_then(|log| log.head.as_ref()) == Some(&commit.id)
            }
            None => true,
        };
        if !fits {
            return false;
        }
        above = Some(commit);
    }
    true
}

/// What the range changed as a whole: from the first parent of its oldest commit
/// to its newest commit, or to the working copy when that row is in it.
/// Only with no filter, and only for rows that follow one line of history; else `None`.
pub fn subject(state: &State) -> Option<Subject> {
    let range = rows(state)?;
    if !state.commits.filter().is_empty() || !follows_one_line(state, &range) {
        return None;
    }
    let oldest = state.commit_at(*range.end())?;
    let from = oldest
        .parents
        .first()
        .cloned()
        .unwrap_or_else(|| EMPTY_TREE.to_owned());
    let to = state
        .commit_at(*range.start())
        .map(|commit| commit.id.clone());
    Some(Subject::Compare { from, to })
}

pub fn ends(state: &State) -> Option<RangeEnds> {
    let range = rows(state)?;
    let short = |row: usize| {
        state
            .commit_at(row)
            .map(|commit| commit.id.chars().take(SHORT).collect::<String>())
    };
    let newest = short(*range.start());
    let with_working = newest.is_none();
    let commits = range.clone().count() - usize::from(with_working);
    Some(RangeEnds {
        commits,
        with_working,
        oldest: short(*range.end())?,
        newest,
    })
}

/// A row that is outside the range ends it; a press inside keeps it.
pub fn keep_if_inside(state: &mut State, row: Option<usize>) {
    if !row.is_some_and(|place| contains(state, place)) {
        state.commit_anchor = None;
    }
}

/// Esc: ends the range, or lifts the marks of the branches; whether there was one.
pub fn escape_step(state: &mut State) -> bool {
    state.commit_anchor.take().is_some() || branch_marks::clear(state)
}

pub fn loaded(
    state: &mut State,
    ctx: &Ctx,
    generation: u64,
    subject: Subject,
    result: Result<Vec<ChangedFile>, String>,
) -> Outcome {
    if !state.loads.detail.is_current(generation) {
        return quiet(Task::none());
    }
    match result {
        Ok(files) => {
            let detail = Detail {
                subject,
                info: None,
                files,
            };
            show_detail(state, detail);
            quiet(Task::none())
        }
        Err(reason) => failed(state, ctx, &reason),
    }
}

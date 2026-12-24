//! The clean-up dialog of the Git tab: merged branches and worktrees of this
//! repository, what stays, and the deletion of what is ticked. The scan fetches
//! first (`fetch --prune`, never prompting); the remote tips are read before
//! the fetch so a branch merged on the server differs from one that got new
//! commits after its last push.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use iced::Task;
use ncrs_git::{
    cleanup_list, remote_state, remote_tips, ActionError, CleanupCounts, CleanupList, CleanupPlan,
    CleanupReport, CleanupResult, CleanupTarget, Git, RemoteState,
};
use ncrs_ui_kit::kit::Tone;
use ncrs_ui_kit::page::keys::PageKey;
use ncrs_ui_kit::page::list_model::{ListModel, Stop};
use ncrs_ui_kit::page::question::Question as Buttons;
use ncrs_ui_kit::row_scroll::{row_into_view, FOCUSED_ROW_ID};

use crate::actions::Dialog;
use crate::ctx::Ctx;
use crate::handlers;
use crate::job::{Done, Job};
use crate::message::Message;
use crate::state::State;
use crate::update::{quiet, Outcome};

/// The scrollable with what can go and what stays.
pub const LIST_ID: &str = "git-cleanup";

/// How many rows PageUp and PageDown go: the list has a fixed height.
const PAGE_ROWS: isize = 10;

/// One thing the person can tick.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Pick {
    Branch(String),
    Worktree(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phase {
    Fetching,
    Ready,
    /// The question before the deletion lies over the list.
    Asking(Buttons),
    Deleting,
    Done,
}

/// A line the keys stop on.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Line {
    Item(Pick),
    /// The head of what stays.
    Keep,
    /// The box for the remote branches.
    Remote,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CleanupDialog {
    pub phase: Phase,
    pub list: CleanupList,
    /// The cursor, the ticks, and whether the list of what stays is open.
    pub rows: ListModel<Line>,
    pub fetch_error: Option<String>,
    pub report: Option<CleanupReport>,
    /// The default branch, for "in {main}".
    pub main: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CleanupMessage {
    Open,
    /// A click: ticks the line, or folds the list of what stays.
    Press(Line),
    Confirm,
}

impl CleanupDialog {
    fn fetching(main: String) -> Self {
        Self {
            phase: Phase::Fetching,
            list: CleanupList::default(),
            rows: ListModel::default(),
            fetch_error: None,
            report: None,
            main,
        }
    }

    /// Worktrees first, then branches: the order the backend deletes in.
    pub fn picks(&self) -> Vec<Pick> {
        let worktrees = self
            .list
            .worktrees
            .iter()
            .map(|found| Pick::Worktree(found.path.clone()));
        let branches = self
            .list
            .branches
            .iter()
            .map(|found| Pick::Branch(found.name.clone()));
        worktrees.chain(branches).collect()
    }

    /// Branches whose remote branch may go with them; a worktree takes its own along.
    pub fn remote_count(&self) -> usize {
        let of_worktrees = self.list.worktrees.iter().map(|found| &found.branch);
        of_worktrees
            .chain(&self.list.branches)
            .filter(|found| found.remote_tip.is_some())
            .count()
    }

    /// Everything starts ticked but the worktrees with ignored files, which no undo brings back,
    /// and the remote branches.
    fn stop(&self, line: Line) -> Stop<Line> {
        let by_hand = match &line {
            Line::Keep => return Stop::head(line, 0, self.keeps_open()),
            Line::Remote => true,
            Line::Item(Pick::Branch(_)) => false,
            Line::Item(Pick::Worktree(path)) => {
                let mut offered = self.list.worktrees.iter();
                offered.any(|found| found.path == *path && !found.ignored_files.is_empty())
            }
        };
        if by_hand {
            Stop::row_by_hand(line, 0)
        } else {
            Stop::row(line, 0, Some(true))
        }
    }

    /// The lines in the order of the screen.
    pub fn stops(&self) -> Vec<Stop<Line>> {
        let items = self.picks().into_iter().map(Line::Item);
        let keep = (!self.list.kept.is_empty()).then_some(Line::Keep);
        let remote = (self.remote_count() > 0).then_some(Line::Remote);
        items
            .chain(keep)
            .chain(remote)
            .map(|line| self.stop(line))
            .collect()
    }

    pub fn line_at_cursor(&self) -> Option<Line> {
        self.rows.cursor(&self.stops()).map(|stop| stop.key.clone())
    }

    pub fn is_ticked(&self, line: Line) -> bool {
        self.rows.is_on(&self.stop(line)) == Some(true)
    }

    /// The list of what stays is open.
    pub fn keeps_open(&self) -> bool {
        self.rows.is_open(&Line::Keep, false)
    }

    /// The list is there to be chosen from, with or without the question over it.
    pub const fn shows_choice(&self) -> bool {
        matches!(self.phase, Phase::Ready | Phase::Asking(_))
    }

    pub fn press(&mut self, line: Line) {
        if line == Line::Keep {
            self.rows.flip(line);
        } else if self.phase == Phase::Ready {
            self.rows.toggle_row(&self.stop(line));
        }
    }

    pub fn plan(&self) -> CleanupPlan {
        CleanupPlan {
            branches: self
                .list
                .branches
                .iter()
                .filter(|found| self.is_ticked(Line::Item(Pick::Branch(found.name.clone()))))
                .cloned()
                .collect(),
            worktrees: self
                .list
                .worktrees
                .iter()
                .filter(|found| self.is_ticked(Line::Item(Pick::Worktree(found.path.clone()))))
                .cloned()
                .collect(),
            delete_remote: self.remote_count() > 0 && self.is_ticked(Line::Remote),
        }
    }

    /// What became of a row after the deletion.
    pub fn result_of(&self, pick: &Pick) -> Option<CleanupResult<&ActionError>> {
        let (branch, folder) = match pick {
            Pick::Branch(name) => {
                let mut offered = self.list.branches.iter();
                (offered.find(|found| found.name == *name)?, None)
            }
            Pick::Worktree(path) => {
                let mut offered = self.list.worktrees.iter();
                let found = offered.find(|found| found.path == *path)?;
                (&found.branch, Some(path.as_path()))
            }
        };
        self.report
            .as_ref()?
            .result_of(&branch.name, folder, branch.upstream.as_deref())
    }

    pub fn result_counts(&self) -> CleanupCounts {
        let picks = self.picks();
        picks
            .iter()
            .filter_map(|pick| self.result_of(pick))
            .collect()
    }
}

/// Reads the remote tips, fetches, and sorts. A fetch that fails (or that the
/// repository's own config would turn into a program run) leaves the state of
/// the last fetch, with the reason.
pub fn scan(git: &Git) -> Result<Done, ActionError> {
    let stop = Arc::new(AtomicBool::new(false));
    let tips_before: BTreeMap<String, String> = remote_tips(git.root(), &stop)?;
    let fetch = git.fetch(None);
    let fetched = fetch.is_ok();
    let remote: RemoteState = remote_state(git.root(), fetched, &stop)?;
    let overview = ncrs_git::refs(git.root(), &stop)?;
    Ok(Done::CleanupScan {
        list: cleanup_list(&overview, &tips_before, &remote),
        fetch_error: fetch.err().map(|error| error.to_string()),
    })
}

/// The fetch for the scan is done: the dialog shows the list.
pub fn scanned(state: &mut State, list: CleanupList, fetch_error: Option<String>) {
    let Some(Dialog::Cleanup(dialog)) = state.actions.dialog.as_mut() else {
        return;
    };
    if dialog.phase != Phase::Fetching {
        return;
    }
    dialog.list = list;
    dialog.fetch_error = fetch_error;
    dialog.rows = ListModel::default();
    dialog.phase = Phase::Ready;
}

/// The deletion is done. Returns the folders of the worktrees that went, for the app.
pub fn cleaned(state: &mut State, report: CleanupReport) -> Vec<PathBuf> {
    let gone = report
        .rows
        .iter()
        .filter(|row| row.result.is_ok())
        .filter_map(|row| match &row.target {
            CleanupTarget::Worktree(path) => Some(path.clone()),
            _ => None,
        })
        .collect();
    if report.undo.is_some() {
        state.actions.undo = report.undo.clone();
    }
    if let Some(Dialog::Cleanup(dialog)) = state.actions.dialog.as_mut() {
        dialog.phase = Phase::Done;
        dialog.report = Some(report);
    }
    gone
}

/// Whether the job belongs to the dialog: its failure closes it.
pub const fn is_cleanup_job(job: &Job) -> bool {
    matches!(job, Job::FetchForCleanup | Job::CleanUp(_))
}

fn open(state: &mut State) -> Outcome {
    let idle = state.actions.busy.is_none()
        && state.actions.unavailable.is_none()
        && !state.actions.dialog_open()
        && !state.actions.background_fetch;
    if !idle {
        return quiet(Task::none());
    }
    let main = state
        .overview
        .as_ref()
        .and_then(|overview| overview.main_branch.clone())
        .unwrap_or_else(|| "main".to_owned());
    state.actions.dialog = Some(Dialog::Cleanup(Box::new(CleanupDialog::fetching(main))));
    handlers::start(state, Job::FetchForCleanup)
}

fn confirm(state: &mut State) -> Outcome {
    let Some(Dialog::Cleanup(dialog)) = state.actions.dialog.as_mut() else {
        return quiet(Task::none());
    };
    match dialog.phase {
        Phase::Fetching | Phase::Asking(_) | Phase::Deleting => quiet(Task::none()),
        Phase::Done => {
            state.actions.dialog = None;
            quiet(Task::none())
        }
        Phase::Ready => {
            let plan = dialog.plan();
            if !(plan.branches.is_empty() && plan.worktrees.is_empty()) {
                dialog.phase = Phase::Asking(Buttons::new(Tone::Danger));
            }
            quiet(Task::none())
        }
    }
}

/// The confirm button of the question deletes; without a question it is the dialog's own button.
pub fn confirmed(state: &mut State) -> Outcome {
    // Without a job nothing would ever end the deleting: the question stays open.
    let can_delete = state.takes_a_job();
    match state.actions.dialog.as_mut() {
        Some(Dialog::Cleanup(dialog)) if matches!(dialog.phase, Phase::Asking(_)) => {
            if !can_delete {
                return quiet(Task::none());
            }
            let plan = dialog.plan();
            dialog.phase = Phase::Deleting;
            handlers::start(state, Job::CleanUp(plan))
        }
        _ => confirm(state),
    }
}

/// Shuts only the question; the dialog stays with its ticks.
pub fn close_question(state: &mut State) -> bool {
    match state.actions.dialog.as_mut() {
        Some(Dialog::Cleanup(dialog)) if matches!(dialog.phase, Phase::Asking(_)) => {
            dialog.phase = Phase::Ready;
            true
        }
        _ => false,
    }
}

pub fn is_deleting(state: &State) -> bool {
    matches!(&state.actions.dialog, Some(Dialog::Cleanup(dialog)) if dialog.phase == Phase::Deleting)
}

pub fn key(state: &mut State, key: PageKey, ctx: &Ctx) -> Outcome {
    match key {
        PageKey::Escape => return handlers::act(state, Message::CloseDialog, ctx),
        PageKey::Enter => return confirm(state),
        _ => {}
    }
    let Some(Dialog::Cleanup(dialog)) = state.actions.dialog.as_mut() else {
        return quiet(Task::none());
    };
    let stops = dialog.stops();
    let ready = dialog.phase == Phase::Ready;
    match key {
        PageKey::Move(step) => dialog.rows.move_by(step.rows(PAGE_ROWS), &stops),
        PageKey::Extend(step) if ready => dialog.rows.extend_by(step.rows(PAGE_ROWS), &stops),
        PageKey::Side { right, .. } => dialog.rows.fold(right, &stops),
        PageKey::MarkAll if ready => dialog.rows.mark_all(&stops),
        PageKey::Space if ready => {
            if let Some(stop) = dialog.rows.cursor(&stops) {
                dialog.rows.toggle_row(stop);
            }
        }
        _ => {}
    }
    // The box for the remote branches is under the list, not in it.
    if dialog.line_at_cursor() == Some(Line::Remote) {
        return quiet(Task::none());
    }
    quiet(row_into_view(LIST_ID, FOCUSED_ROW_ID))
}

pub fn update(state: &mut State, message: CleanupMessage) -> Outcome {
    match message {
        CleanupMessage::Open => return open(state),
        CleanupMessage::Confirm => return confirm(state),
        CleanupMessage::Press(line) => {
            if let Some(Dialog::Cleanup(dialog)) = state.actions.dialog.as_mut() {
                dialog.press(line);
            }
        }
    }
    quiet(Task::none())
}

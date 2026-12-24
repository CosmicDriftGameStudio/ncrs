//! From the button to the run: the dialog for what is ticked, the run that starts at once with a
//! row per folder, and the result it leaves.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use iced::Task;
use ncrs_filing::execute::OwnTrashItem;
use ncrs_fs::transfer::Tick;
use ncrs_space::{Entry, EntryKind, Group, WorktreeSpace};

use crate::action::Action;
use crate::confirm::{ConfirmKind, ConfirmState};
use crate::ctx::Ctx;
use crate::message::{Finished, Message};
use crate::rows::DisplayRow;
use crate::state::{ResultState, Running, State};
use crate::tasks;
use crate::update::{nothing, start_measure, Outcome};

fn entry_of_row<'a>(state: &'a State, row: &'a DisplayRow) -> impl Iterator<Item = &'a Entry> {
    let entries = state
        .scan
        .as_deref()
        .map(|scan| scan.entries.as_slice())
        .unwrap_or_default();
    row.entries
        .iter()
        .filter_map(move |place| entries.get(*place))
}

fn worktree_of(entry: &Entry) -> Option<WorktreeSpace> {
    match &entry.kind {
        EntryKind::Worktree(worktree) => Some(worktree.clone()),
        EntryKind::Catalog(_) | EntryKind::Decide(_) => None,
    }
}

/// What the entries of the ticked rows are: sorted by what the delete does with them.
#[derive(Default)]
struct Picked {
    safe: Vec<Entry>,
    worktrees: Vec<WorktreeSpace>,
    in_use: Vec<Entry>,
    in_use_worktrees: Vec<WorktreeSpace>,
    own: Vec<Entry>,
    holders: Vec<String>,
}

impl Picked {
    fn add(&mut self, entry: &Entry) {
        match (entry.group, worktree_of(entry)) {
            (Group::Decide, _) => self.own.push(entry.clone()),
            (Group::InUse, worktree) => {
                for holder in &entry.held_by {
                    if !self.holders.contains(&holder.name) {
                        self.holders.push(holder.name.clone());
                    }
                }
                match worktree {
                    Some(held) => self.in_use_worktrees.push(held),
                    None => self.in_use.push(entry.clone()),
                }
            }
            (_, Some(worktree)) => self.worktrees.push(worktree),
            (_, None) => self.safe.push(entry.clone()),
        }
    }

    fn only_worktrees(&mut self) {
        self.safe.clear();
        self.in_use.clear();
        self.own.clear();
    }

    fn runs_something(&self) -> bool {
        !(self.safe.is_empty()
            && self.worktrees.is_empty()
            && self.in_use.is_empty()
            && self.in_use_worktrees.is_empty())
    }

    fn is_empty(&self) -> bool {
        !self.runs_something() && self.own.is_empty()
    }

    fn into_dialog(self, kind: ConfirmKind, ctx: &Ctx) -> ConfirmState {
        let unknown_use = !ctx.processes_known && self.runs_something();
        let mut ask = ConfirmState::new(kind, self.safe, self.worktrees, unknown_use)
            .with_held_and_own(self.in_use, self.in_use_worktrees, self.holders, self.own);
        ask.with_worktrees = ask.offers_worktrees(ctx.store_build);
        ask
    }
}

/// A question about a delete for good comes only from the list the user sees: not over the
/// decide pane or the rules, and not while a run goes on.
const fn may_ask(state: &State) -> bool {
    state.running.is_none() && state.decide.is_none() && !state.show_rules
}

fn ask(state: &mut State, picked: Picked, kind: ConfirmKind, ctx: &Ctx) -> Outcome {
    if picked.is_empty() {
        return nothing();
    }
    state.confirm = Some(picked.into_dialog(kind, ctx));
    (state.page.shut().map(Message::Page), Vec::new())
}

/// Builds the dialog for what the button takes: the ticked rows, or the row at `only`.
/// A measure that runs goes on being shown; the run stops it when it starts.
pub fn open_confirm(
    state: &mut State,
    kind: ConfirmKind,
    only: Option<&Path>,
    ctx: &Ctx,
) -> Outcome {
    if !may_ask(state) {
        return nothing();
    }
    if kind == ConfirmKind::Worktrees && ctx.store_build {
        return nothing();
    }
    let rows: Vec<&DisplayRow> = match kind {
        ConfirmKind::Safe => [Group::Safe, Group::Worktrees, Group::InUse, Group::Decide]
            .into_iter()
            .flat_map(|group| state.ticked_rows(group))
            .collect(),
        ConfirmKind::Worktrees => [Group::Worktrees, Group::InUse]
            .into_iter()
            .flat_map(|group| state.ticked_rows(group))
            .collect(),
        ConfirmKind::One => only
            .and_then(|path| state.row_by_path(path))
            .filter(|row| state.is_offered(row))
            .into_iter()
            .collect(),
    };
    let mut picked = Picked::default();
    for row in rows {
        for entry in entry_of_row(state, row) {
            picked.add(entry);
        }
    }
    if kind == ConfirmKind::Worktrees {
        picked.only_worktrees();
    }
    ask(state, picked, kind, ctx)
}

/// The skipped rows of the last run, asked once more.
pub fn retry(state: &mut State, ctx: &Ctx) -> Outcome {
    let Some(result) = &state.result else {
        return nothing();
    };
    let skipped: Vec<PathBuf> = result
        .log
        .rows
        .iter()
        .filter(|row| row.outcome.is_err())
        .map(|row| row.path.clone())
        .collect();
    if skipped.is_empty() || !may_ask(state) {
        return nothing();
    }
    let mut picked = Picked::default();
    for row in state
        .rows
        .iter()
        .filter(|row| row.is_deletable() && row.members.iter().any(|path| skipped.contains(path)))
    {
        for entry in entry_of_row(state, row).filter(|entry| skipped.contains(&entry.path)) {
            picked.add(entry);
        }
    }
    ask(state, picked, ConfirmKind::One, ctx)
}

/// The own files of the plan, one trash run for each folder they lie in.
fn trash_actions(own: &[Entry]) -> Vec<Action> {
    let mut by_folder: Vec<(PathBuf, Vec<OwnTrashItem>)> = Vec::new();
    for entry in own {
        let folder = entry
            .path
            .parent()
            .map_or_else(|| entry.path.clone(), PathBuf::from);
        let item = OwnTrashItem {
            path: entry.path.clone(),
            size: entry.size.bytes,
            modified: entry.modified,
        };
        match by_folder.iter_mut().find(|(root, _)| *root == folder) {
            Some((_, items)) => items.push(item),
            None => by_folder.push((folder, vec![item])),
        }
    }
    by_folder
        .into_iter()
        .map(|(root, items)| Action::TrashOwn {
            root,
            items,
            empty_after: false,
        })
        .collect()
}

/// The run begins at once: the page shows every folder of it, waiting, and the run takes them
/// one by one. A measure that runs is stopped; a new one follows when the run ends.
pub fn accept(state: &mut State, ctx: &Ctx) -> Outcome {
    let Some(confirm) = state.confirm.take() else {
        return nothing();
    };
    if !ctx.changes_allowed {
        return (Task::none(), vec![Action::RefusedLocked]);
    }
    let plan = confirm.plan();
    let kind = confirm.kind;
    let total = plan.run_total();
    let mut actions = trash_actions(&plan.own);
    if total == 0 {
        return (Task::none(), actions);
    }
    if let Some(measuring) = state.measuring.take() {
        measuring
            .stop
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }
    state.run_id += 1;
    let stop = Arc::new(AtomicBool::new(false));
    let free_before = state.volume_now().map_or(0, |volume| volume.available);
    state.running = Some(Running {
        run: state.run_id,
        stop: Arc::clone(&stop),
        plan: plan.clone(),
        kind,
        done: 0,
        total,
        measured_whole: !state.measure_unfinished,
        free_before,
        rows: Vec::new(),
    });
    state.settle_result(&ctx.home, ctx.store_build);
    let task = tasks::delete(
        state.run_id,
        plan,
        ctx.home.clone(),
        ctx.settings.never_touch.clone(),
        ctx.log_dir.clone(),
        stop,
    );
    actions.insert(0, Action::SetJobProgress(Tick::items(0, total)));
    (task, actions)
}

pub fn run_finished(state: &mut State, ctx: &Ctx, finished: Finished) -> Outcome {
    let Some(running) = state.running.take_if(|running| running.run == finished.run) else {
        return nothing();
    };
    state.failure = finished.log_error;
    let mut result = ResultState {
        log: finished.log,
        unknown: running.plan.unknown,
        free_before: running.free_before,
        free_after: finished.free_after,
        kind: running.kind,
        all_safe_gone: false,
        log_run: None,
    };
    result.all_safe_gone = running.measured_whole
        && state.group_rows(Group::Safe).next().is_some()
        && state.group_rows(Group::Safe).all(|row| {
            row.members.iter().all(|folder| {
                result
                    .logged(folder)
                    .is_some_and(|logged| logged.outcome.is_ok())
            })
        });
    state.result = Some(result);
    let before = state.scan_without_deleted();
    let again = start_measure(state, ctx, before);
    (
        Task::batch([again, tasks::read_log(ctx.log_dir.clone())]),
        vec![Action::ClearJobProgress],
    )
}

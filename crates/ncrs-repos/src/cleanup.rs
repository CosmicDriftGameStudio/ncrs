//! "Clean up": fetches the chosen repositories, lists what is merged and
//! deletes what the person ticked. Nothing without a tick: a worktree with
//! changes stays, and nothing runs with `--force`.

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use iced::Task;
use ncrs_git::{
    CleanupBranch, CleanupList, CleanupPlan, CleanupReason, CleanupReport, CleanupTarget,
    UndoRecord, UndoSummary,
};
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::kit::{Check, Tone};
use ncrs_ui_kit::page::keys::PageKey;
use ncrs_ui_kit::page::list_model::Stop;
use ncrs_ui_kit::page::list_page::{Asked, ListPage, PageMessage};
use ncrs_ui_kit::page::question::{Answer, Question};
use ncrs_ui_kit::theme::size;

use crate::action::Action;
use crate::cleanup_tasks;
use crate::ctx::Ctx;
use crate::message::Message;
use crate::panes::Area;
use crate::rows::name_of;
use crate::state::{Scope, State};
use crate::summary::Reading;
use crate::update::{enqueue_read, pump_reads, Outcome};

/// The id of the scrollable around the entries of the pane.
pub const CLEANUP_LIST_ID: &str = "repos-cleanup-list";

/// What can be ticked: a worktree (its branch goes with it) or a branch.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Offer {
    Worktree(PathBuf),
    Branch(String),
}

/// One entry of one repository.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pick {
    pub repo: PathBuf,
    pub offer: Offer,
}

/// Why an entry is offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfferReason {
    InDefault,
    Gone,
    WorktreeOnly,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub pick: Pick,
    /// The branch.
    pub name: String,
    /// The folder of a worktree.
    pub folder: Option<PathBuf>,
    /// What of the worktree git ignores: no undo brings it back.
    pub ignored_files: Vec<String>,
    pub reason: OfferReason,
    /// The remote branch (`origin/feat`) that goes with it when the box for the remote is ticked.
    pub remote: Option<String>,
}

/// What reading one repository gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scan {
    pub list: CleanupList,
    pub default_branch: Option<String>,
    /// Why the fetch failed; the list is then the state of the last fetch.
    pub fetch_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RepoState {
    Waiting,
    Running,
    Scanned(Box<Scan>),
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Reading,
    Ready,
    Deleting,
    Done,
}

/// What Undo came to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Undone {
    pub branches: usize,
    pub failures: Vec<(PathBuf, String)>,
}

/// A line the cursor can stand on.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Line {
    Group(PathBuf),
    Item(Pick),
}

#[derive(Debug, Clone, PartialEq)]
pub enum CleanupMessage {
    Open,
    /// From the menu of a row: for the marked repositories when it is one of them, else for it alone.
    OpenFor(PathBuf),
    Close,
    ToggleKeep,
    ToggleRemote,
    /// The button that deletes: it asks first, like Enter.
    Ask,
    /// A button of the question.
    Answered(bool),
    Undo,
}

/// What the work of the pane came to; the number is its [`Cleanup::generation`].
#[derive(Debug, Clone, PartialEq)]
pub enum CleanupDone {
    Scanned(u64, PathBuf, Box<Result<Scan, String>>),
    Deleted(u64, PathBuf, Box<Result<CleanupReport, String>>),
    Undone(u64, Vec<(PathBuf, Result<(), String>)>),
}

/// The pane while it is open.
#[derive(Debug)]
pub struct Cleanup {
    pub scope: Scope,
    /// The repositories in the order of the pane.
    pub order: Vec<PathBuf>,
    pub repos: BTreeMap<PathBuf, RepoState>,
    /// Repositories that wait for a free place, to be read or to be deleted in.
    pub queue: VecDeque<PathBuf>,
    pub running: usize,
    pub phase: Phase,
    /// The cursor, the ticks and the folded repositories.
    pub page: ListPage<Line, Message>,
    /// Whether what is ticked is to be deleted, asked in a dialog.
    pub question: Option<Question>,
    /// The label of the red button of the question, with the numbers it was asked with.
    pub confirm_label: String,
    /// The Keep section shows its text.
    pub keep_open: bool,
    pub delete_remote: bool,
    pub fetched_at: Option<SystemTime>,
    pub reports: BTreeMap<PathBuf, Result<CleanupReport, String>>,
    pub undos: Vec<(PathBuf, UndoRecord)>,
    pub undone: Option<Undone>,
    /// Which opening of the pane this is; results of an earlier one are dropped.
    pub generation: u64,
    /// What the user confirmed, per repository; the deletes run from exactly this.
    pub plans: BTreeMap<PathBuf, CleanupPlan>,
}

/// A row of the pane: ticked until the user says otherwise, but a worktree with files no undo
/// brings back only by hand.
fn row_of(item: Item) -> Stop<Line> {
    let line = Line::Item(item.pick);
    if item.ignored_files.is_empty() {
        Stop::row(line, 1, Some(true))
    } else {
        Stop::row_by_hand(line, 1)
    }
}

impl Cleanup {
    fn new(
        generation: u64,
        scope: Scope,
        order: Vec<PathBuf>,
        repos: BTreeMap<PathBuf, RepoState>,
    ) -> Self {
        let queue = order
            .iter()
            .filter(|path| repos.get(*path) == Some(&RepoState::Waiting))
            .cloned()
            .collect();
        let phase = if repos.values().any(|repo| *repo == RepoState::Waiting) {
            Phase::Reading
        } else {
            Phase::Ready
        };
        let mut cleanup = Self {
            scope,
            order,
            repos,
            queue,
            running: 0,
            phase,
            page: ListPage::new(CLEANUP_LIST_ID, size::CHECK_ROW),
            question: None,
            confirm_label: String::new(),
            keep_open: false,
            delete_remote: false,
            fetched_at: None,
            reports: BTreeMap::new(),
            undos: Vec::new(),
            undone: None,
            generation,
            plans: BTreeMap::new(),
        };
        cleanup.start_on_first_head();
        cleanup
    }

    fn start_on_first_head(&mut self) {
        if let Some(head) = self.stops().first() {
            self.page.list_mut().move_to(head.key.clone());
        }
    }

    pub fn scan(&self, repo: &Path) -> Option<&Scan> {
        match self.repos.get(repo) {
            Some(RepoState::Scanned(scan)) => Some(scan),
            _ => None,
        }
    }

    /// The entries of a repository: worktrees first, then branches.
    pub fn items(&self, repo: &Path) -> Vec<Item> {
        let Some(scan) = self.scan(repo) else {
            return Vec::new();
        };
        let worktrees = scan.list.worktrees.iter().map(|found| Item {
            pick: Pick {
                repo: repo.to_path_buf(),
                offer: Offer::Worktree(found.path.clone()),
            },
            name: found.branch.name.clone(),
            folder: Some(found.path.clone()),
            ignored_files: found.ignored_files.clone(),
            reason: OfferReason::WorktreeOnly,
            remote: found
                .branch
                .remote_tip
                .as_ref()
                .and(found.branch.upstream.clone()),
        });
        let branches = scan.list.branches.iter().map(|found| Item {
            pick: Pick {
                repo: repo.to_path_buf(),
                offer: Offer::Branch(found.name.clone()),
            },
            name: found.name.clone(),
            folder: None,
            ignored_files: Vec::new(),
            reason: match found.reason {
                CleanupReason::InDefault => OfferReason::InDefault,
                CleanupReason::UpstreamGone => OfferReason::Gone,
            },
            remote: found.remote_tip.as_ref().and(found.upstream.clone()),
        });
        worktrees.chain(branches).collect()
    }

    fn rows(&self, repo: &Path) -> Vec<Stop<Line>> {
        self.items(repo).into_iter().map(row_of).collect()
    }

    pub fn is_ticked(&self, item: &Item) -> bool {
        self.page.list().is_on(&row_of(item.clone())) == Some(true)
    }

    pub fn group_check(&self, repo: &Path) -> Check {
        self.page.list().check(&self.rows(repo))
    }

    pub fn is_open(&self, repo: &Path) -> bool {
        let head = Line::Group(repo.to_path_buf());
        self.page.list().is_open(&head, true)
    }

    fn toggle_group(&mut self, repo: &Path) {
        let rows = self.rows(repo);
        self.page.list_mut().toggle_rows(&rows);
    }

    /// The repositories that offer something, in the order of the pane.
    pub fn offering(&self) -> Vec<&Path> {
        self.order
            .iter()
            .map(PathBuf::as_path)
            .filter(|repo| !self.items(repo).is_empty())
            .collect()
    }

    /// Repositories that were read and have nothing to delete.
    pub fn without_offers(&self) -> Vec<&Path> {
        self.order
            .iter()
            .map(PathBuf::as_path)
            .filter(|repo| self.scan(repo).is_some() && self.items(repo).is_empty())
            .collect()
    }

    /// Where the keyboard stops now, top to bottom.
    pub fn stops(&self) -> Vec<Stop<Line>> {
        let mut stops = Vec::new();
        for repo in self.offering() {
            let is_open = self.is_open(repo);
            stops.push(Stop::head(Line::Group(repo.to_path_buf()), 0, is_open));
            if is_open {
                stops.extend(self.rows(repo));
            }
        }
        stops
    }

    /// How many branches and worktrees are offered, and in how many repositories.
    pub fn offered(&self) -> (usize, usize, usize) {
        let (mut branches, mut worktrees, mut repos) = (0, 0, 0);
        for repo in self.offering() {
            repos += 1;
            if let Some(scan) = self.scan(repo) {
                branches += scan.list.branches.len();
                worktrees += scan.list.worktrees.len();
            }
        }
        (branches, worktrees, repos)
    }

    /// How many entries are ticked, and in how many repositories.
    pub fn ticked(&self) -> (usize, usize) {
        let mut entries = 0;
        let mut repos = 0;
        for repo in self.offering() {
            let here = self.page.list().ticked(&self.rows(repo)).count();
            entries += here;
            repos += usize::from(here > 0);
        }
        (entries, repos)
    }

    /// What `plan_for` would delete from a remote: ticked branches that are in
    /// the default branch and have a remote branch. The count, and the remote.
    pub fn remote_candidates(&self) -> (usize, Option<String>) {
        let mut count = 0;
        let mut remote = None;
        for repo in self.offering() {
            let Some(plan) = self.plan_for(repo) else {
                continue;
            };
            let branches = plan
                .branches
                .iter()
                .chain(plan.worktrees.iter().map(|found| &found.branch));
            for branch in branches.filter(|branch| branch.remote_tip.is_some()) {
                if let Some(name) = &branch.upstream {
                    count += 1;
                    remote.get_or_insert_with(|| {
                        name.split_once('/')
                            .map_or(name.clone(), |(first, _)| first.to_owned())
                    });
                }
            }
        }
        (count, remote)
    }

    /// What is ticked in `repo`; none when nothing is.
    pub fn plan_for(&self, repo: &Path) -> Option<CleanupPlan> {
        let scan = self.scan(repo)?;
        let rows = self.rows(repo);
        let ticked: Vec<&Line> = self.page.list().ticked(&rows).collect();
        let is_ticked = |offer: Offer| {
            let pick = Pick {
                repo: repo.to_path_buf(),
                offer,
            };
            ticked.contains(&&Line::Item(pick))
        };
        let branches: Vec<CleanupBranch> = scan
            .list
            .branches
            .iter()
            .filter(|found| is_ticked(Offer::Branch(found.name.clone())))
            .cloned()
            .collect();
        let worktrees: Vec<_> = scan
            .list
            .worktrees
            .iter()
            .filter(|found| is_ticked(Offer::Worktree(found.path.clone())))
            .cloned()
            .collect();
        (!branches.is_empty() || !worktrees.is_empty()).then_some(CleanupPlan {
            branches,
            worktrees,
            delete_remote: self.delete_remote,
        })
    }

    /// Repositories that have an end result for reading or deleting.
    pub fn read_count(&self) -> usize {
        self.repos
            .values()
            .filter(|repo| !matches!(repo, RepoState::Waiting | RepoState::Running))
            .count()
    }

    /// What happened to an entry: `None` while nothing was deleted, else its
    /// result, with the reason git gave when it failed.
    pub fn result_of(&self, item: &Item) -> Option<Result<(), String>> {
        let outcome = self.reports.get(&item.pick.repo)?;
        let report = match outcome {
            Ok(report) => report,
            Err(reason) => return Some(Err(reason.clone())),
        };
        let targets: Vec<CleanupTarget> = match &item.pick.offer {
            Offer::Worktree(path) => vec![
                CleanupTarget::Worktree(path.clone()),
                CleanupTarget::Branch(item.name.clone()),
            ],
            Offer::Branch(name) => vec![CleanupTarget::Branch(name.clone())],
        };
        let mut seen = false;
        for row in report
            .rows
            .iter()
            .filter(|row| targets.contains(&row.target))
        {
            seen = true;
            if let Err(error) = &row.result {
                return Some(Err(crate::bulk::error_line(error)));
            }
        }
        seen.then_some(Ok(()))
    }

    /// How many entries were deleted.
    pub fn deleted_count(&self) -> usize {
        self.offering()
            .into_iter()
            .flat_map(|repo| self.items(repo))
            .filter(|item| matches!(self.result_of(item), Some(Ok(()))))
            .count()
    }

    /// How many entries the deleting could not delete.
    pub fn failed_count(&self) -> usize {
        self.offering()
            .into_iter()
            .flat_map(|repo| self.items(repo))
            .filter(|item| matches!(self.result_of(item), Some(Err(_))))
            .count()
    }
}

fn quiet(task: Task<Message>) -> Outcome {
    (task, Vec::new())
}

fn limit(ctx: &Ctx) -> usize {
    usize::from(ctx.settings.concurrency).max(1)
}

pub fn open(state: &mut State, (scope, mut targets): (Scope, Vec<PathBuf>), ctx: &Ctx) -> Outcome {
    let busy = state.run.as_ref().is_some_and(|run| !run.is_finished());
    if !ctx.actions_available || busy || state.cleanup.is_some() || state.clone.is_some() {
        return quiet(Task::none());
    }
    targets.sort_by_cached_key(|path| (name_of(path).to_lowercase(), path.clone()));
    let repos: BTreeMap<PathBuf, RepoState> = targets
        .iter()
        .map(|path| {
            let known = match state.readings.get(path) {
                Some(Reading::Unreadable(why)) => RepoState::Failed(why.clone()),
                Some(Reading::Gone) => {
                    RepoState::Failed(ctx.lang.text(Msg::ReposFolderGone).to_owned())
                }
                Some(Reading::Read(_)) | None => RepoState::Waiting,
            };
            (path.clone(), known)
        })
        .collect();
    if repos.is_empty() {
        return quiet(Task::none());
    }
    let shut = state.page.shut().map(Message::Page);
    state.focus.go_to(Area::Cleanup);
    state.cleanup_generation += 1;
    state.cleanup = Some(Cleanup::new(
        state.cleanup_generation,
        scope,
        targets,
        repos,
    ));
    quiet(Task::batch([shut, pump_scans(state, ctx)]))
}

fn pump_scans(state: &mut State, ctx: &Ctx) -> Task<Message> {
    let mut started = Vec::new();
    while let Some(cleanup) = state.cleanup.as_mut() {
        if cleanup.phase != Phase::Reading || cleanup.running >= limit(ctx) {
            break;
        }
        let Some(path) = cleanup.queue.pop_front() else {
            break;
        };
        cleanup.running += 1;
        cleanup.repos.insert(path.clone(), RepoState::Running);
        started.push(cleanup_tasks::scan(
            cleanup.generation,
            path,
            Arc::clone(&state.stop),
        ));
    }
    Task::batch(started)
}

fn pump_deletes(state: &mut State, ctx: &Ctx) -> Task<Message> {
    let mut started = Vec::new();
    while let Some(cleanup) = state.cleanup.as_mut() {
        if cleanup.phase != Phase::Deleting || cleanup.running >= limit(ctx) {
            break;
        }
        let Some(path) = cleanup.queue.pop_front() else {
            break;
        };
        let Some(plan) = cleanup.plans.get(&path).cloned() else {
            continue;
        };
        cleanup.running += 1;
        started.push(cleanup_tasks::delete(cleanup.generation, path, plan));
    }
    Task::batch(started)
}

fn scanned(
    state: &mut State,
    ctx: &Ctx,
    generation: u64,
    path: PathBuf,
    result: Result<Scan, String>,
) -> Outcome {
    let Some(cleanup) = state.cleanup.as_mut().filter(|cleanup| {
        cleanup.generation == generation
            && cleanup.phase == Phase::Reading
            && cleanup.repos.get(&path) == Some(&RepoState::Running)
    }) else {
        return quiet(Task::none());
    };
    cleanup.running = cleanup.running.saturating_sub(1);
    let was_at_the_top = cleanup.page.list().index(&cleanup.stops()) == 0;
    cleanup.repos.insert(
        path.clone(),
        match result {
            Ok(scan) => RepoState::Scanned(Box::new(scan)),
            Err(reason) => RepoState::Failed(reason),
        },
    );
    if was_at_the_top {
        cleanup.start_on_first_head();
    }
    cleanup.fetched_at = Some(ctx.now);
    if cleanup.queue.is_empty() && cleanup.running == 0 {
        cleanup.phase = Phase::Ready;
    }
    enqueue_read(state, path);
    quiet(Task::batch([
        pump_scans(state, ctx),
        pump_reads(state, ctx),
    ]))
}

fn confirm(state: &mut State, ctx: &Ctx) -> Outcome {
    let Some(cleanup) = state.cleanup.as_mut() else {
        return quiet(Task::none());
    };
    if cleanup.phase != Phase::Ready || cleanup.ticked().0 == 0 {
        return quiet(Task::none());
    }
    cleanup.phase = Phase::Deleting;
    let plans: BTreeMap<PathBuf, CleanupPlan> = cleanup
        .order
        .iter()
        .filter_map(|path| Some((path.clone(), cleanup.plan_for(path)?)))
        .collect();
    cleanup.queue = cleanup
        .order
        .iter()
        .filter(|path| plans.contains_key(*path))
        .cloned()
        .collect();
    cleanup.plans = plans;
    quiet(pump_deletes(state, ctx))
}

fn deleted(
    state: &mut State,
    ctx: &Ctx,
    generation: u64,
    path: PathBuf,
    result: Result<CleanupReport, String>,
) -> Outcome {
    let Some(cleanup) = state.cleanup.as_mut().filter(|cleanup| {
        cleanup.generation == generation
            && cleanup.phase == Phase::Deleting
            && cleanup.plans.contains_key(&path)
            && !cleanup.reports.contains_key(&path)
    }) else {
        return quiet(Task::none());
    };
    cleanup.running = cleanup.running.saturating_sub(1);
    let mut actions = Vec::new();
    if let Ok(report) = &result {
        for row in report.rows.iter().filter(|row| row.result.is_ok()) {
            if let CleanupTarget::Worktree(folder) = &row.target {
                actions.push(Action::WorktreeRemoved(folder.clone()));
            }
        }
        if report.rows.iter().any(|row| row.result.is_ok()) {
            actions.push(Action::RepoChanged(path.clone()));
        }
        if let Some(undo) = report.undo.clone() {
            cleanup.undos.push((path.clone(), undo));
        }
    }
    cleanup.reports.insert(path.clone(), result);
    if cleanup.queue.is_empty() && cleanup.running == 0 {
        cleanup.phase = Phase::Done;
    }
    enqueue_read(state, path);
    (
        Task::batch([pump_deletes(state, ctx), pump_reads(state, ctx)]),
        actions,
    )
}

fn undo(state: &State) -> Outcome {
    let Some(cleanup) = state.cleanup.as_ref() else {
        return quiet(Task::none());
    };
    if cleanup.phase != Phase::Done || cleanup.undos.is_empty() {
        return quiet(Task::none());
    }
    quiet(cleanup_tasks::undo(
        cleanup.generation,
        cleanup.undos.clone(),
    ))
}

fn undone(
    state: &mut State,
    ctx: &Ctx,
    generation: u64,
    results: Vec<(PathBuf, Result<(), String>)>,
) -> Outcome {
    let Some(cleanup) = state
        .cleanup
        .as_mut()
        .filter(|cleanup| cleanup.generation == generation && cleanup.phase == Phase::Done)
    else {
        return quiet(Task::none());
    };
    let mut outcome = Undone::default();
    let mut actions = Vec::new();
    let mut touched = Vec::new();
    for (path, result) in results {
        match result {
            Ok(()) => {
                for (_, record) in cleanup.undos.iter().filter(|(root, _)| *root == path) {
                    if let UndoSummary::CleanUp { branches } = &record.summary {
                        outcome.branches += branches;
                    }
                }
                cleanup.undos.retain(|(root, _)| *root != path);
                cleanup.reports.remove(&path);
                actions.push(Action::RepoChanged(path.clone()));
                touched.push(path);
            }
            Err(reason) => outcome.failures.push((path, reason)),
        }
    }
    cleanup.undone = Some(outcome);
    for path in touched {
        enqueue_read(state, path);
    }
    (pump_reads(state, ctx), actions)
}

/// Enter on any line and the button: the question, if anything is ticked.
fn ask(cleanup: &mut Cleanup, lang: Language) {
    let (entries, repos) = cleanup.ticked();
    if cleanup.phase != Phase::Ready || entries == 0 {
        return;
    }
    let label = if repos == 1 {
        Msg::GitViewCleanupConfirm
    } else {
        Msg::ReposCleanupConfirm
    };
    cleanup.confirm_label = fill_template(
        lang.text(label),
        &[
            ("{count}", &entries.to_string()),
            ("{repos}", &repos.to_string()),
        ],
    );
    cleanup.question = Some(Question::new(Tone::Danger));
}

fn answered(state: &mut State, is_yes: bool, ctx: &Ctx) -> Outcome {
    let question = state
        .cleanup
        .as_mut()
        .and_then(|cleanup| cleanup.question.take());
    if question.is_some() && is_yes {
        confirm(state, ctx)
    } else {
        quiet(Task::none())
    }
}

/// A key while the question is open.
pub fn question_key(state: &mut State, key: PageKey, ctx: &Ctx) -> Outcome {
    let open = state
        .cleanup
        .as_mut()
        .and_then(|cleanup| cleanup.question.as_mut());
    match open.map(|question| question.key(key)) {
        Some(Answer::Yes) => answered(state, true, ctx),
        Some(Answer::No) => answered(state, false, ctx),
        Some(Answer::Box | Answer::Open) | None => quiet(Task::none()),
    }
}

/// What the page of the pane gets of `message`: the boxes act only while the pane is ready.
fn for_the_page(message: PageMessage<Line>, phase: Phase) -> Option<PageMessage<Line>> {
    let is_ready = phase == Phase::Ready;
    match message {
        PageMessage::Key(PageKey::Space | PageKey::MarkAll)
        | PageMessage::Ticked(_)
        | PageMessage::AllTicked
            if !is_ready =>
        {
            None
        }
        PageMessage::Key(PageKey::Extend(step)) if !is_ready => {
            Some(PageMessage::Key(PageKey::Move(step)))
        }
        other => Some(other),
    }
}

/// The keys and the pointer in the pane.
pub fn pane(state: &mut State, message: PageMessage<Line>, ctx: &Ctx) -> Task<Message> {
    let Some(cleanup) = state.cleanup.as_mut() else {
        return Task::none();
    };
    if message == PageMessage::Key(PageKey::Enter) {
        ask(cleanup, ctx.lang);
        return Task::none();
    }
    let Some(heard) = for_the_page(message, cleanup.phase) else {
        return Task::none();
    };
    let stops = cleanup.stops();
    let (task, asked) = cleanup.page.update(heard, &stops);
    if let Asked::MarkGroup(Line::Group(repo)) = asked {
        cleanup.toggle_group(&repo);
    }
    task.map(Message::Pane)
}

/// Closes the pane; `false` when none is open. One that deletes stays.
pub fn close(state: &mut State) -> bool {
    let Some(cleanup) = &state.cleanup else {
        return false;
    };
    if cleanup.phase != Phase::Deleting {
        state.cleanup = None;
        state.focus.go_to(Area::List);
    }
    true
}

pub fn done(state: &mut State, message: CleanupDone, ctx: &Ctx) -> Outcome {
    match message {
        CleanupDone::Scanned(generation, path, result) => {
            scanned(state, ctx, generation, path, *result)
        }
        CleanupDone::Deleted(generation, path, result) => {
            deleted(state, ctx, generation, path, *result)
        }
        CleanupDone::Undone(generation, results) => undone(state, ctx, generation, results),
    }
}

pub fn update(state: &mut State, message: CleanupMessage, ctx: &Ctx) -> Outcome {
    match message {
        CleanupMessage::Open => {
            let targets = state.targets();
            return open(state, targets, ctx);
        }
        CleanupMessage::OpenFor(path) => {
            let targets = state.targets_of_row(&path);
            return open(state, targets, ctx);
        }
        CleanupMessage::Undo => return undo(state),
        CleanupMessage::Answered(is_yes) => return answered(state, is_yes, ctx),
        CleanupMessage::Close => {
            close(state);
        }
        CleanupMessage::ToggleKeep => {
            if let Some(cleanup) = state.cleanup.as_mut() {
                cleanup.keep_open = !cleanup.keep_open;
            }
        }
        CleanupMessage::ToggleRemote => {
            if let Some(cleanup) = state.cleanup.as_mut() {
                cleanup.delete_remote ^= cleanup.phase == Phase::Ready;
            }
        }
        CleanupMessage::Ask => {
            if let Some(cleanup) = state.cleanup.as_mut() {
                ask(cleanup, ctx.lang);
            }
        }
    }
    quiet(Task::none())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ncrs_git::CleanupWorktree;

    fn branch(name: &str, reason: CleanupReason, upstream: Option<&str>) -> CleanupBranch {
        CleanupBranch {
            name: name.to_owned(),
            sha: "abc".to_owned(),
            reason,
            upstream: upstream.map(str::to_owned),
            tip_time: 0,
            remote_tip: upstream
                .filter(|_| reason == CleanupReason::InDefault)
                .map(|_| "def".to_owned()),
        }
    }

    fn pane() -> (Cleanup, PathBuf) {
        let repo = PathBuf::from("/work/app");
        let list = CleanupList {
            branches: vec![
                branch("done", CleanupReason::InDefault, Some("origin/done")),
                branch("gone", CleanupReason::UpstreamGone, Some("origin/gone")),
            ],
            worktrees: vec![CleanupWorktree {
                path: PathBuf::from("/work/app-wt"),
                branch: branch("wt", CleanupReason::InDefault, None),
                ignored_files: Vec::new(),
            }],
            kept: Vec::new(),
        };
        let scan = Scan {
            list,
            default_branch: Some("main".to_owned()),
            fetch_error: None,
        };
        let repos = BTreeMap::from([(repo.clone(), RepoState::Scanned(Box::new(scan)))]);
        (
            Cleanup::new(1, Scope::Favourites(1), vec![repo.clone()], repos),
            repo,
        )
    }

    #[test]
    fn everything_offered_is_ticked_and_a_group_untick_clears_it() {
        let (mut cleanup, repo) = pane();
        assert_eq!(cleanup.group_check(&repo), Check::On);
        assert_eq!(cleanup.ticked(), (3, 1));
        cleanup.toggle_group(&repo);
        assert_eq!(cleanup.group_check(&repo), Check::Off);
        assert!(cleanup.plan_for(&repo).is_none());
    }

    #[test]
    fn a_worktree_with_ignored_files_is_not_ticked() {
        let (cleanup, repo) = pane();
        let mut scan = cleanup.scan(&repo).unwrap().clone();
        scan.list.worktrees[0].ignored_files = vec![".env".to_owned()];
        let repos = BTreeMap::from([(repo.clone(), RepoState::Scanned(Box::new(scan)))]);
        let with_ignored = Cleanup::new(1, Scope::Favourites(1), vec![repo.clone()], repos);
        assert_eq!(with_ignored.ticked(), (2, 1));
        assert!(with_ignored.plan_for(&repo).unwrap().worktrees.is_empty());
    }

    #[test]
    fn only_ticked_entries_go_into_the_plan_and_remote_is_off_by_default() {
        let (mut cleanup, repo) = pane();
        let rows = cleanup.rows(&repo);
        cleanup.page.list_mut().toggle_row(rows.last().unwrap());
        let plan = cleanup.plan_for(&repo).unwrap_or_default();
        assert_eq!(plan.branches.len(), 1);
        assert_eq!(plan.worktrees.len(), 1);
        assert!(!plan.delete_remote);
        assert_eq!(cleanup.group_check(&repo), Check::Mixed);
    }

    #[test]
    fn remote_candidates_count_only_ticked_branches_in_the_default_branch() {
        let (cleanup, _) = pane();
        assert_eq!(cleanup.remote_candidates(), (1, Some("origin".to_owned())));
    }
}

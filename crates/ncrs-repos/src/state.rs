use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::SystemTime;

use ncrs_git::RepoSummary;
use ncrs_ui_kit::git_state::RunOutcome;
use ncrs_ui_kit::page::keys::KeyMode;
use ncrs_ui_kit::page::list_model::Stop;
use ncrs_ui_kit::page::list_page::ListPage;
use ncrs_ui_kit::page::tab_stops::TabStops;
use ncrs_ui_kit::repo_row::RunSummary;
use ncrs_ui_kit::theme::size;

use crate::bulk::{BulkAction, Outcome};
use crate::cleanup::Cleanup;
use crate::credential::Credential;
use crate::log::Log;
use crate::message::Message;
use crate::panes::{tab_stops, Area, Split};
use crate::rows::{self, is_hidden_worktree, Group, GroupKey, RepoStop, Row, RowKind, Shape};
use crate::store::Store;
use crate::summary::Reading;

/// The id of the scrollable around the list.
const LIST_ID: &str = "repos-list";

/// What a bulk action applies to (G17): the marked repos, else the favourites,
/// else the repository of one row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Marked(usize),
    Favourites(usize),
    Row,
}

impl Scope {
    pub const fn count(self) -> usize {
        match self {
            Self::Marked(count) | Self::Favourites(count) => count,
            Self::Row => 1,
        }
    }
}

/// A bulk action that has been started, and what came of it.
#[derive(Debug)]
pub struct Run {
    pub action: BulkAction,
    pub scope: Scope,
    /// Every repository of the run, in the order it was started.
    pub order: Vec<PathBuf>,
    pub results: BTreeMap<PathBuf, Outcome>,
    pub queue: VecDeque<PathBuf>,
    pub running: usize,
    pub only_problems: bool,
    /// The log shows only this repository.
    pub details: Option<PathBuf>,
    pub log: Log,
}

impl Run {
    pub const fn action(&self) -> BulkAction {
        self.action
    }

    pub const fn scope(&self) -> Scope {
        self.scope
    }

    pub fn targets(&self) -> &[PathBuf] {
        &self.order
    }

    pub fn result(&self, path: &Path) -> Option<&Outcome> {
        self.results.get(path)
    }

    /// How many commands run right now.
    pub const fn running(&self) -> usize {
        self.running
    }

    /// How many repositories wait for a free place.
    pub fn waiting(&self) -> usize {
        self.queue.len()
    }

    pub fn is_finished(&self) -> bool {
        self.running == 0 && self.queue.is_empty()
    }

    pub fn has_problems(&self) -> bool {
        self.results.values().any(Outcome::is_problem)
    }

    pub const fn only_problems(&self) -> bool {
        self.only_problems
    }

    pub fn log(&self) -> &Log {
        &self.log
    }

    pub fn details(&self) -> Option<&Path> {
        self.details.as_deref()
    }

    /// Repositories that have an end result.
    pub fn done(&self) -> usize {
        self.results
            .values()
            .filter(|outcome| outcome.kind() != RunOutcome::Running)
            .count()
    }

    pub fn summary(&self) -> RunSummary {
        let kinds: Vec<RunOutcome> = self.results.values().map(Outcome::kind).collect();
        RunSummary::of(&kinds)
    }

    pub fn failed(&self) -> Vec<PathBuf> {
        self.order
            .iter()
            .filter(|path| self.results.get(*path).is_some_and(Outcome::is_failure))
            .cloned()
            .collect()
    }
}

fn repo_stop(path: &Path) -> Stop<RepoStop> {
    Stop::row(RepoStop::Row(path.to_path_buf()), 1, Some(false))
}

/// The tab.
#[derive(Debug)]
pub struct State {
    pub store: Store,
    pub file: Option<PathBuf>,
    pub readings: BTreeMap<PathBuf, Reading>,
    /// The cursor, the marks, the folded groups, the filter and the menu of the list.
    pub page: ListPage<RepoStop, Message>,
    pub only_needing_action: bool,
    /// The worktrees of a repository stand under it; remembered in `[repos]`.
    pub show_worktrees: bool,
    pub open_roots: Vec<PathBuf>,
    /// The flag of the scan that runs; none when none does.
    pub scanning: Option<Arc<AtomicBool>>,
    /// The scan that runs was stopped for a new one, which starts when it has ended.
    pub scan_again: bool,
    pub read_queue: VecDeque<PathBuf>,
    pub reads_running: usize,
    /// When the reading of every repository was last started.
    pub refreshed_at: Option<SystemTime>,
    pub run: Option<Run>,
    pub failure: Option<String>,
    /// What was wrong with the folder the person just picked, until the next thing they do.
    pub notice: Option<String>,
    pub clone: Option<crate::clone::CloneDraft>,
    /// The job number of this tab: the login questions of its pushes come back with it.
    pub job: u64,
    /// The login question git asks, shown as a dialog.
    pub credential: Option<Credential>,
    /// Questions that came while another one was shown.
    pub waiting_credentials: Vec<ncrs_git::askpass::AskRequest>,
    pub cleanup: Option<Cleanup>,
    /// The last closed clean-up that undo can still take back.
    pub undoable: Option<Cleanup>,
    /// The edges of the column head: the one dragged and the one under the pointer.
    pub split: ncrs_ui_kit::splitter::SplitState<ncrs_ui_kit::repo_row::RepoColumn>,
    /// The bars of the clean-up pane and the log: the one dragged and the one under the pointer.
    pub panes: ncrs_ui_kit::splitter::SplitState<crate::panes::Split>,
    /// What has the keys: the list, the clean-up pane or a bar.
    pub focus: TabStops<Area, Split>,
    /// Counts the openings of the clean-up pane.
    pub cleanup_generation: u64,
    /// Branches and worktrees each repository could lose, as of the last read.
    pub cleanable: BTreeMap<PathBuf, usize>,
    pub stop: Arc<AtomicBool>,
}

impl State {
    pub fn new(store: Store, file: Option<PathBuf>) -> Self {
        Self {
            store,
            file,
            readings: BTreeMap::new(),
            page: ListPage::new(LIST_ID, size::REPO_ROW),
            only_needing_action: false,
            show_worktrees: true,
            open_roots: Vec::new(),
            scanning: None,
            scan_again: false,
            read_queue: VecDeque::new(),
            reads_running: 0,
            refreshed_at: None,
            run: None,
            failure: None,
            notice: None,
            clone: None,
            job: ncrs_git::askpass::next_job(),
            credential: None,
            waiting_credentials: Vec::new(),
            cleanup: None,
            undoable: None,
            panes: ncrs_ui_kit::splitter::SplitState::default(),
            focus: TabStops::new(Area::List),
            cleanup_generation: 0,
            split: ncrs_ui_kit::splitter::SplitState::default(),
            cleanable: BTreeMap::new(),
            stop: Arc::new(AtomicBool::new(false)),
        }
    }

    /// A bulk action runs or the clone dialog is up.
    pub fn is_busy(&self) -> bool {
        self.clone.is_some() || self.run.as_ref().is_some_and(|run| !run.is_finished())
    }

    /// Whether undo has a clean-up to take back: that of the open pane, else the last closed one.
    pub fn can_undo_cleanup(&self) -> bool {
        match &self.cleanup {
            Some(open) => open.can_undo(),
            None => !self.is_busy() && self.undoable.as_ref().is_some_and(Cleanup::can_undo),
        }
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    pub fn reading(&self, path: &Path) -> Option<&Reading> {
        self.readings.get(path)
    }

    pub fn run(&self) -> Option<&Run> {
        self.run.as_ref()
    }

    pub fn filter(&self) -> &str {
        self.page.filter()
    }

    pub fn filter_focused(&self) -> bool {
        self.page.mode() == KeyMode::Field
    }

    pub const fn only_needing_action(&self) -> bool {
        self.only_needing_action
    }

    pub const fn show_worktrees(&self) -> bool {
        self.show_worktrees
    }

    pub const fn is_scanning(&self) -> bool {
        self.scanning.is_some()
    }

    pub fn failure(&self) -> Option<&str> {
        self.failure.as_deref().or(self.notice.as_deref())
    }

    pub fn menu_open(&self) -> bool {
        self.page.mode() == KeyMode::Menu
    }

    /// What the keys mean right now.
    pub fn key_mode(&self) -> KeyMode {
        let asks_to_delete = self
            .cleanup
            .as_ref()
            .is_some_and(|cleanup| cleanup.question.is_some());
        match &self.credential {
            Some(login) if login.is_yes_or_no() => KeyMode::Question,
            Some(_) => KeyMode::Text,
            None if asks_to_delete => KeyMode::Question,
            None if self.clone.is_some() => KeyMode::Text,
            None => self.page.mode(),
        }
    }

    /// Whether a field of the tab has the keyboard.
    pub fn takes_text(&self) -> bool {
        self.key_mode().takes_text()
    }

    /// The area or the bar the keys go to while no dialog, field or menu has them.
    /// `area` shows its cursor: it has the keys, or gets them back from a bar.
    pub fn is_area(&self, area: Area) -> bool {
        self.focus.area(&tab_stops(self)) == area
    }

    pub fn has_keys(&self, area: Area) -> bool {
        self.focus.has_keys(area, &tab_stops(self))
    }

    pub const fn clone_draft(&self) -> Option<&crate::clone::CloneDraft> {
        self.clone.as_ref()
    }

    pub fn is_folded(&self, key: &GroupKey) -> bool {
        !self
            .page
            .list()
            .is_open(&RepoStop::Group(key.clone()), true)
    }

    /// The groups as shown. A run does not change them; only after "only
    /// problems" were chosen are just the repos that went wrong left.
    pub fn groups(&self) -> Vec<Group> {
        let mut groups = self.open_groups();
        for group in &mut groups {
            if self.is_folded(&group.key) {
                group.open = false;
                group.rows.clear();
            }
        }
        groups
    }

    /// The same groups with every one of them open.
    pub fn open_groups(&self) -> Vec<Group> {
        let shape = Shape {
            readings: &self.readings,
            open_roots: &self.open_roots,
            filter: self.page.filter(),
            only_needing_action: self.only_needing_action,
            show_worktrees: self.show_worktrees,
        };
        let mut groups = rows::build(&self.store, &shape);
        if let Some(run) = self.run.as_ref().filter(|run| run.only_problems) {
            let keeps = |path: &Path| {
                run.order.iter().any(|target| target == path)
                    && run.results.get(path).is_some_and(Outcome::is_problem)
            };
            for group in &mut groups {
                group.rows.retain(|row| keeps(&row.owner));
                group.count = group
                    .rows
                    .iter()
                    .filter(|row| row.kind == RowKind::Repo)
                    .count();
            }
            groups.retain(|group| group.count > 0);
        }
        groups
    }

    /// Where the keyboard stops now, top to bottom.
    pub fn stops(&self) -> Vec<Stop<RepoStop>> {
        rows::stops(&self.groups())
    }

    /// The repository or the worktree under the cursor; none on the head of a group.
    pub fn cursor(&self) -> Option<PathBuf> {
        let stops = self.stops();
        match &self.page.list().cursor(&stops)?.key {
            RepoStop::Row(path) => Some(path.clone()),
            RepoStop::Group(_) => None,
        }
    }

    pub fn is_marked(&self, path: &Path) -> bool {
        self.page.list().is_on(&repo_stop(path)) == Some(true)
    }

    /// The marked repositories, worktrees left out, in path order; also those the filter or a
    /// folded group hides.
    pub fn marked_repos(&self) -> Vec<PathBuf> {
        let mut marked = self.own_rows(|path| self.is_marked(path));
        marked.sort();
        marked
    }

    /// The listed repositories `wanted` takes, in the order of the list; a worktree that hangs
    /// below its repository is none of them.
    fn own_rows(&self, wanted: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
        let listed = self.store.repos.iter().map(|entry| &entry.path);
        listed
            .filter(|path| wanted(path) && !is_hidden_worktree(path, &self.store, &self.readings))
            .cloned()
            .collect()
    }

    /// What a bulk action would run on: the marked repos, else the favourites,
    /// else the repository of the cursor.
    pub fn targets(&self) -> (Scope, Vec<PathBuf>) {
        let marked = self.marked_repos();
        if !marked.is_empty() {
            return (Scope::Marked(marked.len()), marked);
        }
        let favourites = self.own_rows(|path| self.store.is_favourite(path));
        if !favourites.is_empty() {
            return (Scope::Favourites(favourites.len()), favourites);
        }
        let row = self.cursor().and_then(|path| self.owner_of(&path));
        (Scope::Row, row.into_iter().collect())
    }

    /// What an action of the menu of `path` would run on: the marked repos when
    /// the row is one of them, else its own repository.
    pub fn targets_of_row(&self, path: &Path) -> (Scope, Vec<PathBuf>) {
        let marked = self.marked_repos();
        match self.owner_of(path) {
            Some(owner) if marked.contains(&owner) => (Scope::Marked(marked.len()), marked),
            owner => (Scope::Row, owner.into_iter().collect()),
        }
    }

    /// The listed repository of the row at `path`; that of a worktree's is the
    /// repository it belongs to.
    fn owner_of(&self, path: &Path) -> Option<PathBuf> {
        self.row(path)
            .map(|row| row.owner)
            .filter(|owner| self.store.contains(owner))
    }

    pub fn is_worktree_row(&self, path: &Path) -> bool {
        self.row(path)
            .is_some_and(|row| row.kind == RowKind::Worktree)
    }

    pub fn row(&self, path: &Path) -> Option<Row> {
        self.open_groups()
            .into_iter()
            .flat_map(|group| group.rows)
            .find(|row| row.path == path)
    }

    /// Repos behind their remote, repos with local changes, for the summary line.
    pub fn counts(&self) -> (usize, usize, usize) {
        let repos = self.own_rows(|_| true);
        let read = |path: &PathBuf| self.reading(path).and_then(Reading::summary);
        let summaries: Vec<_> = repos.iter().filter_map(read).collect();
        let count = |found: fn(&RepoSummary) -> bool| {
            summaries.iter().filter(|summary| found(summary)).count()
        };
        (
            repos.len(),
            count(|summary| summary.changed > 0),
            count(|summary| summary.behind > 0),
        )
    }
}

//! What the Git tab remembers.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use ncrs_git::{
    BranchInfo, ChangedFile, CommitDetail, FileDiff, Log, LogCommit, RefLabel, RefsOverview,
    WorktreeInfo,
};
use ncrs_ui_kit::git_rows::{CommitColumn, CommitColumns};
use ncrs_ui_kit::page::keys::KeyMode;
use ncrs_ui_kit::page::list_model::Stop;
use ncrs_ui_kit::page::list_page::ListPage;
use ncrs_ui_kit::page::tab_stops::TabStops;
use ncrs_ui_kit::splitter::{Pane, SplitState};
use ncrs_ui_kit::theme::size;

use crate::actions::{Actions, Dialog, MenuTarget, WipFocus};
use crate::credentials::JobToken;
use crate::file_views::{self, BlameState, HistoryState};
use crate::image_preview::ImagePreview;
use crate::message::Message;
use crate::page_keys::tab_stops;
use crate::panes::Split;
use crate::picker::Picker;
use crate::view::{COMMITS_ID, DETAIL_ID, SIDEBAR_ID};

/// Commits asked for at once; the next page asks for this many more.
pub const PAGE: usize = 200;

/// What the keys act on; the bars between the areas are stops of Tab, see [`tab_stops`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Area {
    Sidebar,
    Commits,
    /// The right side while it does not show the changes.
    Files,
    Wip(WipFocus),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Section {
    Local,
    Remotes,
    Tags,
    Stashes,
    Worktrees,
}

impl Section {
    /// In the order of the left list.
    const ALL: [Self; 5] = [
        Self::Local,
        Self::Worktrees,
        Self::Remotes,
        Self::Tags,
        Self::Stashes,
    ];
}

/// One row of the commit list.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum CommitRow {
    Working,
    Commit(String),
}

/// One row of the left list. A section and a remote are heads that fold.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum SideRow {
    Section(Section),
    Remote(String),
    Local(String),
    RemoteBranch(String),
    Tag(String),
    Worktree(PathBuf),
    Stash(String),
}

const REMOTE_KEY_PREFIX: &str = "remote:";
/// Remembered once the user has opened or shut "Remotes" themselves; until
/// then the group starts shut.
const REMOTES_SEEN_KEY: &str = "seen:remotes";

/// Whether the remembered folds say the user has chosen for "Remotes" already.
pub fn remotes_were_chosen(keys: &[String]) -> bool {
    keys.iter()
        .any(|key| key == REMOTES_SEEN_KEY || key == "remotes")
}

impl SideRow {
    /// How the app remembers a head that is shut; `None` for a row that is no head.
    pub fn fold_key(&self) -> Option<String> {
        let section = match self {
            Self::Section(Section::Local) => "local",
            Self::Section(Section::Remotes) => "remotes",
            Self::Section(Section::Tags) => "tags",
            Self::Section(Section::Stashes) => "stashes",
            Self::Section(Section::Worktrees) => "worktrees",
            Self::Remote(name) => return Some(format!("{REMOTE_KEY_PREFIX}{name}")),
            _ => return None,
        };
        Some(section.to_owned())
    }

    pub fn from_fold_key(key: &str) -> Option<Self> {
        if let Some(name) = key.strip_prefix(REMOTE_KEY_PREFIX) {
            return Some(Self::Remote(name.to_owned()));
        }
        Section::ALL
            .map(Self::Section)
            .into_iter()
            .find(|head| head.fold_key().as_deref() == Some(key))
    }

    const fn starts_open(&self) -> bool {
        !matches!(self, Self::Section(Section::Remotes))
    }
}

/// One remote with its branches, as the left list shows them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteGroup<'a> {
    pub name: &'a str,
    /// The index into [`RefsOverview::remote`] and the branch without `<remote>/`.
    pub branches: Vec<(usize, &'a str)>,
}

/// The remote branches grouped by the remote they come from, in the order the
/// remotes first appear.
pub fn remote_groups(overview: &RefsOverview) -> Vec<RemoteGroup<'_>> {
    let mut groups: Vec<RemoteGroup<'_>> = Vec::new();
    for (index, full) in overview.remote.iter().enumerate() {
        let (name, branch) = full.split_once('/').unwrap_or((full, full));
        match groups.iter_mut().find(|group| group.name == name) {
            Some(group) => group.branches.push((index, branch)),
            None => groups.push(RemoteGroup {
                name,
                branches: vec![(index, branch)],
            }),
        }
    }
    groups
}

/// One line of the sidebar; the indexes point into the [`RefsOverview`], the
/// remote header into [`remote_groups`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarItem {
    Header(Section),
    Local(usize),
    RemoteHeader(usize),
    Remote(usize),
    Tag(usize),
    Worktree(usize),
    Stash(usize),
}

/// What the right side of the Git tab is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Subject {
    /// The changes in the working copy against HEAD.
    Working,
    Commit(String),
    /// The changes from one commit to another, or to the working copy (`None`).
    Compare {
        from: String,
        to: Option<String>,
    },
    /// The changes of the stash with this commit, untracked files included.
    Stash(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Detail {
    pub subject: Subject,
    pub info: Option<CommitDetail>,
    pub files: Vec<ChangedFile>,
}

/// A line of the file list of the detail pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DetailRow {
    Folder {
        depth: usize,
        name: String,
    },
    File {
        depth: usize,
        name: String,
        index: usize,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct DiffState {
    pub subject: Subject,
    pub files: Vec<ChangedFile>,
    pub file: usize,
    pub diff: Option<FileDiff>,
    pub unified: bool,
    pub ignore_whitespace: bool,
    pub hunk: usize,
    /// The pictures of an image file that is binary; the diff then shows them.
    pub preview: Option<ImagePreview>,
}

impl DiffState {
    pub const fn new(subject: Subject, files: Vec<ChangedFile>, file: usize) -> Self {
        Self {
            subject,
            files,
            file,
            diff: None,
            unified: false,
            ignore_whitespace: false,
            hunk: 0,
            preview: None,
        }
    }
}

/// A blocking read in flight: a newer one stops the older and its answer is dropped.
#[derive(Debug, Default)]
pub struct Slot {
    generation: u64,
    stop: Option<Arc<AtomicBool>>,
}

impl Slot {
    pub fn begin(&mut self) -> (u64, Arc<AtomicBool>) {
        self.cancel();
        let stop = Arc::new(AtomicBool::new(false));
        self.stop = Some(Arc::clone(&stop));
        (self.generation, stop)
    }

    /// Stops the read and drops its answer, also where the work could not be stopped.
    pub fn cancel(&mut self) {
        self.generation += 1;
        if let Some(stop) = self.stop.take() {
            stop.store(true, Ordering::Relaxed);
        }
    }

    pub fn is_current(&self, generation: u64) -> bool {
        self.generation == generation
    }
}

#[derive(Debug, Default)]
pub struct Loads {
    pub refs: Slot,
    pub log: Slot,
    pub detail: Slot,
    pub diff: Slot,
    pub actions: Slot,
    pub containing: Slot,
    pub history: Slot,
    pub history_diff: Slot,
    pub blame: Slot,
}

impl Loads {
    pub fn cancel_all(&mut self) {
        for slot in [
            &mut self.refs,
            &mut self.log,
            &mut self.detail,
            &mut self.diff,
            &mut self.actions,
            &mut self.containing,
            &mut self.history,
            &mut self.history_diff,
            &mut self.blame,
        ] {
            slot.cancel();
        }
    }
}

#[derive(Debug)]
pub struct State {
    pub root: Option<PathBuf>,
    pub name: String,
    pub overview: Option<RefsOverview>,
    pub log: Option<Log>,
    /// The rows of the commit list for the keys, see [`Self::refresh_commit_stops`].
    pub commit_stops: Vec<Stop<CommitRow>>,
    pub limit: usize,
    /// The area that has the keys, or the bar.
    pub focus: TabStops<Area, Split>,
    /// The commit list with its filter. It also holds the one row menu of the tab, whichever
    /// list the row is in.
    pub commits: ListPage<CommitRow, Message>,
    pub sidebar: ListPage<SideRow, Message>,
    /// The paths of the detail pane, or of the diff that lists its files itself.
    pub files: ListPage<String, Message>,
    /// The bars between the commit columns.
    pub column_split: SplitState<CommitColumn>,
    /// The bars between the panes: the one being dragged and the one under the pointer.
    pub split: SplitState<Split>,
    /// The repository or branch picker that is open.
    pub picker: Option<Picker>,
    /// The user has opened or shut "Remotes" at least once.
    pub remotes_chosen: bool,
    /// The branches that contain the commit of the detail pane, with its id.
    pub containing: Option<(String, Vec<RefLabel>)>,
    /// The commit to go to as soon as the list has been read far enough.
    pub pending_jump: Option<String>,
    /// The id of the commit whose SHA was copied last, for the status line.
    pub copied_sha: Option<String>,
    /// The commit Space marked as the one to compare with.
    pub marked_commit: Option<String>,
    /// The row where a range of commits started; the range runs to the cursor.
    pub commit_anchor: Option<CommitRow>,
    pub tree_mode: bool,
    pub detail: Option<Detail>,
    pub diff: Option<DiffState>,
    /// The history of a file; a diff opened from it lies over it.
    pub history: Option<HistoryState>,
    /// The blame of a file; it lies over the diff and the history.
    pub blame: Option<BlameState>,
    /// Ready to show: why a read failed.
    pub problem: Option<String>,
    pub actions: Actions,
    /// What the interactive jobs of this tab call themselves when git asks for a login.
    pub job_token: JobToken,
    pub loads: Loads,
}

impl Default for State {
    fn default() -> Self {
        Self {
            root: None,
            name: String::new(),
            overview: None,
            log: None,
            commit_stops: Vec::new(),
            limit: 0,
            focus: TabStops::new(Area::Commits),
            commits: ListPage::new(COMMITS_ID, size::ROW),
            sidebar: ListPage::new(SIDEBAR_ID, size::ROW),
            files: ListPage::new(DETAIL_ID, size::ROW),
            column_split: SplitState::default(),
            split: SplitState::default(),
            picker: None,
            remotes_chosen: false,
            containing: None,
            pending_jump: None,
            copied_sha: None,
            marked_commit: None,
            commit_anchor: None,
            tree_mode: false,
            detail: None,
            diff: None,
            history: None,
            blame: None,
            problem: None,
            actions: Actions::default(),
            job_token: JobToken::default(),
            loads: Loads::default(),
        }
    }
}

impl State {
    /// Whether a job started now would run.
    pub const fn takes_a_job(&self) -> bool {
        let actions = &self.actions;
        actions.busy.is_none() && actions.unavailable.is_none() && self.root.is_some()
    }

    pub fn is_open(&self) -> bool {
        self.root.is_some()
    }

    pub fn close(&mut self) {
        self.stop();
        // A login question of a job of this tab would wait for an answer nobody can give.
        crate::credentials::cancel_job(self.job_token);
        // The counters go on: an answer for the closed repository must not fit a new read.
        let loads = std::mem::take(&mut self.loads);
        let closed = std::mem::replace(
            self,
            Self {
                loads,
                ..Self::default()
            },
        );
        // The lists keep the room they measured.
        self.commits = closed.commits;
        self.sidebar = closed.sidebar;
        self.files = closed.files;
        self.commits.start_over();
        self.sidebar.start_over();
        self.files.start_over();
    }

    /// Stops every read in flight, at quit.
    pub fn stop(&mut self) {
        self.loads.cancel_all();
    }

    /// Closes what lies over the commit list: the blame, the diff and the history.
    pub fn close_layers(&mut self) {
        self.blame = None;
        self.diff = None;
        self.history = None;
        self.loads.blame.cancel();
        self.loads.diff.cancel();
        self.loads.history.cancel();
        self.loads.history_diff.cancel();
    }

    /// Something lies over the commit list: its keys must not act on rows nobody sees.
    pub fn list_is_covered(&self) -> bool {
        self.blame.is_some() || self.diff.is_some() || self.history.is_some()
    }

    /// Covered, or the text of a conflict stands in the place of the list.
    pub fn list_is_hidden(&self) -> bool {
        self.list_is_covered() || self.actions.merge.is_some()
    }

    /// The diff lists its files itself: the detail pane is about something else.
    pub fn diff_has_own_list(&self) -> bool {
        self.diff.as_ref().is_some_and(|shown| {
            self.detail
                .as_ref()
                .is_none_or(|detail| detail.subject != shown.subject)
        })
    }

    /// The files the right side lists: those of the detail, or of a diff about something else.
    pub fn shown_files(&self) -> &[ChangedFile] {
        match &self.diff {
            Some(shown) if self.diff_has_own_list() => &shown.files,
            _ => self.files_in_detail(),
        }
    }

    /// What has the keys.
    pub fn mode(&self) -> KeyMode {
        match &self.actions.dialog {
            Some(dialog) if dialog.is_question() => KeyMode::Question,
            Some(Dialog::Cleanup(_)) => KeyMode::List,
            Some(_) => KeyMode::Text,
            None if self.actions.new_branch.is_some() => KeyMode::Text,
            None => self.commits.mode(),
        }
    }

    /// The branch that is checked out; `None` also while HEAD is detached.
    pub fn current_branch(&self) -> Option<&BranchInfo> {
        let mut local = self.overview.as_ref()?.local.iter();
        local.find(|branch| branch.is_current)
    }

    pub fn has_keys(&self, area: Area) -> bool {
        self.focus.has_keys(area, &tab_stops(self))
    }

    /// What the keys of the tab need to know.
    pub fn key_context(&self) -> crate::keys::KeyContext {
        let stops = tab_stops(self);
        let area = self
            .focus
            .bar(&stops)
            .is_none()
            .then(|| self.focus.area(&stops));
        let wip = match area {
            Some(Area::Wip(focus)) => Some(focus),
            _ => None,
        };
        // The diff of a local change is open and the commit box does not have the keys.
        let in_wip_diff = self.changes_shown()
            && matches!(wip, None | Some(WipFocus::Unstaged | WipFocus::Staged))
            && self.actions.local.as_ref().is_some_and(|it| it.diff_open);
        crate::keys::KeyContext {
            mode: self.mode(),
            area,
            in_diff: self.blame.is_none() && (self.diff.is_some() || in_wip_diff),
            list_hidden: self.list_is_hidden(),
            picker_open: self.picker.is_some(),
            sync_menu_open: self.actions.sync_menu.is_some(),
            cleanup_open: matches!(self.actions.dialog, Some(Dialog::Cleanup(_))),
            commit_field: wip.is_some_and(WipFocus::is_field),
        }
    }

    pub fn sidebar_items(&self) -> Vec<SidebarItem> {
        let Some(overview) = &self.overview else {
            return Vec::new();
        };
        let mut items = Vec::new();
        for section in Section::ALL {
            items.push(SidebarItem::Header(section));
            if !self.is_head_open(&SideRow::Section(section)) {
                continue;
            }
            match section {
                Section::Local => {
                    items.extend((0..overview.local.len()).map(SidebarItem::Local));
                }
                Section::Worktrees => {
                    items.extend((0..overview.worktrees.len()).map(SidebarItem::Worktree));
                }
                Section::Remotes => {
                    for (position, group) in remote_groups(overview).iter().enumerate() {
                        items.push(SidebarItem::RemoteHeader(position));
                        if self.is_head_open(&SideRow::Remote(group.name.to_owned())) {
                            let branches = group.branches.iter();
                            items.extend(branches.map(|(index, _)| SidebarItem::Remote(*index)));
                        }
                    }
                }
                Section::Tags => items.extend((0..overview.tags.len()).map(SidebarItem::Tag)),
                Section::Stashes => {
                    items.extend((0..self.actions.stashes.len()).map(SidebarItem::Stash));
                }
            }
        }
        items
    }

    pub fn is_head_open(&self, head: &SideRow) -> bool {
        self.sidebar.list().is_open(head, head.starts_open())
    }

    pub fn set_head_open(&mut self, head: SideRow, open: bool) {
        let starts_open = head.starts_open();
        self.sidebar.list_mut().set_open(head, starts_open, open);
    }

    /// The row an item of the left list is for the keys.
    pub fn side_row(&self, item: SidebarItem) -> Option<SideRow> {
        let overview = self.overview.as_ref()?;
        Some(match item {
            SidebarItem::Header(section) => SideRow::Section(section),
            SidebarItem::Local(at) => SideRow::Local(overview.local.get(at)?.name.clone()),
            SidebarItem::RemoteHeader(at) => {
                SideRow::Remote(remote_groups(overview).get(at)?.name.to_owned())
            }
            SidebarItem::Remote(at) => SideRow::RemoteBranch(overview.remote.get(at)?.clone()),
            SidebarItem::Tag(at) => SideRow::Tag(overview.tags.get(at)?.clone()),
            SidebarItem::Worktree(at) => {
                SideRow::Worktree(overview.worktrees.get(at)?.path.clone())
            }
            SidebarItem::Stash(at) => SideRow::Stash(self.actions.stash_ids.get(at)?.clone()),
        })
    }

    pub fn side_stop(&self, row: SideRow) -> Stop<SideRow> {
        match row {
            SideRow::Section(_) => {
                let open = self.is_head_open(&row);
                Stop::head(row, 0, open)
            }
            SideRow::Remote(_) => {
                let open = self.is_head_open(&row);
                Stop::head(row, 1, open)
            }
            SideRow::Local(_) => Stop::row(row, 1, Some(false)),
            SideRow::RemoteBranch(_) => Stop::row(row, 2, None),
            SideRow::Tag(_) | SideRow::Worktree(_) | SideRow::Stash(_) => Stop::row(row, 1, None),
        }
    }

    pub fn sidebar_stops(&self) -> Vec<Stop<SideRow>> {
        self.sidebar_items()
            .into_iter()
            .filter_map(|item| self.side_row(item))
            .map(|row| self.side_stop(row))
            .collect()
    }

    /// Builds the stops anew only when the rows changed: the row of the working copy changes
    /// their number, and a log that was read empties them.
    pub fn refresh_commit_stops(&mut self) {
        if self.commit_stops.len() == self.row_count() {
            return;
        }
        let working = self.has_working_row().then_some(CommitRow::Working);
        let commits = self.log.iter().flat_map(|log| &log.commits);
        self.commit_stops = working
            .into_iter()
            .chain(commits.map(|commit| CommitRow::Commit(commit.id.clone())))
            .map(|row| Stop::row(row, 0, None))
            .collect();
    }

    pub fn file_stops(&self) -> Vec<Stop<String>> {
        self.shown_files()
            .iter()
            .map(|file| Stop::row(file.path.clone(), 0, None))
            .collect()
    }

    /// The shut groups as the app remembers them, in a fixed order.
    pub fn folded_keys(&self) -> Vec<String> {
        let remotes = self.overview.iter().flat_map(remote_groups);
        let mut keys: Vec<String> = Section::ALL
            .into_iter()
            .map(SideRow::Section)
            .chain(remotes.map(|group| SideRow::Remote(group.name.to_owned())))
            .filter(|head| !self.is_head_open(head))
            .filter_map(|head| head.fold_key())
            .collect();
        if self.remotes_chosen {
            keys.push(REMOTES_SEEN_KEY.to_owned());
        }
        keys.sort();
        keys
    }

    pub fn section_count(&self, section: Section) -> usize {
        let Some(overview) = &self.overview else {
            return 0;
        };
        match section {
            Section::Local => overview.local.len(),
            Section::Remotes => overview.remote.len(),
            Section::Tags => overview.tags.len(),
            Section::Stashes => overview.stashes.max(self.actions.stashes.len()),
            Section::Worktrees => overview.worktrees.len(),
        }
    }

    /// How many files are changed: the lists the pane shows when there are
    /// any, else what the overview of the worktree counted.
    pub fn local_change_count(&self) -> usize {
        match &self.actions.local {
            Some(local) => local.unstaged.len() + local.staged.len(),
            None => self.current_worktree().map_or(0, |worktree| worktree.wip),
        }
    }

    /// The worktree whose folder this tab was opened on.
    pub fn current_worktree(&self) -> Option<&WorktreeInfo> {
        self.overview
            .as_ref()?
            .worktrees
            .iter()
            .find(|worktree| worktree.is_current)
    }

    /// The commit columns as drawn: a dragged one at its width so far, the rest as remembered.
    pub fn columns_in_view(
        &self,
        remembered: CommitColumns,
        pane_of: impl Fn(CommitColumn) -> Pane,
    ) -> CommitColumns {
        let width = |column: CommitColumn| {
            if self.column_split.is_dragged(column) {
                self.column_split.size_of(column, pane_of(column)).round() as u16
            } else {
                remembered.of(column)
            }
        };
        CommitColumns {
            author: width(CommitColumn::Author),
            date: width(CommitColumn::Date),
            sha: width(CommitColumn::Sha),
        }
    }

    /// The first row of the list stands for the changes of the working copy:
    /// with the actions on, the files the last read of git found; else the
    /// count of the overview.
    pub fn has_working_row(&self) -> bool {
        match &self.actions.local {
            Some(local) => !local.unstaged.is_empty() || !local.staged.is_empty(),
            None => self
                .current_worktree()
                .is_some_and(|worktree| worktree.wip > 0),
        }
    }

    /// The cursor of the list is on the working copy row.
    pub fn working_row_chosen(&self) -> bool {
        self.has_working_row() && !matches!(self.commits.list().key(), Some(CommitRow::Commit(_)))
    }

    /// The right side shows the staging of the local changes: the row of the
    /// working copy is the chosen one, git can write and no diff, no history of a
    /// file and no conflict of a merge took its place.
    pub fn changes_shown(&self) -> bool {
        self.actions.local.is_some()
            && self.actions.merge.is_none()
            && self.working_row_chosen()
            && self.diff.is_none()
            && self.history.is_none()
            && !crate::range_select::is_active(self)
    }

    /// The place of a row in the commit list; `None` once it is gone.
    pub fn place_of(&self, row: &CommitRow) -> Option<usize> {
        match row {
            CommitRow::Working => self.has_working_row().then_some(0),
            CommitRow::Commit(sha) => self.row_of_commit(sha),
        }
    }

    /// The place of the cursor in the commit list.
    pub fn commit_place(&self) -> usize {
        let cursor = self.commits.list().key();
        cursor.and_then(|row| self.place_of(row)).unwrap_or(0)
    }

    pub fn row_at(&self, place: usize) -> Option<CommitRow> {
        if place == 0 && self.has_working_row() {
            return Some(CommitRow::Working);
        }
        let commit = self.commit_at(place)?;
        Some(CommitRow::Commit(commit.id.clone()))
    }

    /// The commit under the cursor; `None` on the working copy row.
    pub fn commit_under_cursor(&self) -> Option<&LogCommit> {
        self.commit_at(self.commit_place())
    }

    /// The place of the cursor in [`Self::shown_files`].
    pub fn file_place(&self) -> usize {
        let cursor = self.files.list().key();
        cursor
            .and_then(|path| self.place_of_file(path))
            .unwrap_or(0)
    }

    pub fn place_of_file(&self, path: &str) -> Option<usize> {
        self.shown_files().iter().position(|file| file.path == path)
    }

    pub fn row_count(&self) -> usize {
        usize::from(self.has_working_row()) + self.log.as_ref().map_or(0, |log| log.commits.len())
    }

    /// The commit of a row of the list; `None` for the working copy row.
    pub fn commit_at(&self, row: usize) -> Option<&LogCommit> {
        let index = row.checked_sub(usize::from(self.has_working_row()))?;
        self.log.as_ref()?.commits.get(index)
    }

    /// The row of the list that shows the commit, the working copy row counted.
    pub fn row_of_commit(&self, sha: &str) -> Option<usize> {
        let index = self
            .log
            .as_ref()?
            .commits
            .iter()
            .position(|commit| commit.id == sha)?;
        Some(index + usize::from(self.has_working_row()))
    }

    /// Closes the diff of a stash that was applied and dropped, or dropped.
    pub fn close_diff_if_stash_gone(&mut self) {
        let gone = matches!(
            self.diff.as_ref().map(|shown| &shown.subject),
            Some(Subject::Stash(id)) if !self.actions.stash_ids.contains(id)
        );
        if gone {
            self.diff = None;
            self.loads.diff.cancel();
        }
    }

    /// Closes the open menu when what it was opened on is gone.
    pub fn close_menu_if_stale(&mut self) {
        let Some(target) = &self.actions.menu else {
            return;
        };
        let overview = self.overview.as_ref();
        let is_there = match target {
            MenuTarget::Commit(sha) => self.row_of_commit(sha).is_some(),
            MenuTarget::Stash(id) => self.actions.stash_ids.contains(id),
            MenuTarget::Conflict(path) => self
                .actions
                .merge
                .as_ref()
                .is_some_and(|merge| merge.conflicts.iter().any(|it| it.path == *path)),
            MenuTarget::File { path, .. } => file_views::is_listed(self, path),
            MenuTarget::LocalBranch(name) => {
                overview.is_some_and(|it| it.local.iter().any(|branch| branch.name == *name))
            }
            MenuTarget::RemoteBranch(name) => overview.is_some_and(|it| it.remote.contains(name)),
            MenuTarget::Worktree(path) => {
                overview.is_some_and(|it| it.worktrees.iter().any(|tree| tree.path == *path))
            }
        };
        if !is_there {
            self.close_menu();
        }
    }

    pub fn close_menu(&mut self) {
        self.actions.menu = None;
        drop(self.commits.show_menu(Vec::new()));
    }

    pub fn subject_at(&self, place: usize) -> Option<Subject> {
        Some(match self.row_at(place)? {
            CommitRow::Working => Subject::Working,
            CommitRow::Commit(sha) => Subject::Commit(sha),
        })
    }

    pub fn files_in_detail(&self) -> &[ChangedFile] {
        self.detail
            .as_ref()
            .map_or(&[], |detail| detail.files.as_slice())
    }

    /// The file list of the detail pane: every path, or a tree of folders.
    pub fn detail_rows(&self) -> Vec<DetailRow> {
        let files = self.files_in_detail();
        if !self.tree_mode {
            return files
                .iter()
                .enumerate()
                .map(|(index, file)| DetailRow::File {
                    depth: 0,
                    name: file.path.clone(),
                    index,
                })
                .collect();
        }
        let mut rows = Vec::new();
        let mut open: Vec<&str> = Vec::new();
        for (index, file) in files.iter().enumerate() {
            let parts: Vec<&str> = file.path.split('/').collect();
            let (name, folders) = match parts.split_last() {
                Some((name, folders)) => (*name, folders),
                None => continue,
            };
            let shared = open
                .iter()
                .zip(folders)
                .take_while(|(left, right)| left == right)
                .count();
            open.truncate(shared);
            for (depth, folder) in folders.iter().enumerate().skip(shared) {
                rows.push(DetailRow::Folder {
                    depth,
                    name: (*folder).to_owned(),
                });
                open.push(*folder);
            }
            rows.push(DetailRow::File {
                depth: folders.len(),
                name: name.to_owned(),
                index,
            });
        }
        rows
    }
}

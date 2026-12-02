use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::SystemTime;

use ncrs_space::decide::DecideKind;
use ncrs_space::{Entry, Group, LoggedRun, MeasureProgress, RunLog, Scan, UnknownUse};

use crate::confirm::{ConfirmKind, ConfirmState, RunPlan};
use crate::decide::DecideState;
use crate::message::DecideTarget;
use crate::rows::{
    matches_filter, rows_of, DisplayRow, Item, RowKind, GROUP_ORDER, MIN_SMALL_ROWS,
    SMALL_ROW_BYTES,
};

/// A measure that runs: the flag stops it, `progress` is how far it has come.
#[derive(Debug, Clone)]
pub struct Measuring {
    pub run: u64,
    pub stop: Arc<AtomicBool>,
    pub progress: MeasureProgress,
    /// When the measure began, for the time left.
    pub started: SystemTime,
    /// The folders measured so far, shown in the list before the measure ends.
    pub found: Vec<Entry>,
    /// The finished measure the list showed when this one began; its rows stay until replaced.
    pub before: Option<Arc<Scan>>,
}

/// A delete run that goes on.
#[derive(Debug, Clone)]
pub struct Running {
    pub run: u64,
    pub stop: Arc<AtomicBool>,
    pub plan: RunPlan,
    pub kind: ConfirmKind,
    pub done: usize,
    pub total: usize,
    pub free_before: u64,
}

/// The merged worktrees listed before the rest folds into one row.
pub const WORKTREES_SHOWN: usize = 4;

/// How the last run ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultState {
    pub log: Arc<RunLog>,
    pub kind: ConfirmKind,
    pub unknown: UnknownUse,
    pub free_before: u64,
    pub free_after: Option<u64>,
    /// This run as the log file has it, with the time of every row, once read.
    pub log_run: Option<LoggedRun>,
}

impl ResultState {
    pub fn freed(&self) -> u64 {
        self.log.freed_bytes()
    }

    pub fn deleted(&self) -> usize {
        self.log
            .rows
            .iter()
            .filter(|row| row.outcome.is_ok())
            .count()
    }

    pub fn skipped(&self) -> usize {
        self.log
            .rows
            .iter()
            .filter(|row| row.outcome.is_err())
            .count()
    }

    /// What the run did to the folder at `path`.
    pub fn logged(&self, path: &Path) -> Option<&ncrs_space::LogRow> {
        self.log.rows.iter().find(|row| row.path == path)
    }

    /// What the run did to a row: what its folders freed together, or the first skip among
    /// them; none when the run did not reach it.
    pub fn outcome_of(&self, row: &DisplayRow) -> Option<Result<u64, &ncrs_space::Skip>> {
        let mut freed: Option<u64> = None;
        for path in &row.members {
            match self.logged(path).map(|logged| &logged.outcome) {
                Some(Err(skip)) => return Some(Err(skip)),
                Some(Ok(bytes)) => freed = Some(freed.unwrap_or(0).saturating_add(*bytes)),
                None => {}
            }
        }
        freed.map(Ok)
    }

    pub fn is_row_deleted(&self, row: &DisplayRow) -> bool {
        matches!(self.outcome_of(row), Some(Ok(_)))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CursorKey {
    Head(Group),
    Small(Group),
    Row(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuState {
    pub path: PathBuf,
    pub cursor: usize,
}

#[derive(Debug, Default)]
pub struct State {
    pub scan: Option<Arc<Scan>>,
    pub rows: Vec<DisplayRow>,
    pub scan_run: u64,
    pub run_id: u64,
    pub measuring: Option<Measuring>,
    pub folded: HashSet<Group>,
    pub unticked: HashSet<PathBuf>,
    pub cursor: Option<CursorKey>,
    pub filter: String,
    pub filter_focused: bool,
    pub menu: Option<MenuState>,
    pub confirm: Option<ConfirmState>,
    pub running: Option<Running>,
    pub result: Option<ResultState>,
    pub failure: Option<String>,
    pub list_scroll: f32,
    pub decide: Option<DecideState>,
    pub show_rules: bool,
    /// All merged worktrees are listed, not only the first ones.
    pub worktrees_expanded: bool,
    /// The folders of the merged Rust-build row are listed under it.
    pub builds_expanded: bool,
    /// The groups whose small rows are listed, not one line.
    pub small_open: HashSet<Group>,
    /// The log panel under the result is folded to its title line.
    pub log_folded: bool,
    /// A measure that ended while the result was up: the rows follow when it closes, so
    /// the deleted ones stay in the list as the run left them.
    pub pending_scan: Option<Arc<Scan>>,
    /// A folder to open in the decide pane as soon as the running measure ends.
    pub pending_decide: Option<DecideTarget>,
}

impl State {
    pub fn scan(&self) -> Option<&Arc<Scan>> {
        self.scan.as_ref()
    }

    /// The drive as it is now: after a run the newer measure, else the one of the list.
    /// Drive line, chips, status bar and result banner all read this one place.
    pub fn volume_now(&self) -> Option<ncrs_space::VolumeSpace> {
        let scan = self.pending_scan.as_ref().or(self.scan.as_ref())?;
        let mut volume = scan.volume;
        if self.pending_scan.is_none() {
            if let Some(free) = self.result.as_ref().and_then(|result| result.free_after) {
                volume.available = free;
            }
        }
        Some(volume)
    }

    /// The number of the measure that runs or ran last; its answers carry it.
    pub const fn scan_run(&self) -> u64 {
        self.scan_run
    }

    /// The number of the delete run that runs or ran last.
    pub const fn run_id(&self) -> u64 {
        self.run_id
    }

    pub const fn measuring(&self) -> Option<&Measuring> {
        self.measuring.as_ref()
    }

    pub const fn is_measuring(&self) -> bool {
        self.measuring.is_some()
    }

    pub const fn confirm(&self) -> Option<&ConfirmState> {
        self.confirm.as_ref()
    }

    pub const fn running(&self) -> Option<&Running> {
        self.running.as_ref()
    }

    pub const fn result(&self) -> Option<&ResultState> {
        self.result.as_ref()
    }

    /// How many rows of the group the list shows: the merged worktrees fold after the first
    /// ones until the user opens them, or filters.
    pub fn row_limit(&self, group: Group) -> usize {
        if group == Group::Worktrees && !self.worktrees_expanded && self.filter.is_empty() {
            WORKTREES_SHOWN
        } else {
            usize::MAX
        }
    }

    /// The newer measure that waits for the result to close.
    pub fn pending_scan(&self) -> Option<&Scan> {
        self.pending_scan.as_deref()
    }

    pub const fn show_rules(&self) -> bool {
        self.show_rules
    }

    pub const fn decide(&self) -> Option<&DecideState> {
        self.decide.as_ref()
    }

    pub fn failure(&self) -> Option<&str> {
        self.failure.as_deref()
    }

    pub fn filter(&self) -> &str {
        &self.filter
    }

    pub const fn filter_focused(&self) -> bool {
        self.filter_focused
    }

    pub const fn menu_open(&self) -> bool {
        self.menu.is_some()
    }

    pub fn menu_path(&self) -> Option<&Path> {
        self.menu.as_ref().map(|menu| menu.path.as_path())
    }

    pub fn menu_cursor(&self) -> usize {
        self.menu.as_ref().map_or(0, |menu| menu.cursor)
    }

    pub fn rows(&self) -> &[DisplayRow] {
        &self.rows
    }

    pub fn is_folded(&self, group: Group) -> bool {
        self.folded.contains(&group)
    }

    /// Whether the row is in the next delete: a deletable row is, unless it was unticked.
    pub fn is_ticked(&self, row: &DisplayRow) -> bool {
        row.is_deletable() && !self.unticked.contains(&row.path)
    }

    /// The stops of the keyboard: the heads of the groups with rows, and the rows of the open
    /// groups that the filter lets through.
    pub fn items(&self) -> Vec<Item> {
        let mut items = Vec::new();
        for group in GROUP_ORDER {
            let (big, small) = self.split_small(group);
            if big.is_empty() && small.is_empty() {
                continue;
            }
            items.push(Item::Head(group));
            let listed_apart = self.result.is_some() && group == Group::Worktrees;
            if !self.is_folded(group) && !listed_apart {
                items.extend(big.into_iter().take(self.row_limit(group)).map(Item::Row));
                if !small.is_empty() {
                    items.push(Item::Small(group));
                    if self.small_open.contains(&group) {
                        items.extend(small.into_iter().map(Item::Row));
                    }
                }
            }
        }
        items
    }

    /// The places of the rows of a group that the filter lets through: the ones listed one by
    /// one, and the small ones the group folds into a line. Nothing folds in a result or while
    /// the filter is in use.
    pub fn split_small(&self, group: Group) -> (Vec<usize>, Vec<usize>) {
        let places: Vec<usize> = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| row.group == group && matches_filter(row, &self.filter))
            .map(|(place, _)| place)
            .collect();
        if self.result.is_some() || !self.filter.trim().is_empty() {
            return (places, Vec::new());
        }
        let (small, big): (Vec<usize>, Vec<usize>) = places.iter().copied().partition(|place| {
            self.rows
                .get(*place)
                .is_some_and(|row| row.bytes < SMALL_ROW_BYTES)
        });
        if small.len() < MIN_SMALL_ROWS {
            (places, Vec::new())
        } else {
            (big, small)
        }
    }

    /// The small rows of the group as rows, in list order.
    pub fn small_rows(&self, group: Group) -> Vec<&DisplayRow> {
        self.split_small(group)
            .1
            .into_iter()
            .filter_map(|place| self.rows.get(place))
            .collect()
    }

    /// How many of the small rows of the group can be ticked, and how many are.
    pub fn small_ticks(&self, group: Group) -> (usize, usize) {
        let rows = self.small_rows(group);
        let tickable = rows.iter().filter(|row| row.is_deletable()).count();
        let ticked = rows.iter().filter(|row| self.is_ticked(row)).count();
        (ticked, tickable)
    }

    /// What the next delete takes: the ticked safe rows and merged worktrees not yet deleted.
    pub fn chosen_bytes(&self) -> u64 {
        self.open_ticked_bytes(Group::Safe)
            .saturating_add(self.open_ticked_bytes(Group::Worktrees))
    }

    pub fn chosen_count(&self) -> usize {
        self.open_ticked_count(Group::Safe) + self.open_ticked_count(Group::Worktrees)
    }

    pub fn cursor_index(&self) -> Option<usize> {
        let key = self.cursor.as_ref()?;
        self.items()
            .iter()
            .position(|item| self.key_of(*item) == *key)
    }

    pub fn cursor_item(&self) -> Option<Item> {
        self.items().get(self.cursor_index()?).copied()
    }

    /// The row under the cursor; none while the cursor is on a head.
    pub fn cursor_row(&self) -> Option<&DisplayRow> {
        match self.cursor_item()? {
            Item::Row(place) => self.rows.get(place),
            Item::Head(_) | Item::Small(_) => None,
        }
    }

    pub fn cursor_path(&self) -> Option<&Path> {
        self.cursor_row().map(|row| row.path.as_path())
    }

    pub(crate) fn key_of(&self, item: Item) -> CursorKey {
        match item {
            Item::Head(group) => CursorKey::Head(group),
            Item::Small(group) => CursorKey::Small(group),
            Item::Row(place) => self
                .rows
                .get(place)
                .map_or(CursorKey::Head(Group::Safe), |row| {
                    CursorKey::Row(row.path.clone())
                }),
        }
    }

    pub(crate) fn set_cursor_index(&mut self, index: usize) {
        let items = self.items();
        if let Some(item) = items.get(index.min(items.len().saturating_sub(1))) {
            self.cursor = Some(self.key_of(*item));
        }
    }

    pub(crate) fn row_by_path(&self, path: &Path) -> Option<&DisplayRow> {
        self.rows.iter().find(|row| row.path == path)
    }

    pub fn group_rows(&self, group: Group) -> impl Iterator<Item = &DisplayRow> {
        self.rows.iter().filter(move |row| row.group == group)
    }

    /// The decide folders the Hermes pane offers a button for after a run: Downloads first,
    /// then the session logs, each only when it is in the scan and can go to the trash.
    pub fn offered_targets(&self) -> Vec<DecideTarget> {
        let has = |wanted: DecideTarget| {
            self.group_rows(Group::Decide).any(|row| {
                row.can_trash()
                    && match wanted {
                        DecideTarget::Downloads => row.kind == RowKind::Downloads,
                        DecideTarget::SessionLogs => {
                            row.kind == RowKind::Place(DecideKind::SessionLogs)
                        }
                    }
            })
        };
        [DecideTarget::Downloads, DecideTarget::SessionLogs]
            .into_iter()
            .filter(|target| has(*target))
            .collect()
    }

    pub fn group_bytes(&self, group: Group) -> u64 {
        self.group_rows(group)
            .fold(0, |sum, row| sum.saturating_add(row.bytes))
    }

    pub fn ticked_rows(&self, group: Group) -> impl Iterator<Item = &DisplayRow> {
        self.group_rows(group).filter(|row| self.is_ticked(row))
    }

    pub fn ticked_bytes(&self, group: Group) -> u64 {
        self.ticked_rows(group)
            .fold(0, |sum, row| sum.saturating_add(row.bytes))
    }

    pub fn ticked_count(&self, group: Group) -> usize {
        self.ticked_rows(group).count()
    }

    /// Whether the last run already deleted the row.
    pub fn is_done(&self, row: &DisplayRow) -> bool {
        self.result
            .as_ref()
            .is_some_and(|result| result.is_row_deleted(row))
    }

    /// The ticked rows of the group that the last run did not delete already.
    pub fn open_ticked_rows(&self, group: Group) -> impl Iterator<Item = &DisplayRow> {
        self.ticked_rows(group).filter(|row| !self.is_done(row))
    }

    pub fn open_ticked_bytes(&self, group: Group) -> u64 {
        self.open_ticked_rows(group)
            .fold(0, |sum, row| sum.saturating_add(row.bytes))
    }

    /// What would be free after the next delete: the same rows the head counts and the button takes.
    pub fn free_after_chosen(&self) -> Option<u64> {
        let volume = self.volume_now()?;
        Some(
            volume
                .available
                .min(volume.total)
                .saturating_add(self.chosen_bytes()),
        )
    }

    pub fn open_ticked_count(&self, group: Group) -> usize {
        self.open_ticked_rows(group).count()
    }

    /// What the last run freed out of the rows of the group.
    pub fn freed_in(&self, group: Group) -> u64 {
        let Some(result) = &self.result else {
            return 0;
        };
        self.group_rows(group)
            .flat_map(|row| row.members.iter())
            .filter_map(|path| result.logged(path)?.outcome.as_ref().ok().copied())
            .fold(0, u64::saturating_add)
    }

    /// Takes the measure the result held back.
    pub(crate) fn settle_result(&mut self, home: &Path, store_build: bool) {
        self.result = None;
        if let Some(scan) = self.pending_scan.take() {
            self.take_scan(scan, home, store_build);
        }
    }

    /// Replaces the scan, keeping the unticks of rows that are still there.
    pub(crate) fn take_scan(&mut self, scan: Arc<Scan>, home: &Path, store_build: bool) {
        if self.result.is_some() {
            self.pending_scan = Some(scan);
            return;
        }
        self.rows = rows_of(&scan, home, store_build);
        self.scan = Some(scan);
        let rows = &self.rows;
        self.unticked
            .retain(|path| rows.iter().any(|row| &row.path == path));
        if self.cursor_index().is_none() {
            let items = self.items();
            let first = items
                .iter()
                .find(|item| matches!(item, Item::Row(_)))
                .or_else(|| items.first());
            self.cursor = first.map(|item| self.key_of(*item));
        }
    }

    /// The list while a measure runs: what it has found, over the rows of the measure before.
    pub(crate) fn show_found(&mut self, home: &Path, store_build: bool) {
        let Some(measuring) = &self.measuring else {
            return;
        };
        let mut entries = measuring.found.clone();
        let before = measuring.before.as_deref();
        if let Some(earlier) = before {
            entries.extend(
                earlier
                    .entries
                    .iter()
                    .filter(|old| !measuring.found.iter().any(|found| found.path == old.path))
                    .cloned(),
            );
        }
        entries.sort_by_key(|entry| std::cmp::Reverse(entry.size.bytes));
        let partial = Scan {
            volume: before.map_or(
                ncrs_space::VolumeSpace {
                    total: 0,
                    available: 0,
                },
                |earlier| earlier.volume,
            ),
            volume_name: before
                .map(|earlier| earlier.volume_name.clone())
                .unwrap_or_default(),
            worktree_roots: before
                .map(|earlier| earlier.worktree_roots.clone())
                .unwrap_or_default(),
            entries,
            partial: true,
            processes_known: before.is_none_or(|earlier| earlier.processes_known),
            measured_at: before.map_or(std::time::SystemTime::UNIX_EPOCH, |earlier| {
                earlier.measured_at
            }),
            took: std::time::Duration::ZERO,
        };
        self.take_scan(Arc::new(partial), home, store_build);
    }

    /// A measure that ended without a result: the list goes back to the rows of the one before.
    pub(crate) fn show_before(
        &mut self,
        before: Option<Arc<Scan>>,
        home: &Path,
        store_build: bool,
    ) {
        match before {
            Some(scan) => self.take_scan(scan, home, store_build),
            None => {
                self.scan = None;
                self.rows.clear();
            }
        }
    }

    /// Raises every stop flag: the measure and the run end at their next check.
    pub fn stop_all(&self) {
        if let Some(measuring) = &self.measuring {
            measuring.stop.store(true, Ordering::Relaxed);
        }
        if let Some(running) = &self.running {
            running.stop.store(true, Ordering::Relaxed);
        }
    }
}

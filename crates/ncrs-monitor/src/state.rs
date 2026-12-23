use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::Point;
use ncrs_config::system_monitor::{RecordHistory, SystemSettings};
use ncrs_ui_kit::list_window::ListWindow;
use ncrs_ui_kit::splitter::SplitState;

use crate::kill::{KillFailure, KillTarget};
use crate::panes::Split;
use crate::recorder::{Pace, Recorder};
use crate::sampler::SystemDrives;
use crate::snapshot::{DriveRow, NetworkRow, Snapshot, TaskRow};
use crate::tasks::{order_groups, order_tasks, Group, TaskColumn};

/// The kill is not offered in the App Sandbox build.
pub const KILL_OFFERED: bool = cfg!(not(feature = "sandbox"));

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuEntry {
    Kill,
    CopyCommandLine,
    GoToFolder,
}

#[derive(Debug, Clone)]
pub struct Menu {
    /// The task of the row when the menu opened: what its entries act on,
    /// however the list moves meanwhile.
    pub task: TaskRow,
    pub origin: Point,
    pub selected: usize,
}

#[derive(Debug, Clone)]
pub struct KillDialog {
    pub target: KillTarget,
    /// The button Enter presses: `0` cancels, `1` kills.
    pub focus: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    Kill { name: String, failure: KillFailure },
    Measure(String),
}

/// What the drive rows take from the Platz settings and the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpaceFacts {
    /// A drive is drawn as full from this used share on.
    pub warn_from_percent: u8,
    /// The drive that holds it offers "Free up space…".
    pub home: Option<PathBuf>,
    /// The chord that opens the Platz tab, as shown on the button; empty when unbound.
    pub key: String,
}

impl Default for SpaceFacts {
    fn default() -> Self {
        Self {
            warn_from_percent: ncrs_config::space::DEFAULT_WARN_FROM_PERCENT,
            home: None,
            key: String::new(),
        }
    }
}

#[derive(Debug)]
pub struct State {
    pub space: SpaceFacts,
    pub settings: SystemSettings,
    pub open: bool,
    /// None in tests and pictures, which never start a thread.
    pub recorder: Option<Recorder>,
    /// The last round of the recorder the page has taken over.
    pub seen_round: u64,
    /// The recorder's round when the page opened, until the first complete
    /// measurement has arrived.
    pub awaiting_since: Option<u64>,
    pub snapshot: Option<Snapshot>,
    pub drive_rows: Option<Vec<DriveRow>>,
    pub column: TaskColumn,
    pub filter: String,
    pub filter_focused: bool,
    /// Positions in the snapshot's tasks, in the order shown.
    pub order: Vec<usize>,
    /// The row the cursor is on. A measurement moves it with the task it was
    /// on (`follow_pid`), so a task never lands under it by chance.
    pub cursor_index: usize,
    /// When a key last moved the cursor: a refresh waits for the keys to stop.
    pub last_navigation: Option<Instant>,
    /// Tasks of one program are shown as one row. Only the page keeps this,
    /// the settings do not.
    pub grouped: bool,
    /// The rows when grouped, in the order shown; `order` then holds the
    /// smallest pid of each.
    pub groups: Vec<Group>,
    pub window: ListWindow,
    pub command_offset: usize,
    pub menu: Option<Menu>,
    pub kill_dialog: Option<KillDialog>,
    pub failure: Option<Failure>,
    pub notice: Option<String>,
    /// The drive under the cursor while the drive list has it.
    pub drive_focus: Option<usize>,
    /// The handle that has the keys (reached with Tab).
    pub bar_focus: Option<Split>,
    pub split: SplitState<Split>,
}

impl Default for State {
    fn default() -> Self {
        let settings = SystemSettings::default();
        Self {
            space: SpaceFacts::default(),
            column: TaskColumn::from_setting(settings.sort),
            settings,
            open: false,
            recorder: None,
            seen_round: 0,
            awaiting_since: None,
            snapshot: None,
            drive_rows: None,
            filter: String::new(),
            filter_focused: false,
            order: Vec::new(),
            cursor_index: 0,
            last_navigation: None,
            grouped: false,
            groups: Vec::new(),
            window: ListWindow::default(),
            command_offset: 0,
            menu: None,
            kill_dialog: None,
            failure: None,
            notice: None,
            drive_focus: None,
            bar_focus: None,
            split: SplitState::default(),
        }
    }
}

impl State {
    /// Measures on a thread of its own from here on. Only the running app
    /// does this; tests and pictures give the page its values themselves.
    pub fn start_recorder(&mut self) {
        if self.recorder.is_some() {
            return;
        }
        match Recorder::spawn(Arc::new(SystemDrives::default())) {
            Ok(recorder) => self.recorder = Some(recorder),
            Err(err) => self.failure = Some(Failure::Measure(err.to_string())),
        }
        self.pace_recorder();
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn settings(&self) -> &SystemSettings {
        &self.settings
    }

    /// Takes over what the config says.
    pub fn set_settings(&mut self, settings: SystemSettings) {
        self.settings = settings;
        self.pace_recorder();
        self.forget_if_idle();
    }

    pub fn snapshot(&self) -> Option<&Snapshot> {
        self.snapshot.as_ref()
    }

    pub fn filter_has_focus(&self) -> bool {
        self.filter_focused
    }

    pub fn filter_text(&self) -> &str {
        &self.filter
    }

    pub fn sorted_by(&self) -> TaskColumn {
        self.column
    }

    pub fn is_grouped(&self) -> bool {
        self.grouped
    }

    pub fn dialog_is_open(&self) -> bool {
        self.kill_dialog.is_some()
    }

    pub fn drives_are_listed(&self) -> bool {
        !self.drives_to_show().is_empty()
    }

    pub fn drive_list_has_focus(&self) -> bool {
        self.drive_focus.is_some()
    }

    pub fn bar_has_focus(&self) -> bool {
        self.bar_focus.is_some()
    }

    pub fn menu_is_open(&self) -> bool {
        self.menu.is_some()
    }

    /// Whether something on screen shows what is measured.
    pub(crate) fn shows_values(&self) -> bool {
        self.open || !self.settings.badge_values().is_empty()
    }

    pub(crate) fn pace_recorder(&self) {
        let Some(recorder) = &self.recorder else {
            return;
        };
        let keep = self.settings.record_history == RecordHistory::On;
        let pace = if self.open {
            Pace::Open(self.refresh_every())
        } else if keep || self.shows_values() {
            Pace::Background
        } else {
            Pace::Off
        };
        recorder.set(pace, keep);
    }

    pub(crate) fn forget_if_idle(&mut self) {
        if !self.shows_values() {
            self.snapshot = None;
            self.drive_rows = None;
            self.order.clear();
        }
    }

    pub(crate) fn tasks(&self) -> &[TaskRow] {
        self.snapshot
            .as_ref()
            .map_or(&[], |snapshot| snapshot.tasks.as_slice())
    }

    pub(crate) fn task_at_row(&self, row: usize) -> Option<&TaskRow> {
        self.tasks().get(*self.order.get(row)?)
    }

    pub(crate) fn task_by_pid(&self, pid: u32) -> Option<&TaskRow> {
        self.tasks().iter().find(|task| task.pid == pid)
    }

    /// The row as shown: the sums of a program when grouped, else the task.
    pub(crate) fn row_at(&self, row: usize) -> Option<&TaskRow> {
        if self.grouped {
            self.groups.get(row).map(|group| &group.row)
        } else {
            self.task_at_row(row)
        }
    }

    pub(crate) fn group_at(&self, row: usize) -> Option<&Group> {
        self.groups.get(row)
    }

    /// Orders the rows again after a measurement. The cursor and the window
    /// stay where they are, only held inside a list that got shorter.
    pub(crate) fn reorder(&mut self) {
        if self.grouped {
            self.groups = order_groups(self.tasks(), self.column, &self.filter);
            self.order = self.groups.iter().map(Group::representative).collect();
        } else {
            self.groups.clear();
            self.order = order_tasks(self.tasks(), self.column, &self.filter);
        }
        self.cursor_index = self.cursor_index.min(self.order.len().saturating_sub(1));
    }

    /// A new filter, column or grouping is another list: back to the top.
    pub(crate) fn restart_list(&mut self) {
        self.cursor_index = 0;
        self.window = ListWindow::default();
        self.reorder();
    }

    /// The task of the row the cursor is on now (the smallest pid of a program
    /// when grouped).
    pub(crate) fn task_under_cursor(&self) -> Option<&TaskRow> {
        self.task_at_row(self.cursor_index)
    }

    pub fn pid_under_cursor(&self) -> Option<u32> {
        self.task_under_cursor().map(|task| task.pid)
    }

    pub(crate) fn toggle_grouping(&mut self) {
        self.grouped = !self.grouped;
        self.menu = None;
        self.kill_dialog = None;
        self.restart_list();
    }

    /// The cursor moves with the task it is on: after a refresh the row of `pid`
    /// holds it, so another task never lands under a cursor that is about to
    /// act on it. A task that is gone leaves the cursor on its row number.
    pub(crate) fn follow_pid(&mut self, followed: Option<u32>) {
        let Some(pid) = followed else { return };
        let found = (0..self.order.len())
            .find(|row| self.task_at_row(*row).is_some_and(|task| task.pid == pid));
        if let Some(row) = found {
            self.cursor_index = row;
        }
    }

    /// A key moved the cursor less than one refresh interval ago.
    pub(crate) fn is_navigating(&self, now: Instant) -> bool {
        self.last_navigation
            .is_some_and(|at| now.saturating_duration_since(at) < self.refresh_every())
    }

    pub(crate) fn put_cursor_on_row(&mut self, row: usize) {
        self.cursor_index = row.min(self.order.len().saturating_sub(1));
    }

    /// The longest command among the rows in `from..to`, in characters.
    pub(crate) fn longest_command(&self, from: usize, to: usize) -> usize {
        (from..to)
            .filter_map(|row| self.row_at(row))
            .map(|task| task.command.chars().count())
            .max()
            .unwrap_or(0)
    }

    pub(crate) fn menu_entries(&self) -> Vec<MenuEntry> {
        let mut entries = Vec::new();
        if KILL_OFFERED && !self.grouped {
            entries.push(MenuEntry::Kill);
        }
        entries.push(MenuEntry::CopyCommandLine);
        entries.push(MenuEntry::GoToFolder);
        entries
    }

    pub(crate) fn entry_is_enabled(&self, entry: MenuEntry, task: &TaskRow) -> bool {
        match entry {
            MenuEntry::Kill => !self.grouped && task.pid != 0 && task.pid != std::process::id(),
            MenuEntry::CopyCommandLine => true,
            MenuEntry::GoToFolder => program_folder(task).is_some(),
        }
    }

    pub(crate) fn networks_to_show(&self) -> Vec<&NetworkRow> {
        let show_idle =
            self.settings.idle_interfaces == ncrs_config::system_monitor::Visibility::Show;
        self.snapshot.as_ref().map_or_else(Vec::new, |snapshot| {
            snapshot
                .networks
                .iter()
                .filter(|network| show_idle || network.has_traffic)
                .collect()
        })
    }

    pub fn set_space_facts(&mut self, facts: SpaceFacts) {
        self.space = facts;
    }

    /// The position among the shown drives of the one the home folder lies on:
    /// the deepest mount that contains it.
    pub(crate) fn home_drive_position(&self) -> Option<usize> {
        let home = self.space.home.as_ref()?;
        self.drives_to_show()
            .iter()
            .enumerate()
            .filter(|(_, drive)| home.starts_with(&drive.mount))
            .max_by_key(|(_, drive)| drive.mount.components().count())
            .map(|(position, _)| position)
    }

    pub(crate) fn drives_to_show(&self) -> Vec<&DriveRow> {
        let show_system =
            self.settings.system_volumes == ncrs_config::system_monitor::Visibility::Show;
        self.drive_rows.as_ref().map_or_else(Vec::new, |rows| {
            rows.iter()
                .filter(|drive| show_system || !drive.is_system_volume)
                .collect()
        })
    }

    pub fn refresh_every(&self) -> Duration {
        self.settings.refresh.duration()
    }
}

/// The folder of the program of a task and the file in it.
pub fn program_folder(task: &TaskRow) -> Option<(std::path::PathBuf, String)> {
    let program = task.program.as_ref()?;
    // The path a process reports is not always canonical, and the panel reads
    // `sftp://…` as a server: only an absolute path is a folder on this disk.
    let folder = program
        .parent()
        .filter(|folder| folder.is_absolute())?
        .to_path_buf();
    let file = program.file_name()?.to_string_lossy().into_owned();
    Some((folder, file))
}

#[cfg(test)]
impl State {
    pub(crate) fn test_put_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot = Some(snapshot);
        self.reorder();
    }

    pub(crate) fn test_put_drives(&mut self, rows: Vec<DriveRow>) {
        self.drive_rows = Some(rows);
    }

    pub(crate) fn test_cursor_row(&self) -> usize {
        self.cursor_index
    }

    pub(crate) fn test_row_count(&self) -> usize {
        self.order.len()
    }

    pub(crate) fn test_network_names(&self) -> Vec<String> {
        self.networks_to_show()
            .into_iter()
            .map(|network| network.name.clone())
            .collect()
    }

    pub(crate) fn test_drive_names(&self) -> Vec<String> {
        self.drives_to_show()
            .into_iter()
            .map(|drive| drive.name.clone())
            .collect()
    }

    pub(crate) fn test_menu_index_of_go_to_folder(&self) -> usize {
        self.menu_entries()
            .iter()
            .position(|entry| *entry == MenuEntry::GoToFolder)
            .unwrap_or(0)
    }
}

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::Point;
use ncrs_config::system_monitor::{
    RecordHistory, StatusStyle, StatusValue, SystemSettings, TaskSort,
};
use ncrs_ui_kit::history_graph::Column;
use ncrs_ui_kit::list_window::ListWindow;
use ncrs_ui_kit::page::keys::KeyMode;
use ncrs_ui_kit::page::tab_stops::TabStops;
use ncrs_ui_kit::splitter::SplitState;

use crate::ending::{EndDialog, EndFailure, Ended};
use crate::head_data::{HeadData, WalkClock};
use crate::keys::KeyFacts;
use crate::layout::SANDBOXED;
use crate::list_data::{Endable, ListData, ListRow};
use crate::page::{ListKind, Looking, RowKey, SortKey};
use crate::panes::{tab_stops, Area, Split};
use crate::recorder::{Keep, Pace, Recorder};
use crate::sampler::SystemDrives;
use crate::snapshot::{DriveRow, Snapshot};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuEntry {
    Kill,
    CopyCommandLine,
    GoToFolder,
}

#[derive(Debug, Clone)]
pub struct Menu {
    /// The row when the menu opened: what its entries act on, however the
    /// list moves meanwhile.
    pub key: RowKey,
    pub origin: Point,
    pub selected: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    Measure(String),
    End { name: String, failure: EndFailure },
}

/// What the status bar says about the last wish to end a program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    Ended {
        name: String,
        how: Ended,
        /// How many were ended, where others of the program go on.
        part: Option<usize>,
    },
    Refused {
        name: String,
        why: Endable,
    },
}

/// What the drive rows take from the Platz settings and the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpaceFacts {
    /// A drive is drawn as full from this used share on.
    pub warn_from_percent: u8,
    /// See `SpaceSettings::warn_drives`.
    pub warn_drives: Option<Vec<String>>,
    /// The drive that holds it offers "Free up space…".
    pub home: Option<PathBuf>,
    /// The chord that opens the Platz tab, as shown on the button; empty when unbound.
    pub key: String,
}

impl Default for SpaceFacts {
    fn default() -> Self {
        Self {
            warn_from_percent: ncrs_config::space::DEFAULT_WARN_FROM_PERCENT,
            warn_drives: None,
            home: None,
            key: String::new(),
        }
    }
}

/// What the page looks at when it opens. CPU time is a matter of single processes.
pub fn looking_for(sort: TaskSort) -> Looking {
    let (key, kind) = match sort {
        TaskSort::Cpu => (SortKey::Cpu, ListKind::Programs),
        TaskSort::Memory => (SortKey::Memory, ListKind::Programs),
        TaskSort::Time => (SortKey::CpuTime, ListKind::Processes),
    };
    Looking {
        sort: key,
        kind,
        ..Looking::default()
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
    /// The drives of the last look, kept after closing: the Platz tab names the home drive.
    pub drive_rows: Option<Vec<DriveRow>>,
    /// The badge's histories, filled while the badge draws them.
    pub cpu_trail: Vec<Option<Column>>,
    pub memory_trail: Vec<Option<Column>>,
    pub looking: Looking,
    pub head: HeadData,
    pub list: ListData,
    /// When the list was last collected.
    pub full_at: Option<Instant>,
    pub opened_at: Option<Instant>,
    pub walk_clock: WalkClock,
    /// The next refresh goes back to the peak before the one looked at.
    pub seeks_peak: bool,
    pub filter: String,
    pub filter_focused: bool,
    pub selected: Option<RowKey>,
    /// The position of `selected`; a row that is gone leaves the cursor here.
    pub cursor_index: usize,
    pub cursor_by: CursorBy,
    /// When a key last moved the cursor: a refresh waits for the keys to stop.
    pub last_navigation: Option<Instant>,
    pub window: ListWindow,
    pub detail_open: bool,
    pub menu: Option<Menu>,
    pub end_dialog: Option<EndDialog>,
    pub failure: Option<Failure>,
    pub notice: Option<Notice>,
    /// The drive under the cursor while the drive list has it.
    pub drive_at: usize,
    /// The handle that has the keys (reached with Tab).
    pub focus: TabStops<Area, Split>,
    pub split: SplitState<Split>,
}

/// Who put the cursor where it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CursorBy {
    /// Not placed yet: the next list places it.
    #[default]
    Nobody,
    /// On the first row; it stays on top.
    Top,
    /// On the program the sentence above names; it goes with that row.
    Verdict,
    /// Moved by hand; it goes with its row.
    User,
}

impl Default for State {
    fn default() -> Self {
        let settings = SystemSettings::default();
        Self {
            space: SpaceFacts::default(),
            looking: looking_for(settings.sort),
            settings,
            open: false,
            recorder: None,
            seen_round: 0,
            awaiting_since: None,
            snapshot: None,
            drive_rows: None,
            cpu_trail: Vec::new(),
            memory_trail: Vec::new(),
            head: HeadData::default(),
            list: ListData::default(),
            full_at: None,
            opened_at: None,
            walk_clock: WalkClock::default(),
            seeks_peak: false,
            filter: String::new(),
            filter_focused: false,
            selected: None,
            cursor_index: 0,
            cursor_by: CursorBy::default(),
            last_navigation: None,
            window: ListWindow::default(),
            detail_open: true,
            menu: None,
            end_dialog: None,
            failure: None,
            notice: None,
            drive_at: 0,
            focus: TabStops::new(Area::List),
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

    pub fn looking(&self) -> &Looking {
        &self.looking
    }

    pub fn filter_has_focus(&self) -> bool {
        self.filter_focused
    }

    pub fn filter_text(&self) -> &str {
        &self.filter
    }

    pub fn dialog_is_open(&self) -> bool {
        self.end_dialog.is_some()
    }

    pub fn drives_are_listed(&self) -> bool {
        !self.head.drives.is_empty()
    }

    /// The drive under the cursor, while the drive list has the keys.
    pub fn drive_focus(&self) -> Option<usize> {
        self.focus
            .has_keys(Area::Drives, &tab_stops(self, true, SANDBOXED))
            .then_some(self.drive_at)
    }

    /// The handle that has the keys, when one has.
    pub fn bar_focus(&self) -> Option<Split> {
        self.focus
            .bar(&tab_stops(self, true, SANDBOXED))
            .map(|(split, ..)| split)
    }

    pub fn drive_list_has_focus(&self) -> bool {
        self.drive_focus().is_some()
    }

    pub fn bar_has_focus(&self) -> bool {
        self.bar_focus().is_some()
    }

    /// What has the keyboard of the page.
    pub fn key_mode(&self) -> KeyMode {
        KeyFacts::of(self, false, false).mode()
    }

    pub fn menu_is_open(&self) -> bool {
        self.menu.is_some()
    }

    /// The row the cursor is on.
    pub fn selected_row(&self) -> Option<&ListRow> {
        let key = self.selected.as_ref()?;
        self.list.rows.iter().find(|row| row.key == *key)
    }

    /// Whether something on screen shows what is measured.
    pub fn shows_values(&self) -> bool {
        self.open || !self.settings.badge_values().is_empty()
    }

    pub fn pace_recorder(&self) {
        let Some(recorder) = &self.recorder else {
            return;
        };
        let (pace, keep) = self.recording_order();
        recorder.set(pace, keep);
    }

    /// How often to measure and how much of it to keep.
    pub fn recording_order(&self) -> (Pace, Keep) {
        let records = self.settings.record_history == RecordHistory::On;
        let badge = self.settings.badge_values();
        let draws_trails = self.settings.status_style == StatusStyle::Symbol
            && (badge.contains(&StatusValue::Cpu) || badge.contains(&StatusValue::Memory));
        let keep = if self.open || records {
            Keep::Day
        } else if draws_trails {
            Keep::Badge
        } else {
            Keep::Nothing
        };
        let pace = if self.open {
            Pace::Open(self.refresh_every())
        } else if records || self.shows_values() {
            Pace::Background
        } else {
            Pace::Off
        };
        (pace, keep)
    }

    pub fn forget_if_idle(&mut self) {
        if !self.shows_values() {
            self.snapshot = None;
        }
    }

    /// A new filter, order or view is another list: back to the top.
    pub fn restart_list(&mut self) {
        self.cursor_by = CursorBy::Nobody;
        self.cursor_index = 0;
        self.last_navigation = None;
        self.selected = None;
        self.window = ListWindow::default();
    }

    /// A key moved the cursor less than one refresh interval ago.
    pub fn is_navigating(&self, now: Instant) -> bool {
        self.last_navigation
            .is_some_and(|at| now.saturating_duration_since(at) < self.refresh_every())
    }

    pub fn menu_entries(&self) -> Vec<MenuEntry> {
        let mut entries = Vec::new();
        if !SANDBOXED {
            entries.push(MenuEntry::Kill);
        }
        entries.push(MenuEntry::CopyCommandLine);
        entries.push(MenuEntry::GoToFolder);
        entries
    }

    pub fn entry_is_enabled(&self, entry: MenuEntry, key: &RowKey) -> bool {
        let Some(row) = self.list.rows.iter().find(|row| row.key == *key) else {
            return false;
        };
        match entry {
            MenuEntry::Kill => matches!(row.end, Endable::Yes(_)),
            MenuEntry::CopyCommandLine => !row.command.is_empty(),
            MenuEntry::GoToFolder => folder_to_go_to(row).is_some(),
        }
    }

    pub fn set_space_facts(&mut self, facts: SpaceFacts) {
        self.space = facts;
    }

    /// The position among the shown drives of the one the home folder lies on:
    /// the deepest mount that contains it.
    pub fn home_drive_position(&self) -> Option<usize> {
        let home = self.space.home.as_ref()?;
        self.head
            .drives
            .iter()
            .enumerate()
            .filter(|(_, drive)| home.starts_with(&drive.mount))
            .max_by_key(|(_, drive)| drive.mount.components().count())
            .map(|(position, _)| position)
    }

    pub fn refresh_every(&self) -> Duration {
        self.settings.refresh.duration()
    }
}

/// The folder a row works in. The panel reads `sftp://…` as a server: only an
/// absolute path is a folder on this disk.
pub fn folder_to_go_to(row: &ListRow) -> Option<PathBuf> {
    row.folder.clone().filter(|folder| folder.is_absolute())
}

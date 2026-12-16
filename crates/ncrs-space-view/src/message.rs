use std::path::PathBuf;
use std::sync::Arc;

use ncrs_space::{Entry, Group, LogRow, MeasureProgress, RunLog, Scan};

use crate::decide::DecideMessage;

/// What the menu of a row offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuEntry {
    ShowInPanel,
    DeleteOnlyThis,
}

/// How a delete run ended, as the worker reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finished {
    pub run: u64,
    pub log: Arc<RunLog>,
    /// The free bytes of the drive after the run; `None` when they could not be read.
    pub free_after: Option<u64>,
    /// Why the log file could not be written.
    pub log_error: Option<String>,
}

/// A folder of the overview that Hermes sends the user to decide on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecideTarget {
    Downloads,
    SessionLogs,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    // Keys of the list.
    Up,
    Down,
    PageUp,
    PageDown,
    First,
    Last,
    /// Folds the group of the cursor, or goes to its head.
    Left,
    /// Opens the group under the cursor.
    Right,
    /// Space: ticks or unticks the row.
    Toggle,
    Enter,
    Escape,
    FocusFilter,
    FilterChanged(String),
    FilterSubmitted,
    OpenMenuKey,
    // The actions.
    DeleteSafe,
    RemoveWorktrees,
    DeleteOnlyThis,
    Rescan,
    Retry,
    GrantHome,
    ShowInPanelAtCursor,
    // Mouse.
    RowPressed(PathBuf),
    RowToggled(PathBuf),
    HeadToggled(Group),
    /// The folded row under the merged worktrees: lists all of them.
    ExpandWorktrees,
    /// The folded line under the merged Rust-build row: lists the folders of it.
    ExpandBuilds,
    /// The line of the small rows of a group: lists them or folds them again.
    SmallToggled(Group),
    /// The box of that line: ticks all small rows of the group, or unticks them.
    SmallTicked(Group),
    /// The title line of the log panel: folds or opens it.
    LogToggled,
    /// The button of a decide row: the cursor goes there and the pane opens.
    RowOpened(PathBuf),
    /// Settles the result, then opens the folder's decide pane; once the measure ends if it runs.
    OpenDecide(DecideTarget),
    OpenMenuAt(PathBuf),
    CloseMenu,
    MenuCursor(usize),
    MenuUp,
    MenuDown,
    MenuEnter,
    MenuPicked(MenuEntry),
    ListScrolled(f32),
    // The measure.
    ScanProgress {
        run: u64,
        progress: MeasureProgress,
    },
    /// One folder of the running measure, measured.
    ScanFound {
        run: u64,
        entry: Box<Entry>,
    },
    Scanned {
        run: u64,
        scan: Option<Arc<Scan>>,
    },
    // The confirm.
    ConfirmCancel,
    ConfirmAccept,
    /// Enter in the dialog: does what the focus is on.
    ConfirmEnter,
    ConfirmSwitchFocus,
    ConfirmWithWorktreesToggled,
    /// The box "delete anyway" of the question about the programs that hold what was ticked.
    ConfirmInUseToggled,
    // The run and its result.
    RunProgress {
        run: u64,
        done: usize,
    },
    /// One folder of the running delete is done, deleted or skipped.
    RunRow {
        run: u64,
        row: Box<LogRow>,
    },
    RunFinished(Finished),
    CloseResult,
    LogRead(Vec<String>),
    ShowRules,
    HideRules,
    /// The box in the head of a group.
    HeadTicked(Group),
    // The decide pane.
    Decide(DecideMessage),
    // The bars.
    Split(ncrs_ui_kit::splitter::SplitMessage<crate::panes::Split>),
    /// Tab and Shift+Tab: the next stop among the areas of the page and the bars.
    NextStop,
    PreviousStop,
    /// An arrow with Shift: the big step of the bar that has the keys.
    BarCoarse(iced::keyboard::key::Named),
}

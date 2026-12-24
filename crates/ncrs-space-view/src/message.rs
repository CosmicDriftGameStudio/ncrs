use std::path::PathBuf;
use std::sync::Arc;

use ncrs_space::decide::DownloadGroups;
use ncrs_space::{Entry, LogRow, MeasureProgress, RunLog, Scan};
use ncrs_ui_kit::page::keys::PageKey;
use ncrs_ui_kit::page::list_page::PageMessage;
use ncrs_ui_kit::splitter::SplitMessage;

use crate::decide::DecideKey;
use crate::panes::Split;
use crate::rows::SpaceStop;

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
    /// Every key of the tab, and the pointer in the overview.
    Page(PageMessage<SpaceStop>),
    /// The pointer in the list of the decide pane.
    Pane(PageMessage<DecideKey>),
    /// The pointer in the folders at the side of the decide pane.
    Side(PageMessage<PathBuf>),
    Split(SplitMessage<Split>),
    Ui(Ui),
    Done(Done),
}

impl Message {
    /// The user goes on in one of the lists.
    pub const fn moves_the_cursor(&self) -> bool {
        matches!(
            self,
            Self::Page(
                PageMessage::Key(PageKey::Move(_) | PageKey::Extend(_)) | PageMessage::Pressed(_)
            ) | Self::Pane(PageMessage::Pressed(_))
                | Self::Side(PageMessage::Pressed(_))
        )
    }
}

/// What the buttons, the shortcuts and the row menu ask for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ui {
    DeleteSafe,
    RemoveWorktrees,
    DeleteOnlyAtCursor,
    DeleteOnly(PathBuf),
    Rescan,
    /// The skipped rows of the last run, once more.
    Retry,
    ShowInPanelAtCursor,
    ShowInPanel(PathBuf),
    /// The button of a decide row: the cursor goes there and the pane opens.
    OpenRow(PathBuf),
    /// Settles the result, then opens the folder's decide pane; once the measure ends if it runs.
    OpenDecide(DecideTarget),
    CloseDecide,
    StopRun,
    CloseResult,
    /// The title line of the log panel: folds or opens it.
    LogToggled,
    ShowRules,
    HideRules,
    ConfirmWithWorktreesToggled,
    /// The box "delete anyway" of the question about the programs that hold what was ticked.
    ConfirmInUseToggled,
    /// The answer to the open question.
    Answered(bool),
    /// The ticked files of the decide pane go to the trash.
    Trash,
    UndoTrash,
    ToggleEmptyTrash,
}

/// What the work in the background and the app report back.
#[derive(Debug, Clone, PartialEq)]
pub enum Done {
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
    /// One folder of the running delete is done, deleted or skipped.
    RunRow {
        run: u64,
        row: Box<LogRow>,
    },
    RunFinished(Finished),
    LogRead(Vec<String>),
    /// The items of a folder were read in the background.
    DecideLoaded {
        folder: PathBuf,
        groups: Box<DownloadGroups>,
    },
    /// These paths went to the trash; `emptied`: the trash was emptied afterwards.
    Trashed {
        paths: Vec<PathBuf>,
        emptied: bool,
    },
    /// So many files came back from the trash.
    Undone(usize),
}

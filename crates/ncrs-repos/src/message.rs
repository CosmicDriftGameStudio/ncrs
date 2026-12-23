use std::path::PathBuf;

use ncrs_git::askpass::{AskRequest, Secret};
use ncrs_ui_kit::page::list_page::PageMessage;
use ncrs_ui_kit::repo_row::RepoColumn;
use ncrs_ui_kit::splitter::SplitMessage;

use crate::bulk::{BulkAction, Executed};
use crate::cleanup::{CleanupDone, CleanupMessage, Line};
use crate::panes::Split;
use crate::rows::RepoStop;
use crate::scan::ScanResult;
use crate::summary::Reading;

#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    /// The keys, the pointer and the filter of the list.
    Page(PageMessage<RepoStop>),
    /// The same of the clean-up pane.
    Pane(PageMessage<Line>),
    /// The edge of a column head: pressed, hovered, double clicked, dragged.
    Split(SplitMessage<RepoColumn>),
    /// A bar between the list and the clean-up pane or above the log: pressed, hovered, double clicked, dragged, keyed.
    PaneSplit(SplitMessage<Split>),
    /// The login dialog of a push; it lies over the page and moves no keys in it.
    Credential(CredentialMessage),
    /// What the user does with the page: it takes the keys from a bar.
    Ui(Ui),
    /// What comes on its own: the keys stay where they are.
    Done(Done),
}

#[derive(Debug, Clone, PartialEq)]
pub enum CredentialMessage {
    Typed(u64, Secret),
    Send(u64),
    Cancel(u64),
}

/// A shortcut for the row under the cursor of the list; it rests while a bar has the keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AtCursor {
    Favourite,
    Remove,
    ShowInFiles,
    OpenTerminal,
    CopyPath,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Ui {
    AtCursor(AtCursor),
    FavouriteClicked(PathBuf),
    RowRemoved(PathBuf),
    ShowInFiles(PathBuf),
    OpenTerminal(PathBuf),
    CopyPath(PathBuf),
    OnlyNeedingActionToggled,
    /// The switch "Show worktrees".
    ShowWorktreesToggled,
    /// Searches again, or stops the search that runs.
    ScanNow,
    AddRepo,
    RepoPicked(PathBuf),
    Bulk(BulkAction),
    /// From the menu of a row: on the marked repositories when it is one of them, else on it alone.
    BulkOn(BulkAction, PathBuf),
    RetryFailed,
    OnlyProblemsToggled,
    CloseResult,
    OpenInTabs,
    /// From the menu of a row, with the same reach as [`Self::BulkOn`].
    OpenInTabsFrom(PathBuf),
    ShowInGitTab(PathBuf),
    /// The log shows only this repository, or everything again.
    ShowDetails(PathBuf),
    // The clone dialog.
    CloneOpen,
    CloneUrlChanged(String),
    ClonePickTarget,
    CloneTargetPicked(PathBuf),
    CloneRun,
    CloneClose,
    /// The disk warning in the status bar was pressed.
    AskWhyDiskFull,
    Cleanup(CleanupMessage),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Done {
    /// What the search looks at may have changed: it starts anew.
    Rescan,
    Scanned(Box<ScanResult>),
    /// A file panel opened a repository (the app sends its root).
    Learn(PathBuf),
    /// A worktree folder was deleted: it is not a repository that cannot be reached.
    WorktreeRemoved(PathBuf),
    SummaryRead(PathBuf, Box<Reading>),
    /// How many branches and worktrees a repository could lose; none when it could not be read.
    CleanableRead(PathBuf, Option<usize>),
    /// Every minute while the tab is in view: reads every repo again.
    Tick,
    /// The tab came into view: reads every repo again when the last read is old.
    Shown,
    /// With the job number of the tab that started it.
    StepDone(u64, PathBuf, Box<Executed>),
    CredentialAsked(AskRequest),
    CloneDone(Result<PathBuf, String>),
    Cleanup(CleanupDone),
}

//! What the Git tab asks of the app.

use std::path::PathBuf;

use ncrs_ui_kit::git_rows::CommitColumn;

use crate::panes::Split;
use ncrs_ui_kit::splitter::Resized;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// The disk warning in the status bar was pressed: ask Hermes why the drive is full.
    AskWhyDiskFull,
    /// The tab is to go.
    Close,
    /// Show the repository of this worktree in a Git tab of its own.
    OpenWorktreeTab(PathBuf),
    /// Show this file in the viewer (F3).
    ViewFile(PathBuf),
    /// Open this file in the editor (F4).
    OpenInEditor(PathBuf),
    /// The groups folded in the left list of the repository at `root` changed;
    /// the app remembers them.
    FoldsChanged { root: PathBuf, folded: Vec<String> },
    /// The commit columns were dragged to these widths; the app remembers them.
    ColumnResized(Resized<CommitColumn>),
    /// The sidebar or the detail pane was dragged or keyed to another width, or
    /// reset to the standard (`None`); the app remembers it.
    PaneResized(Resized<Split>),
    /// Show the repository at this folder in a Git tab of its own.
    OpenRepository(PathBuf),
    /// These worktree folders were deleted: their tabs go and the lists read again.
    WorktreesRemoved(Vec<PathBuf>),
}

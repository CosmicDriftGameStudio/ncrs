//! What the Repos tab asks of the app.

use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Nothing is left to leave with Esc: the app may close the tab.
    Closed,
    /// The disk warning in the status bar was pressed: ask Hermes why the drive is full.
    AskWhyDiskFull,
    /// Show this repository in a Git tab (a new one, or the one that has it).
    OpenGitTab(PathBuf),
    /// Show each of these in a Git tab.
    OpenGitTabs(Vec<PathBuf>),
    /// Ask for a folder; the answer comes back as `Ui::RepoPicked`.
    PickFolder,
    /// Ask for the folder a clone goes into; the answer comes back as `Ui::CloneTargetPicked`.
    PickCloneTarget,
    /// A worktree folder was deleted: close the Git tab that shows it.
    WorktreeRemoved(PathBuf),
    /// Branches of this repository changed: a Git tab that shows it reads it again.
    RepoChanged(PathBuf),
    /// Show this folder in the active file panel.
    ShowInFiles(PathBuf),
    /// Start the terminal in this folder.
    OpenTerminal(PathBuf),
    /// Put this path on the clipboard.
    CopyPath(PathBuf),
    /// "Show worktrees" was switched: remember it.
    ShowWorktreesChanged(bool),
    /// A column of the list was dragged: remember these widths.
    ColumnsResized(ncrs_config::repos::ReposColumnWidths),
    /// The clean-up pane or the log was dragged or keyed to another size, or
    /// reset (`None`): remember it.
    PaneResized(ncrs_ui_kit::splitter::Resized<crate::panes::Split>),
}

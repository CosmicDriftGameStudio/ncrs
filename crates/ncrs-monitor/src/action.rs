use std::path::PathBuf;

use ncrs_ui_kit::splitter::Resized;

use crate::panes::Split;

/// What the page asks the app for, because it reaches outside the page. The
/// app runs it right after `update`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// The disk warning in the status bar was pressed: ask Hermes why the drive is full.
    AskWhyDiskFull,
    /// The page opens: the app closes the other pages.
    Opened,
    /// The page closed.
    Closed,
    /// The active panel shows `folder`, with the cursor on `file` when it is
    /// named, and the page closes.
    GoToFolder {
        folder: PathBuf,
        file: Option<String>,
    },
    CopyToClipboard(String),
    /// A handle got another size, or the default again: the app saves it.
    PaneResized(Resized<Split>),
    /// The app shows the Platz tab.
    OpenSpace,
    /// The system's own monitor is opened (the App Store version lists no programs).
    OpenActivityMonitor,
}

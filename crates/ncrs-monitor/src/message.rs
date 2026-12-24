use std::path::PathBuf;

use iced::mouse::ScrollDelta;
use ncrs_ui_kit::page::list_page::PageMessage;
use ncrs_ui_kit::splitter::SplitMessage;

use crate::ending::{EndFailure, EndForce, Ended};
use crate::page::{ListKind, RowKey, SortKey, Span};
use crate::panes::Split;
use crate::programs::ProgramKey;

#[derive(Debug, Clone, PartialEq)]
pub enum MonitorMessage {
    /// F12, or the badge in the status bar.
    Toggle,
    Close,
    Tick,

    Scroll(ScrollDelta),

    /// Steps back in time; positive steps go towards now.
    LookBack(isize),
    /// A click into a graph.
    LookAt {
        at: u64,
        sort: Option<SortKey>,
    },
    LookNow,
    PreviousPeak,
    SetSpan(Span),
    CloserSpan,
    WiderSpan,
    SetKind(ListKind),
    NextKind,
    SortBy(SortKey),
    /// Memory, then growth.
    NextMemorySort,
    /// Read, then written.
    NextDiskSort,
    ToggleDetail,
    /// Opens or closes a group of the tree; `None` for the one the cursor is in.
    ToggleGroup(Option<ProgramKey>),
    /// Shows or folds the processes of a group beyond the first ones.
    ToggleRest(ProgramKey),

    /// A click landed on nothing.
    ClickedAway,

    AskEnd,
    ConfirmEnd(EndForce),
    CancelEnd,
    Ended {
        name: String,
        /// See `Notice::Ended`.
        part: Option<usize>,
        result: Result<Ended, EndFailure>,
    },

    GoToSelectedFolder,
    CopySelectedCommand,
    /// App Store: the system's own monitor shows the programs.
    OpenActivityMonitor,

    OpenDrive(PathBuf),
    /// The list, its filter and its menu, and every key that means the same on every page.
    Page(PageMessage<RowKey>),
    /// A handle was pressed, dragged, double clicked or moved with a key.
    Split(SplitMessage<Split>),
    /// "Free up space…" on the drive of the home folder.
    OpenSpace,
    /// The disk warning in the status bar was pressed.
    AskWhyDiskFull,
}

impl MonitorMessage {
    /// Acts on the list of programs or on the row its cursor stands on.
    pub const fn acts_on_programs(&self) -> bool {
        matches!(
            self,
            Self::SortBy(_)
                | Self::NextMemorySort
                | Self::NextDiskSort
                | Self::NextKind
                | Self::ToggleGroup(_)
                | Self::ToggleDetail
                | Self::GoToSelectedFolder
                | Self::CopySelectedCommand
                | Self::AskEnd
        )
    }
}

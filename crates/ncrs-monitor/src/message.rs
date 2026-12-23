use std::path::PathBuf;

use iced::mouse::ScrollDelta;
use ncrs_ui_kit::page::keys::PageKey;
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

    Move(isize),
    PageMove(isize),
    First,
    Last,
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
    SelectRow(RowKey),

    FilterChanged(String),
    FocusFilter,
    /// A click landed somewhere: the filter field may have lost the focus.
    ClickedAway,
    /// What the toolkit says about the filter field: the only truth about
    /// whether it has the focus.
    FilterFocusChecked(bool),
    /// Enter in the filter field: the list has the keys again, the filter stays.
    FilterDone,
    Escape,

    AskEnd,
    ConfirmEnd(EndForce),
    CancelEnd,
    /// Enter in the dialog: presses the button that has the focus.
    DialogEnter,
    /// Tab or an arrow in the dialog; `true` goes forwards.
    DialogFocus(bool),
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

    OpenMenu(RowKey),
    OpenMenuAtCursor,
    /// An Option tap: closes the menu when it is open, else opens it on the cursor row.
    MenuKey,
    MenuHover(usize),
    MenuMove(isize),
    MenuChoose(usize),
    MenuActivate,
    MenuClose,

    OpenDrive(PathBuf),
    /// A key that means the same on every page: what it does depends on what has the keys.
    Page(PageKey),
    /// A handle was pressed, dragged, double clicked or moved with a key.
    Split(SplitMessage<Split>),
    DriveMove(isize),
    /// Enter on the drive under the cursor.
    DriveOpen,
    /// "Free up space…" on the drive of the home folder.
    OpenSpace,
    /// The disk warning in the status bar was pressed.
    AskWhyDiskFull,
}

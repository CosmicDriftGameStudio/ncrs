//! Everything a file panel sends.

use std::ffi::OsString;
use std::path::PathBuf;

use iced::Point;
use ncrs_core::{Column, FileEntry, PanelSide};
use ncrs_fs::{ReadError, SortColumn, SortKey};

#[derive(Debug, Clone, PartialEq)]
pub enum PanelMessage {
    /// The bar between the panels: pressed, dragged, nudged or reset.
    Split(ncrs_ui_kit::splitter::SplitMessage<crate::panes::Bar>),
    /// Result of an async directory read.
    DirectoryLoaded {
        side: PanelSide,
        /// Matches `PanelState::request_id`; stale results are dropped.
        request_id: u64,
        path: PathBuf,
        entries: Vec<FileEntry>,
        error: Option<ReadError>,
        /// The order the reader put `entries` in.
        sorted_by: SortKey,
        /// Entry name to select after loading (e.g. the dir we came from).
        select: Option<OsString>,
        /// The archive file, when `path` lies inside one.
        archive: Option<PathBuf>,
    },

    /// The path field's text changed: from then on it shows what was typed
    /// instead of the panel's path.
    PathFieldInput(String),
    /// Enter in the field: go to the typed path.
    PathFieldSubmit,
    /// The background look at the path that Enter submitted. A result whose
    /// `request_id` is not the latest is dropped.
    PathChecked(crate::path_field::PathChecked),
    /// Escape, Tab or a click elsewhere: back to the panel's own path.
    PathFieldCancel,
    /// Enter in the "Go to path" dialog with the typed text.
    GoToPathSubmit(String),
    /// The look at the path the dialog submitted.
    GoToPathChecked(crate::path_field::PathChecked),
    /// What the walk of `folder` has counted so far; only grows.
    FolderSizeRunning {
        run: u64,
        folder: PathBuf,
        bytes: u64,
    },
    /// One folder of a size run is measured; `size` is `None` when the walk
    /// was stopped.
    FolderSizeMeasured {
        run: u64,
        folder: PathBuf,
        size: Option<ncrs_core::FolderSize>,
        /// The folders the walk went through below `folder`, with their sizes.
        below: Vec<(PathBuf, ncrs_core::FolderSize)>,
    },

    /// Another program added, removed or renamed something in the folder the
    /// panel shows.
    FolderChangedOnDisk(PanelSide),

    /// What git says about the folder of a panel, read off the UI thread;
    /// `None` when the read was stopped.
    GitScanned {
        side: PanelSide,
        request_id: u64,
        scan: Option<Box<crate::git_status::GitScan>>,
    },

    // --- Navigation inside the active panel ---
    MoveSelection(isize),
    PageUp,
    PageDown,
    SelectFirst,
    SelectLast,
    OpenSelected,
    /// "Show package contents" on an app bundle: enters it as a folder.
    ShowPackageContents,
    GoUp,
    /// A printable key: jump to the first entry that starts with what was
    /// typed in the last second.
    TypeAhead(String),
    /// Alt+Left: the active panel returns to the folder it was in before.
    HistoryBack,
    /// Alt+Right: undo of [`PanelMessage::HistoryBack`].
    HistoryForward,

    // --- Selection ---
    /// Insert or Space: tag or untag the row under the cursor and go down one.
    ToggleTag,
    /// Shift+Up/Down: tag or untag the row under the cursor, then move.
    TagMove(isize),
    /// Cmd+A or `*`: tag everything except `..`.
    TagAll,
    /// Ctrl+`*`: drop every tag.
    ClearTags,
    /// The pattern dialog was confirmed: tag (or untag) the entries of the
    /// panel on `side` whose names match.
    TagByPattern {
        side: PanelSide,
        pattern: String,
        untag: bool,
    },

    // --- The drive menu ---
    /// Up or Down in the open menu.
    VolumeMenuMove(isize),
    VolumeMenuFirst,
    VolumeMenuLast,
    /// Enter or Space in the open menu: go to the highlighted drive.
    VolumeMenuActivate,
    /// A click on the entry at this index: highlight it and go there.
    VolumeMenuClick(usize),
    VolumeMenuClose,
    /// Delete or Backspace in the drive menu: take the highlighted favourite
    /// out of the list. A drive row ignores it.
    VolumeMenuRemove,

    // --- Panel handling ---
    /// Wheel or trackpad over a panel.
    PanelScrolled {
        side: PanelSide,
        delta: iced::mouse::ScrollDelta,
    },
    SwitchPanel,
    /// A click on a path tab in the title bar: that panel becomes the active one.
    ActivatePanel(PanelSide),
    /// Mouse click on a row of a panel.  is true when the click landed in
    /// the tag column, which toggles the tag instead of moving the cursor.
    RowClicked {
        side: PanelSide,
        index: usize,
        on_tag: bool,
    },
    /// Right click on a row of a panel: the context menu is the app's.
    RowContext {
        side: PanelSide,
        index: usize,
    },
    /// The footer button of a filed file: the file is in the wrong place.
    WrongFiled,
    /// The pointer entered a panel.
    PanelEntered(PanelSide),
    /// The pointer left a panel.
    PanelExited(PanelSide),
    /// The pointer moved while a row is held with the left button.
    PanelDragMoved(Point),
    /// The left button went up while a row was held.
    PanelDragReleased,
    /// The window lost the focus while a row was held: the release may never
    /// arrive, so the drag ends without a drop.
    PanelDragCancelled,
    /// Double click on a row of a panel: the row's Enter. `name` is the
    /// entry the row showed: a reload between the two clicks may have moved
    /// the rows, and then the click is dropped instead of opening another entry.
    RowActivated {
        side: PanelSide,
        index: usize,
        name: OsString,
    },

    /// A click on a column title: sort that panel by the column.
    SortBy {
        side: PanelSide,
        column: SortColumn,
    },
    /// Ctrl+F3, Ctrl+F5 or Ctrl+F6: sort the active panel.
    SortActive(SortColumn),

    // --- The column titles ---
    /// The left button went down on a title: a click sorts, a drag moves the
    /// column. The pointer events that follow are `PanelDragMoved` and
    /// `PanelDragReleased`.
    HeaderPressed {
        side: PanelSide,
        column: Column,
    },
    /// The left button went down at the right edge of a title: a drag resizes.
    HeaderResizePressed {
        side: PanelSide,
        column: Column,
    },
    /// The pointer came to the resize grip of a column (`Some`) or left it.
    HeaderGripHover {
        side: PanelSide,
        column: Option<Column>,
    },
    /// A double click on the resize grip: the column gets its standard width.
    HeaderResetWidth(Column),
    /// Right click on the header of a panel: opens the menu of columns.
    HeaderContext(PanelSide),
    /// A column ticked or unticked in the header menu.
    HeaderMenuToggleColumn(Column),
    HeaderMenuSameInBoth,
    HeaderMenuConfigure,
    HeaderMenuRestore,
    HeaderMenuClose,
    /// An arrow key in the open header menu.
    HeaderMenuMove(isize),
    HeaderMenuFirst,
    HeaderMenuLast,
    /// Enter or Space in the open header menu: the highlighted entry.
    HeaderMenuChoose,

    // --- Renaming in place ---
    /// Shift+F6: the name of the cursor entry becomes an input.
    RenameStart,
    /// A keystroke went to the name input.
    RenameInput(String),
    /// Enter in the name input.
    RenameSubmit,
}

impl PanelMessage {
    /// Moving the cursor or the focus by other means ends a type-ahead prefix.
    pub fn resets_type_ahead(&self) -> bool {
        matches!(
            self,
            Self::MoveSelection(_)
                | Self::PageUp
                | Self::PageDown
                | Self::SelectFirst
                | Self::SelectLast
                | Self::SwitchPanel
                | Self::ActivatePanel(_)
                | Self::RowClicked { .. }
                | Self::RowActivated { .. }
                | Self::TagMove(_)
                | Self::ToggleTag
                | Self::OpenSelected
                | Self::GoUp
                | Self::HistoryBack
                | Self::HistoryForward
        )
    }
}

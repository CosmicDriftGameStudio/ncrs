use std::ffi::OsString;
use std::path::PathBuf;

use crate::context_menu::{ContextAction, HermesAction};
use iced::Point;
use ncrs_core::{Column, PanelSide, TransferKind};
use ncrs_fs::remote::{RemotePath, RemoteUrl, ServerId};
use ncrs_fs::BlockDevice;

/// What a panel asks the app for, because it reaches outside the panels. The
/// app runs the actions of one `update` in order, right after it.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// The bar between the panels got another place (`None`: the middle again); the app saves it.
    PaneResized(ncrs_ui_kit::splitter::Resized<crate::panes::Bar>),
    /// Reads `path` into `side`; `select` is the entry to put the cursor on.
    Load {
        side: PanelSide,
        path: PathBuf,
        select: Option<OsString>,
    },
    /// The load that was just started is a Back or Forward step.
    MarkHistoryStep(PanelSide),
    /// Takes the job error and the notice off the status line.
    ClearMessages,
    /// Opens the context menu on a row at the pointer.
    OpenContextMenu {
        side: PanelSide,
        index: usize,
        pointer: Point,
    },
    /// The context menu of a right click on a row, through the app's own message.
    ContextMenuAt {
        side: PanelSide,
        index: usize,
    },
    CloseContextMenu,
    /// The chosen file entry of the context menu, as the message its key sends.
    RunContextEntry(ContextAction),
    /// The chosen Hermes entry of the context menu.
    RunHermesEntry(HermesAction),
    /// Enter on a search result in the menu: shows it in the other panel.
    ActivateSearchResult,
    /// A reload of `side` makes an open context menu stale.
    CloseMenuOfReloaded(PanelSide),
    /// The copies of the files of this archive or server made for viewing are
    /// no longer needed.
    DropViewCopies(PathBuf),
    /// A reload of the same folder keeps the folder size run; another folder ends it.
    StopFolderSizeRunIfLeft(PanelSide),
    /// A row is held (`true`) or let go (`false`): the raw event stream needs to know.
    DragArmed(bool),
    /// The pointer left the window with files held.
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    StartDragOut,
    /// A row was dropped on the other panel: asks the F5 or F6 question.
    OpenTransferDialog(TransferKind),
    /// Enter on the cursor row, through the app's own message so that the
    /// refusals of archives and hit lists apply.
    OpenSelected,
    /// Enter on a file: the app hands it to the system opener, or asks first
    /// when it could run. A file in an archive or on a server is viewed (F3).
    OpenFile,
    /// Enter on an app bundle, or on a file that could run: the app asks
    /// before the system opener starts it.
    OpenBundle(PathBuf),
    /// F3 on a file on a server: the app fetches it and views the copy.
    ViewFromServer(RemotePath),
    /// F3 on a file in an archive: the app unpacks it and views the copy.
    ViewFromArchive {
        source: PathBuf,
        archive: PathBuf,
    },
    /// The viewer of the app shows the local file.
    OpenInViewer(PathBuf),
    /// A click on a panel: the panels are what the window shows again, while
    /// the pages stay open as tabs.
    ShowPanels,
    /// Shows `text` in the status bar for a while.
    ShowNotice(String),
    /// Shows `text` as the error of the status bar.
    ShowError(String),
    /// The cursor stopped on a file the app has not looked up yet: asks the
    /// index which mail it came from and answers with
    /// [`crate::MenuMessage::MailOriginFound`].
    LookUpMailOrigin(PathBuf),
    /// A mail of the box that answers "Show the mail", by its id in the index: the app opens
    /// it and reads the text the index keeps.
    ShowStoredMail(i64),
    /// The box for a mail in a label that is not read: the settings page of that account.
    OpenMailLabels(String),
    /// The box for a mail the server no longer has: takes the stored copy out of the index.
    RemoveGoneMail(i64),
    /// The box for an account that does not answer: the accounts page of the settings.
    OpenMailAccounts,
    /// The box for a file without a mail: the form that sends the marked files by mail.
    SendByMail,
    /// A mailbox of the drive menu: opens the mail tab on it.
    OpenMailbox {
        account: String,
        folder: String,
    },
    /// The row "Alle Posteingänge" of the drive menu: opens the mail tab on all inboxes.
    OpenAllInboxes,
    /// A plugged-in drive chosen in the drive menu: mounts it off the UI
    /// thread. `from` is the folder `side` showed at that moment, so a late
    /// answer does not pull the panel away from where the user went since.
    MountDevice {
        side: PanelSide,
        from: PathBuf,
        name: String,
        device: BlockDevice,
    },
    /// The trash row of the drive menu: shows the trash on `side`.
    OpenTrash(PanelSide),
    /// A server closed from its row in the drive menu.
    Disconnect(ServerId),
    /// The "Go to path" dialog got its answer: `Ok` closes it (the load of the
    /// destination came before), `Err` is the text it shows and stays open.
    GoToPathAnswer(Result<(), String>),
    /// Gives the keyboard focus back to the panels.
    ReleaseFocus,
    /// The command line gives up the keyboard focus.
    LeaveCommandLine,
    /// The connect dialog for an address typed without a user.
    OpenConnectDialog(RemoteUrl),
    /// The shown columns of `side` changed (ticked, unticked, moved). The app
    /// stores them; with the same columns in both panels they hold for both.
    ColumnsChanged {
        side: PanelSide,
        columns: Vec<Column>,
    },
    /// A column was dragged to `width` pixels.
    ColumnWidth {
        column: Column,
        width: u16,
    },
    /// A column was double clicked at its grip: its saved width goes.
    ColumnWidthReset {
        column: Column,
    },
    /// The "same columns in both panels" entry of the header menu.
    SameColumnsInBoth(bool),
    /// Back to the default columns and widths of the panel whose header menu
    /// was used.
    RestoreColumnDefaults(PanelSide),
    /// Shows the Columns page of the settings.
    OpenColumnSettings,
    /// Enter in the name input: rename `from` to `new_name` in its folder.
    SubmitRename {
        side: PanelSide,
        from: PathBuf,
        new_name: String,
    },
}

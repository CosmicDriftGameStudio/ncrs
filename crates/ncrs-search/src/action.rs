use std::path::PathBuf;

use ncrs_core::PanelSide;
use ncrs_index::{DocumentId, QuerySpec, SavedQueryId};

/// What the search asks the app for, because it reaches outside the search.
/// The app runs it right after `update`.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Close,
    OpenHitList(PanelSide),
    /// Shows the file under the cursor in the other panel.
    ActivateCursor,
    /// The file menu at the pointer.
    OpenContextMenu,
    /// The file menu below the cursor row, see `Search::cursor_row_anchor`.
    OpenMenuAtCursor,
    /// Tab past either end of the search: the other panel gets the keys.
    SwitchPanel,
    /// Enter on a mail: the mail view opens on it.
    ShowMail(DocumentId),
    /// The Accounts page of the settings, from the empty mail search.
    OpenAccounts,
    /// The dialog that sets up the index, from the search that finds none open.
    SetUpIndex,
    /// The system folder dialog, starting in this folder. Its answer comes
    /// back as `SearchMessage::FolderPicked`.
    PickFolder(PathBuf),
    /// The Reports page after the search handed its criteria over: with the
    /// criteria of a new report, or for the report the search changed.
    HandToReports {
        unsaved: Option<QuerySpec>,
        report: Option<SavedQueryId>,
    },
}

use std::path::PathBuf;

use ncrs_core::PanelSide;
use ncrs_index::{FileProvenance, MailHit, Origin, QueryHit};
use ncrs_ui_kit::page::keys::PageKey;

use crate::engine::SearchEvent;
use crate::filters::{Facet, FacetValue, MailFacet, MailFacetValue};
use crate::view_state::SearchField;

/// Everything the search view sends. Its own enum so the panel messages stay
/// the panels': the same key means "move the cursor" in both.
#[derive(Debug, Clone, PartialEq)]
pub enum SearchMessage {
    /// The text to find in the files.
    QueryChanged(String),
    NamesChanged(String),
    ExcludeChanged(String),
    /// The folder field was typed in.
    FolderChanged(String),
    /// A click into a text field, which gives it the keys on its own.
    FieldPressed(SearchField),
    /// The button next to the folder field: the system dialog asks for one.
    ChooseFolder,
    /// The dialog's answer; `None` when it was cancelled.
    FolderPicked(Option<PathBuf>),
    /// The "search in files" box was clicked.
    ToggleInFiles,
    /// A printable key typed while the result list has the keys: it goes to the
    /// end of the text in files while that is asked, else of the names.
    AppendToQuery(String),
    ToggleCase,
    ToggleWholeWord,
    ToggleRegex,
    /// Folds the filters used rarely (recipient, account, mailbox, exclude) in or out; the
    /// focus goes to the first field inside when they open.
    ToggleMore,
    /// Tag the cursor's file and move to the next file row.
    ToggleTag,
    /// Tag the cursor's file and move to the next (`1`) or previous (`-1`) file row.
    TagMove(isize),
    TagAll,
    ClearTags,
    /// The typing pause of this generation is over. An older timer finds a
    /// newer generation and does nothing.
    Debounced(u64),
    /// A batch of what the running search found. Dropped when `generation` is
    /// not the current search's.
    Events {
        generation: u64,
        events: Vec<SearchEvent>,
    },
    Close,
    /// A key of the shared page keys.
    Key(PageKey),
    /// Enter in a text field: the hits get the keys.
    ToList,
    /// Opens the hit under the cursor.
    Activate,
    RowClicked(usize),
    /// Double click on a row.
    RowActivated(usize),
    /// The star of the file at this index in the results.
    ToggleTagAt(usize),
    /// A right click on the file at this index: the context menu at the pointer.
    ContextAt(usize),
    Scrolled(iced::mouse::ScrollDelta),
    /// The index answered the question `generation` of the filters. Dropped
    /// when the words changed meanwhile.
    IndexRan {
        generation: u64,
        result: Result<Vec<QueryHit>, String>,
    },
    /// The pieces of text around the words, by path. Dropped like `IndexRan`.
    SnippetsLoaded {
        generation: u64,
        result: Result<Vec<(PathBuf, String)>, String>,
    },
    /// The mails of the words, from the index. Dropped like `IndexRan`.
    MailsRan {
        generation: u64,
        result: Result<Vec<MailHit>, String>,
    },
    /// Where the files in view came from and whether Hermes filed them. Keyed
    /// by path, so a late answer of an older search does no harm.
    ProvenanceLoaded(Result<Vec<FileProvenance>, String>),
    /// "Remove from index" was clicked on the mail in row `index`.
    RemoveMailFromIndex(usize),
    MailRemoved(Result<bool, String>),
    /// The origin was clicked: files, mails or both.
    SetOrigin(Origin),
    /// Chooses the account or mailbox of the mails, or drops it when chosen.
    ToggleMailFacet(MailFacetValue),
    ClearMailFacet(MailFacet),
    /// Chooses the value of a filter, or drops it when it is chosen.
    ToggleFacet(FacetValue),
    /// The cross of a filter: drops what is chosen of that facet.
    ClearFacet(Facet),
    /// "Remove filters" under an empty list: drops every chosen filter at once.
    ClearFilters,
    /// Opens the Reports page with a new report asking what the search asks.
    SaveAsReport,
    /// Writes what the search asks over the report it was opened for.
    UpdateReport,
    /// The report was changed (or not): back to the Reports page.
    ReportUpdated(Result<(), String>),
    /// The hits of the search as a list in the panel on this side.
    OpenHitList(PanelSide),
    /// "Konten öffnen" under the empty list of the mail search.
    OpenAccounts,
    /// "Index einrichten" under the empty list of a search that has no index to ask.
    SetUpIndex,
}

impl SearchMessage {
    /// One of the switches that have a key of their own, which the fields must not type:
    /// case, whole word, regex, and the fold of the more filters.
    pub fn is_toggle(&self) -> bool {
        matches!(
            self,
            Self::ToggleCase | Self::ToggleWholeWord | Self::ToggleRegex | Self::ToggleMore
        )
    }
}

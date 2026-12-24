//! What the filing tab asks of the app.

use std::path::PathBuf;

use ncrs_index::{BatchId, DocumentId, RuleId, TargetId};
use ncrs_intake::LocationTransfer;
use ncrs_ui_kit::splitter::Resized;

use crate::panes::Bar;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// The user set the left half to another width, or back to half.
    PaneResized(Resized<Bar>),
    /// The tab is to go.
    Close,
    /// Escape with nothing left to close: show the file panels. The plan stays open.
    ToPanels,
    /// Ask the user for a folder, starting in `start`, and answer with
    /// `Message::FolderPicked`.
    PickFolder { start: PathBuf },
    /// Open the rule form for the file, and send `Message::RulesChanged` once a
    /// rule was saved.
    OpenRuleForm {
        /// The target the file has to do with; the first of the source where
        /// no rule takes it.
        target: Option<TargetId>,
        document: Option<DocumentId>,
        path: PathBuf,
    },
    /// Ask Hermes for a rule that fits the file. `source` is the folder of the
    /// source.
    SuggestRule { source: PathBuf, path: PathBuf },
    /// Open the activity page.
    OpenActivity,
    /// Open the activity page with the question whether this run is to be taken back.
    AskUndoRun { run: BatchId },
    /// Open this rule for editing on the sorting page.
    EditRule(RuleId),
    /// The explanation box of the plan is hidden (or shown again): the app keeps it in the config.
    SetExplanationHidden(bool),
    /// Open the settings page of the mail accounts.
    OpenAccounts,
    /// Show the mail of the row in the mail tab.
    ShowMail(DocumentId),
    /// The user said yes to the question whether this rule may run by itself from now on.
    MakeAutomatic { rule: RuleId, oks: u32 },
    /// Files were filed or trashed; the tab stays.
    Filed {
        source: PathBuf,
        transfer: LocationTransfer,
        filed: usize,
        /// How many files still lie in the source without a place.
        left: usize,
        /// For the undo; `None` when nothing was begun.
        batch: Option<BatchId>,
    },
}

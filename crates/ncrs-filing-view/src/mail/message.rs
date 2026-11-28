//! What happens in the filing tab of a mailbox besides what the tab shares with the folder
//! plan (arrows, links, Enter, F6, Recheck, Cancel).

use std::collections::HashMap;

use ncrs_filing::sorting::{MailPlanRow, MailRunReport, MailUndoReport, WaitReason};
use ncrs_index::{DocumentId, RuleId, TargetId};
use ncrs_intake::SortTarget;

/// One plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decided {
    pub rows: Vec<MailPlanRow>,
    pub waiting: Vec<(TargetId, WaitReason)>,
    pub targets: Vec<SortTarget>,
    pub rule_names: HashMap<RuleId, String>,
    pub moves: HashMap<RuleId, Option<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MailMessage {
    Planned {
        session: u64,
        result: Result<Box<Decided>, String>,
    },
    Select(DocumentId),
    /// The selected mail stays; again, it follows its rule.
    ToggleSelected,
    Choose(DocumentId, TargetId),
    Leave(DocumentId),
    /// Ask for the folder the mail is filed into.
    Assign(DocumentId),
    MakeRule(DocumentId),
    /// F3: the mail of the selected row in the mail tab.
    ShowSelected,
    Ran(u64, Result<Box<MailRunReport>, String>),
    Undo,
    Undone(u64, Result<Box<MailUndoReport>, String>),
    /// The rules that were confirmed often enough to ask about.
    AskAutomatic(Vec<(RuleId, u32)>),
    /// A press that does nothing: the kit rows need a message for every click.
    Noop,
}

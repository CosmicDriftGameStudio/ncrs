//! What happens in the filing tab of a mailbox besides what the tab shares with the folder
//! plan (arrows, links, Enter, F6, Recheck, Cancel).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;

use ncrs_filing::sorting::{MailPlanRow, MailRunReport, NameAnswer, WaitReason};
use ncrs_index::{DocumentId, RuleId, TargetId};
use ncrs_intake::SortTarget;

use super::state::BlockedAccount;

/// One plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decided {
    pub rows: Vec<MailPlanRow>,
    pub waiting: Vec<(TargetId, WaitReason)>,
    pub targets: Vec<SortTarget>,
    pub rule_names: HashMap<RuleId, String>,
    pub moves: HashMap<RuleId, Option<String>>,
    /// The files in the folders of the targets that get something, by folder below the target.
    pub existing: BTreeMap<(TargetId, PathBuf), Vec<String>>,
    /// Every folder of the targets down a few levels.
    pub target_folders: BTreeSet<(TargetId, PathBuf)>,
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
    /// Take the last run back: the app opens the activity page with its question for the last run.
    Undo,
    /// The link in the head of the question: the rule opens for editing.
    EditRule(ncrs_index::RuleId),
    /// The activity page took this run back: the tab has nothing left to take back.
    RunUndone(ncrs_index::BatchId),
    /// The mail's name is taken: file it as "Name (2).pdf", or replace the old file (it goes
    /// to the trash). Without an answer the mail stays.
    AnswerTaken(DocumentId, NameAnswer),
    /// Read the mail's attachments again from the server and plan the mail again.
    Reread(DocumentId),
    RereadDone(u64, Result<usize, String>),
    /// A digit key: the link of that place under the mail at the bar (1 is the first link).
    PressLink(usize),
    /// The folded rows of the plan show, or fold again.
    ToggleUnfolded,
    /// After a run: the filed mails show all, or only the first few.
    ToggleDone,
    /// After a run: the mails that wait show, or fold into their head.
    ToggleWaits,
    /// Hide the explanation box, or bring it back.
    ToggleExplanation,
    /// The button of the bar about an account that cannot be reached.
    OpenAccounts,
    /// The answer to the question whether the first rule asked about may run by itself.
    Automatic(bool),
    /// The checkbox "only folders with something new".
    ToggleOnlyNew,
    /// Open or close the tree of a target.
    ToggleTarget(TargetId),
    /// Mark or unmark a mail with the space bar or the star.
    ToggleTag(DocumentId),
    /// The link "Activity" under the plan.
    OpenActivity,
    /// The accounts the server lets nobody in at the moment; the app sends them when it knows.
    SetBlocked(Vec<BlockedAccount>),
    /// A press that does nothing: the kit rows need a message for every click.
    Noop,
}

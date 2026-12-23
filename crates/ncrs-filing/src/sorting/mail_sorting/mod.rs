//! Sorting the attachments of the mails of one account folder into the targets:
//! what would go where (`plan_mail`, from the index only), carrying it out
//! (`run_mail`, which fetches each attachment from the server and may move the
//! mail afterwards) and taking a run back (`undo_mail_run`). Where an
//! attachment belongs is decided by `ncrs_intake::decide`, as for a file.

use std::fmt;
use std::path::PathBuf;

use chrono::{DateTime, Utc};
use ncrs_index::{
    BatchId, ContentHash, DocumentId, MailFacts, MailPlace, RuleId, RuleMail, TargetId,
};
use ncrs_intake::MailSortSource;

use super::ready::WaitReason;
use super::run::{PlaceOutcome, RunPlace};
use super::RowState;

mod conflicts;
mod once;
mod plan;
mod run;
mod try_rule;

pub use conflicts::{attachments_per_rule, rules_on_the_same_mail};
pub use once::file_mail_once;
pub use plan::{automatic_entries, plan_mail, planned_files, PlannedFile};
pub use run::{reread_mail, run_mail, undo_mail_run};
pub use try_rule::{try_mail_rule, MailTry, TriedMail};

/// What the live connection of the app does for the filing; the filing itself
/// knows no mail protocol.
pub trait MailServer {
    /// The raw bytes of one attachment part of the mail at `place`.
    fn fetch_attachment(&self, place: &MailPlace, part: &str) -> Result<Vec<u8>, MailServerError>;

    /// IMAP MOVE within the account; the new place when the server tells it.
    fn move_mail(
        &self,
        place: &MailPlace,
        to_folder: &str,
    ) -> Result<Option<MailPlace>, MailServerError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MailServerError {
    Unreachable(String),
    /// The mail is not at that place any more.
    Gone,
    Failed(String),
}

impl fmt::Display for MailServerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreachable(reason) | Self::Failed(reason) => f.write_str(reason),
            Self::Gone => f.write_str("the mail is gone from the server"),
        }
    }
}

impl std::error::Error for MailServerError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailPlan {
    pub source: MailSortSource,
    /// Newest first.
    pub rows: Vec<MailPlanRow>,
    /// The targets that cannot be filed into. While there is one, nothing of
    /// the source may be run.
    pub waiting: Vec<(TargetId, WaitReason)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailPlanRow {
    pub mail: DocumentId,
    pub place: MailPlace,
    /// Without an attachment name.
    pub facts: MailFacts,
    pub sent_at: Option<DateTime<Utc>>,
    /// Not read yet, by the flags of the mail header.
    pub unread: bool,
    /// Answered, by the flags of the mail header.
    pub answered: bool,
    /// The rule of the first attachment with a place; for a mail without one,
    /// the rule its own text matches.
    pub rule: Option<RuleId>,
    pub rule_mail: RuleMail,
    /// The attachments the globs of the source take.
    pub attachments: Vec<AttachmentRow>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachmentRow {
    pub document: DocumentId,
    pub part: String,
    pub file_name: String,
    pub hash: ContentHash,
    pub state: RowState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailRunRequest {
    /// What the history calls the run.
    pub name: String,
    pub source: MailSortSource,
    /// The run was not waiting for the user's OK; the history says so.
    pub automatic: bool,
    pub entries: Vec<MailRunEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailRunEntry {
    pub mail: DocumentId,
    /// Where the plan saw the mail; it must still be there.
    pub place: MailPlace,
    pub rule: Option<RuleId>,
    /// The user changed this row of the plan: another target, another name,
    /// an attachment left out.
    pub changed: bool,
    pub attachments: Vec<MailRunAttachment>,
    /// A folder of the account of the mail.
    pub move_to_folder: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailRunAttachment {
    pub document: DocumentId,
    pub part: String,
    /// What the fetched bytes must hold.
    pub hash: ContentHash,
    /// Below the folder of each target, with the file name.
    pub places: Vec<RunPlace>,
    /// What to do when another file with other content lies at a place; `None` leaves the
    /// mail alone then.
    pub on_taken: Option<NameAnswer>,
}

impl MailRunAttachment {
    /// The attachment as planned, filed to one place; one that is taken stops the mail.
    pub fn new(planned: &AttachmentRow, place: RunPlace) -> Self {
        Self {
            document: planned.document,
            part: planned.part.clone(),
            hash: planned.hash,
            places: vec![place],
            on_taken: None,
        }
    }
}

/// The user's answer to a name that another file has taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameAnswer {
    /// The attachment is filed beside it as "Name (2).pdf".
    Suffix,
    /// The file that lies there goes to the trash first; the undo of the run puts it back.
    Replace,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MailOutcome {
    /// Every attachment reached all its places; `moved` when the mail went on
    /// to the folder of the rule. `placed` are the files as they now lie in the targets.
    Filed {
        files: usize,
        moved: bool,
        placed: Vec<PathBuf>,
    },
    /// The mail is no longer in the folder the plan found it in. Nothing was written.
    MovedAway,
    /// The server no longer has the mail or the attachment. Nothing was written.
    GoneOnServer,
    /// An attachment differs from the one the plan saw. Nothing was written.
    AttachmentChanged,
    /// The first place that was not filed; places before it may be. The mail
    /// stays where it is.
    Incomplete(PlaceOutcome),
    /// The files are filed, the mail is where it was.
    MoveFailed(String),
    /// Nothing was written.
    ServerFailed(MailServerError),
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MailRunReport {
    /// Any batch of the run, for `undo_mail_run`; `None` when nothing was begun.
    pub run: Option<BatchId>,
    /// In the order of the request.
    pub entries: Vec<(DocumentId, MailOutcome)>,
    /// The rules that now ran with this many OKs in a row without a change and
    /// are still waiting for one: ask "Ab jetzt automatisch?".
    pub ask_automatic: Vec<(RuleId, u32)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MailUndoReport {
    pub files: crate::chat_work::UndoReport,
    pub mails_moved_back: usize,
    /// Mails that could not go back to their folder, with the reason.
    pub mails_left: Vec<(DocumentId, String)>,
}

//! The port the tab reads mail through. The app plugs the real connection in; tests plug in a fake.

use std::fmt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use iced::futures::stream::BoxStream;
use ncrs_index::DocumentId;
use ncrs_ui_kit::hermes_state::HermesFileState;

/// Why a call to the server or the index did not work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceError {
    PasswordRejected,
    SignInExpired,
    Unreachable {
        host: String,
    },
    NotFound,
    /// The document index does not exist yet; only Hermes creates it.
    NoIndex,
    /// The system keychain did not hand over the password (the user said no, or it is locked).
    KeychainRefused,
    /// The server or the index said something else; its words are shown as they are.
    Failed(String),
    /// The worker that ran the call ended before it answered.
    Interrupted,
}

/// How an account stands against its server.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum AccountState {
    #[default]
    Ready,
    PasswordRejected {
        since: SystemTime,
    },
    SignInExpired {
        since: SystemTime,
    },
    Unreachable {
        host: String,
        since: SystemTime,
    },
    KeychainRefused {
        since: SystemTime,
    },
    /// The background sync of the account stops with a reason that is none of the above (the
    /// index does not open, the token endpoint answers oddly).
    SyncFailing {
        reason: String,
        since: SystemTime,
    },
}

impl AccountState {
    pub fn is_ready(&self) -> bool {
        matches!(self, Self::Ready)
    }

    /// The state a failed call leaves the account in; errors that say nothing about the
    /// connection leave it as it was.
    pub fn after(&self, error: &SourceError, now: SystemTime) -> Self {
        match error {
            SourceError::PasswordRejected => Self::PasswordRejected { since: now },
            SourceError::SignInExpired => Self::SignInExpired { since: now },
            SourceError::KeychainRefused => Self::KeychainRefused { since: now },
            SourceError::Unreachable { host } => Self::Unreachable {
                host: host.clone(),
                since: now,
            },
            SourceError::NotFound
            | SourceError::NoIndex
            | SourceError::Failed(_)
            | SourceError::Interrupted => self.clone(),
        }
    }
}

/// One folder of an account (a Gmail label is a folder) with its counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mailbox {
    /// What the index calls the account.
    pub account: String,
    pub account_label: String,
    pub address: String,
    /// The provider's name as its own brand writes it: "Outlook", "Gmail" or "IMAP".
    pub provider: String,
    /// What the index calls the folder.
    pub folder: String,
    pub folder_label: String,
    pub is_inbox: bool,
    pub total: usize,
    pub unread: usize,
    pub state: AccountState,
}

/// Where a mail is: enough to act on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailRef {
    pub id: DocumentId,
    pub account: String,
    pub folder: String,
}

/// One row of the mail list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailItem {
    pub id: DocumentId,
    pub account: String,
    pub account_label: String,
    pub folder: String,
    pub sender: String,
    pub subject: String,
    pub sent_at: Option<SystemTime>,
    pub unread: bool,
    pub answered: bool,
    pub attachments: u32,
    /// Set when the server no longer has the mail; header and text stay in the index.
    pub gone_since: Option<SystemTime>,
    /// Written in the colour of the state right after its word, with its separator: `: passt in zwei Ziele`.
    pub note: String,
    /// The second line: what Hermes did or waits for, already worded.
    pub detail: String,
    pub status: Option<HermesFileState>,
}

impl MailItem {
    pub fn reference(&self) -> MailRef {
        MailRef {
            id: self.id,
            account: self.account.clone(),
            folder: self.folder.clone(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttachmentProblem {
    /// The file is encrypted or protected: Hermes could not read it.
    Encrypted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachmentItem {
    /// The part of the message, which names the attachment to fetch.
    pub part: String,
    pub file_name: String,
    pub size: u64,
    pub problem: Option<AttachmentProblem>,
    /// Where Hermes filed it on the disk.
    pub filed_as: Option<PathBuf>,
    /// What Hermes did with the file; `None` when the index does not know the file.
    pub filed_state: Option<HermesFileState>,
}

/// What the index recognised in a filed attachment.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Recognized {
    pub kind: Option<String>,
    /// Amount with currency, as the field shows it.
    pub amount: Option<String>,
    pub date: Option<String>,
}

impl Recognized {
    pub fn is_empty(&self) -> bool {
        self.kind.is_none() && self.amount.is_none() && self.date.is_none()
    }
}

/// What Hermes did with a mail, as far as the index recorded it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MailFiling {
    /// When the run that moved the mail began.
    pub filed_at: Option<SystemTime>,
    /// `Some(true)` filed by itself, `Some(false)` after the user's OK, `None` unknown.
    pub automatic: Option<bool>,
    pub rule: Option<ncrs_index::RuleId>,
    pub rule_name: Option<String>,
    /// What the rule looks for, worded: "Absender: rechnung@… · Betreff: Abschlag"; empty when unknown.
    pub rule_when: String,
    pub recognized: Option<Recognized>,
    /// A question about one of its files waits for the user.
    pub waiting: bool,
}

/// An earlier mail of the same sender.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EarlierMail {
    pub id: DocumentId,
    pub subject: String,
    pub sent_at: Option<SystemTime>,
    /// Where the mail lies; empty when the index knows no place.
    pub account: String,
    pub folder: String,
    /// What became of the first attachment: its state and the name of the filed file.
    pub filed_state: Option<HermesFileState>,
    pub filed_file: Option<String>,
    /// Set when the server no longer has the mail.
    pub gone_since: Option<SystemTime>,
}

/// A mail as it is read: the head, the text and the attachments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailBody {
    pub id: DocumentId,
    pub from: String,
    /// Everyone the mail went to, To and Cc together, as the index keeps them.
    pub to: String,
    pub text: String,
    pub attachments: Vec<AttachmentItem>,
    /// What an answer refers to.
    pub message_id: Option<String>,
    pub references: Vec<String>,
    pub sent_at: Option<SystemTime>,
    pub filing: Option<MailFiling>,
    /// Up to five mails the sender wrote before, newest first.
    pub earlier: Vec<EarlierMail>,
    /// Headers and text as the index keeps them, for the source view.
    pub source_text: String,
    /// How many remote images the mail would load.
    pub remote_images: u32,
}

/// A recipient proposed from the mails that came in before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddressHint {
    pub name: String,
    pub address: String,
    pub mails: u64,
}

/// How far the first read of a folder has come.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncProgress {
    pub account: String,
    pub folder: String,
    pub done: usize,
    pub of: usize,
}

/// What the sync of a folder tells while the tab is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MailEvent {
    Progress(SyncProgress),
    /// Mails came, went or changed: the list is read again.
    Changed {
        account: String,
        folder: String,
    },
    Failed {
        account: String,
        error: SourceError,
    },
    /// The sync of the account is connected and read every folder once: an earlier failure is over.
    Online {
        account: String,
    },
}

/// What the tab needs from the mail backend. Every call may block; the tab runs them off the
/// interface thread.
pub trait MailSource: Send + Sync + fmt::Debug {
    fn mailboxes(&self) -> Result<Vec<Mailbox>, SourceError>;
    /// How many mails the filing moved by itself since `since`, not counting what was taken back.
    fn automatic_filed_since(&self, _since: std::time::SystemTime) -> usize {
        0
    }
    fn list(&self, account: &str, folder: &str) -> Result<Vec<MailItem>, SourceError>;
    /// The text and the attachments of a mail.
    fn read(&self, mail: DocumentId) -> Result<MailBody, SourceError>;
    /// Fetches the attachment from the server and writes it into `folder`; returns the file.
    fn fetch_attachment(
        &self,
        mail: &MailRef,
        part: &str,
        folder: &Path,
    ) -> Result<PathBuf, SourceError>;
    /// Moves the mail to the trash of its mailbox.
    fn delete(&self, mail: &MailRef) -> Result<(), SourceError>;
    /// Moves the mail to another folder of the same account.
    fn move_to(&self, mail: &MailRef, folder: &str) -> Result<(), SourceError>;
    /// Puts a mail back into `mail.folder` after a move or a delete. The mail lies in `now_in`
    /// now, or in the trash when that is `None`; it is found there by its Message-ID.
    fn restore(&self, mail: &MailRef, now_in: Option<&str>) -> Result<(), SourceError>;
    /// `delete` for several mails; one answer per mail, in the order of `mails`. A source that can
    /// handle them over one connection overrides this.
    fn delete_many(&self, mails: &[MailRef]) -> Vec<Result<(), SourceError>> {
        mails.iter().map(|mail| self.delete(mail)).collect()
    }
    /// `move_to` for several mails, see `delete_many`.
    fn move_many(&self, mails: &[MailRef], folder: &str) -> Vec<Result<(), SourceError>> {
        mails
            .iter()
            .map(|mail| self.move_to(mail, folder))
            .collect()
    }
    /// `restore` for several mails, see `delete_many`.
    fn restore_many(
        &self,
        mails: &[MailRef],
        now_in: Option<&str>,
    ) -> Vec<Result<(), SourceError>> {
        mails
            .iter()
            .map(|mail| self.restore(mail, now_in))
            .collect()
    }
    fn mark_seen(&self, mail: &MailRef) -> Result<(), SourceError>;
    /// The rules of the filing that would move these mails, from the plan of their folders. A
    /// mail of a folder that is no filing source has none.
    fn suggest_filing(
        &self,
        mails: &[MailRef],
        facts: &FilingFacts,
    ) -> Result<Vec<FilingSuggestion>, SourceError>;
    /// Sends the mail; `progress` is told `(bytes handed over, bytes in all)`. A failed send
    /// leaves the mail as a draft where the account keeps drafts.
    fn send(
        &self,
        outgoing: &ncrs_mail::Outgoing,
        progress: &mut (dyn FnMut(u64, u64) + Send),
    ) -> Result<ncrs_mail::Sent, ncrs_mail::NotSent>;
    /// Puts the mail into the drafts of the account; returns the folder.
    fn save_draft(
        &self,
        outgoing: &ncrs_mail::Outgoing,
    ) -> Result<ncrs_mail::DraftRef, SourceError>;
    /// Addresses of earlier mails that start with or contain `prefix`, the most mails first.
    fn address_suggestions(&self, prefix: &str) -> Result<Vec<AddressHint>, SourceError>;
    /// Events of the sync of the whole account, for as long as the stream is polled: one
    /// connection reads every folder. `folder` is the folder the caller has in mind and does not
    /// narrow the stream.
    fn watch(&self, account: &str, folder: &str) -> BoxStream<'static, MailEvent>;
}

/// What the plan of a folder needs besides the mails: the access to the filing and the folders
/// that are filing sources. Without access there is nothing to suggest.
#[derive(Debug, Clone)]
pub struct FilingFacts {
    pub access: Option<ncrs_filing::sorting::SortingAccess>,
    pub sources: Vec<ncrs_intake::MailSortSource>,
}

/// A rule that would move a mail: where it goes and how far the rule is trusted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilingSuggestion {
    pub mail: DocumentId,
    pub rule: ncrs_index::RuleId,
    pub rule_name: String,
    /// The folder of the account the rule moves the mail to.
    pub folder: String,
    pub stage: ncrs_index::RuleStage,
    /// OKs in a row that left the plan of the rule as it was.
    pub unchanged_oks: u32,
    /// The files a move of the mail writes, by the plan the rule comes from.
    pub files: Vec<ncrs_filing::sorting::PlannedFile>,
}

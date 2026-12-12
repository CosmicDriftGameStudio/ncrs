use std::path::PathBuf;

use chrono::{DateTime, NaiveDate, Utc};

use crate::model::{Amount, ContentHash, DocumentId, MailPlace};

/// A mail as the sync reads it from a server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewMail {
    /// SHA-256 of the raw RFC 822 message: the same mail under two labels
    /// has one hash.
    pub hash: ContentHash,
    pub place: MailPlace,
    pub message_id: Option<String>,
    /// The References chain, oldest first, bare ids like `message_id`; empty when there is none.
    pub references: Vec<String>,
    pub sender: String,
    pub recipients: String,
    pub subject: String,
    pub sent_at: Option<DateTime<Utc>>,
    pub flags: String,
    pub received_at: DateTime<Utc>,
    /// The readable body; subject and sender are added when it is stored for
    /// the full text search.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InsertedMail {
    pub id: DocumentId,
    /// `false` when the hash was already indexed and only the place was added.
    pub is_new: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailHeader {
    pub id: DocumentId,
    pub account: String,
    pub message_id: Option<String>,
    /// The References chain, oldest first; `None` while the sync has not read it for this mail.
    pub references: Option<Vec<String>>,
    pub sender: String,
    pub recipients: String,
    pub subject: String,
    pub sent_at: Option<DateTime<Utc>>,
    pub flags: String,
    /// Set when the server no longer has the mail; header and text stay.
    pub gone_since: Option<DateTime<Utc>>,
}

/// A mail and the place of it in one folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailInFolder {
    pub header: MailHeader,
    pub place: MailPlace,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailAttachmentInfo {
    pub part: String,
    pub file_name: String,
    /// The attachment document, shared by every mail that carries the same bytes.
    pub document: DocumentId,
    /// In bytes; 0 for an attachment indexed before the size was kept.
    pub size: u64,
}

/// What a full text search over the mails asks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MailQuery {
    /// Words that all occur in subject, sender or body; blank finds nothing.
    pub text: String,
    pub account: Option<String>,
    /// A mail with a place in this folder.
    pub folder: Option<String>,
    pub limit: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailHit {
    pub id: DocumentId,
    pub account: String,
    /// The first folder the mail is in; empty when it has no place any more.
    pub folder: String,
    pub sender: String,
    pub subject: String,
    pub sent_at: Option<DateTime<Utc>>,
    pub gone_since: Option<DateTime<Utc>>,
    /// The text around the words, marked as `Index::text_snippets` marks it.
    pub snippet: Option<String>,
    /// The stored size of the mail; while that is not known, the sum of its attachments.
    pub size: Option<u64>,
    /// The tags of its attachments, those Hermes set first.
    pub tags: Vec<String>,
    /// The file names of its attachments, in the order of the mail.
    pub attachment_names: Vec<String>,
    /// Where the attachment was filed to, as far as a run of filing recorded it.
    pub filed_to: Option<PathBuf>,
    /// What Hermes read from the attachment: the kind, amount and date of the
    /// first attachment that has any of them.
    pub recognised: Option<MailRecognised>,
}

/// The fields Hermes recognised on an attachment of a mail.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MailRecognised {
    pub kind: Option<String>,
    pub amount: Option<Amount>,
    pub date: Option<NaiveDate>,
}

use chrono::{DateTime, Utc};

use crate::model::{ContentHash, DocumentId, MailPlace};

/// A mail as the sync reads it from a server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewMail {
    /// SHA-256 of the raw RFC 822 message: the same mail under two labels
    /// has one hash.
    pub hash: ContentHash,
    pub place: MailPlace,
    pub message_id: Option<String>,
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
}

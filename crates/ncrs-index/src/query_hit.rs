use std::path::PathBuf;

use chrono::{DateTime, Utc};

use crate::{DocumentFields, FileStamp};

/// One document a query found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryHit {
    pub path: PathBuf,
    pub fields: DocumentFields,
    /// The index knows the file is gone.
    pub missing: bool,
    /// Size and date of the file when the index read it.
    pub stamp: Option<FileStamp>,
    /// The mail the file came from, when the file is the attachment of one.
    pub from_mail: Option<MailOrigin>,
}

/// The newest mail a file was an attachment of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailOrigin {
    /// The `From` header as the mail carried it.
    pub sender: String,
    pub sent_at: Option<DateTime<Utc>>,
}

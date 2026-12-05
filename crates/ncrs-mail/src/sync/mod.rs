//! Keeping the index equal to the mailboxes: reading new mails over IMAP, noticing mails the
//! server lost, and the actions on a mail. Mail text and attachment text go into the index; the
//! attachment bytes do not, the file is fetched when it is needed.

use std::fmt;
use std::time::Duration;

use chrono::{DateTime, Utc};
use ncrs_index::{DocumentId, IndexError};

use crate::error::MailError;

mod actions;
mod folder;
mod read_mail;
mod session;
mod special;
mod store;
mod watch;

pub use actions::{
    append_draft, append_sent, fetch_attachment, find_uid_by_message_id, mark_seen, move_to,
    restore, to_trash, trash_folder,
};
pub use folder::{sync_folder, sync_folder_at, SILENCE};
#[cfg(feature = "test-support")]
pub use session::open_session_plain;
pub use session::{open_session, ImapSession};
pub use special::{find_special_folder, list_selectable, SpecialFolder};
pub use watch::{watch, SyncEvent};

/// `true` stops the sync: the work in hand is finished or dropped and the connection closes.
pub type StopSignal = tokio::sync::watch::Receiver<bool>;

pub fn is_stopped(stop: &StopSignal) -> bool {
    *stop.borrow()
}

pub fn index_error(error: IndexError) -> MailError {
    MailError::Index(error.to_string())
}

/// How far the reading of one folder is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    pub folder: String,
    pub done: usize,
    pub total: usize,
}

/// What a run over a folder takes from outside: the time (the cut of `since`, the time a mail is
/// found gone), and who hears of every batch that was read.
pub struct RunOptions<'a> {
    pub now: DateTime<Utc>,
    /// How long the server may stay silent in a fetch before the run ends with `TimedOut`.
    pub silence: Duration,
    pub on_progress: &'a mut (dyn FnMut(Progress) + Send),
}

impl fmt::Debug for RunOptions<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RunOptions")
            .field("now", &self.now)
            .finish_non_exhaustive()
    }
}

/// An attachment whose text could not be read. The mail and the attachment are in the index, with
/// no text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachmentFailure {
    pub mail: DocumentId,
    pub file_name: String,
    pub reason: String,
}

/// What one run over a folder did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncReport {
    /// Mails that were not in the index before.
    pub added: usize,
    /// Mails the index knew already (by hash) that got a place in this folder.
    pub known: usize,
    /// Mails the server no longer has.
    pub gone: usize,
    /// Mails that were gone and came back.
    pub revived: usize,
    /// Mails the parser could not read; they are skipped.
    pub unreadable: usize,
    /// The server renumbered the folder, so every mail was matched again.
    pub uidvalidity_changed: bool,
    pub attachment_failures: Vec<AttachmentFailure>,
    /// The stop signal came before the run was done; the next run goes on from there.
    pub interrupted: bool,
}

impl SyncReport {
    pub fn changed(&self) -> bool {
        self.added > 0 || self.known > 0 || self.gone > 0 || self.revived > 0
    }
}

//! What the Index and AI pages show that the app knows and the config file
//! does not. The app fills it when something changes, not on every frame.

use std::collections::BTreeMap;
use std::path::PathBuf;

pub use ncrs_core::facts::{LoadedFacts, ReadFolderCoverage};

/// Where the sync of one mailbox stands.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum MailSyncState {
    /// Nothing to read; `new_mails` of the account says what arrived.
    #[default]
    Current,
    /// The first sync or a long one is running.
    Reading {
        done: u64,
        total: u64,
        minutes_left: Option<u32>,
    },
    /// Another mailbox goes first.
    WaitsFor(String),
    Failed(ncrs_mail::MailError),
}

/// What Hermes learns from the mail of one account.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum MailLearning {
    /// A new account, before its first sync.
    #[default]
    StartsAfterSync,
    HermesOff,
    ModelMissing,
    Running {
        since: String,
        proposals: u32,
        taken: u32,
        with_ok: u32,
        automatic: u32,
        new: u32,
        /// The own server the mail text goes to, if the model runs there.
        server: Option<String>,
    },
}

/// What the index holds of the learning of one mailbox, once Hermes has looked at its mail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailLearningCounts {
    /// The day learning began, worded.
    pub since: String,
    pub proposals: u32,
    pub taken: u32,
    pub with_ok: u32,
    pub automatic: u32,
    pub new: u32,
}

/// One folder of a mailbox as the Accounts page lists it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MailFolderFact {
    /// What the server calls the folder; the config lists it by this name.
    pub name: String,
    /// What the folder is called on screen.
    pub label: String,
    pub mails: u64,
}

/// What the index and the rules hold for one mailbox.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MailAccountFacts {
    pub id: String,
    pub mails: u64,
    pub with_attachments: u64,
    pub bytes: u64,
    /// The size of the attachments in the index, part of `bytes`.
    pub attachment_bytes: u64,
    /// The size of the mail text in the index, part of `bytes`.
    pub text_bytes: u64,
    pub new_mails: u64,
    /// The first day of the period, worded.
    pub since_day: Option<String>,
    /// When the last sync ended, worded.
    pub last_sync: Option<String>,
    pub sync: MailSyncState,
    /// Rules for mail from this account.
    pub rules: usize,
    /// Files that came from a mail of this account.
    pub filed_files: usize,
    pub learning: MailLearning,
    pub learning_counts: Option<MailLearningCounts>,
    /// The folders of the mailbox; empty while the app does not know the server's list.
    pub folders: Vec<MailFolderFact>,
    /// How many folders the server has; 0 while unknown.
    pub folders_total: usize,
}

/// The mailboxes as the Accounts and Index pages show them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MailFacts {
    pub accounts: Vec<MailAccountFacts>,
}

impl MailFacts {
    pub fn of(&self, id: &str) -> Option<&MailAccountFacts> {
        self.accounts.iter().find(|account| account.id == id)
    }

    pub fn mails(&self) -> u64 {
        self.accounts.iter().map(|account| account.mails).sum()
    }

    pub fn with_attachments(&self) -> u64 {
        self.accounts
            .iter()
            .map(|account| account.with_attachments)
            .sum()
    }

    pub fn bytes(&self) -> u64 {
        self.accounts.iter().map(|account| account.bytes).sum()
    }

    pub fn new_mails(&self) -> u64 {
        self.accounts.iter().map(|account| account.new_mails).sum()
    }
}

/// A model the user can load and remove again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelKind {
    Ocr,
    Ai,
}

/// How the AI stands, as the Index page words it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum AiState {
    #[default]
    Off,
    Missing,
    Downloading,
    Ready,
    OwnServer {
        model: String,
        /// Why the last request to the server failed, worded.
        failure: Option<String>,
    },
    /// An own server on another computer that was not agreed to yet.
    NotAllowed,
    Failed,
    NextStart,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DocumentsFacts {
    pub documents: u64,
    /// Documents the AI has read and sorted.
    pub understood: u64,
    /// Documents with a text are left for the AI and the index is not paused.
    pub work_left: bool,
    pub paused: bool,
    /// Files the index could not read.
    pub unreadable: usize,
    /// Locations whose folder cannot be reached right now.
    pub disconnected: Vec<PathBuf>,
    /// How many documents each read folder holds; empty without an index.
    pub folder_files: BTreeMap<PathBuf, usize>,
    pub ai: AiState,
    /// What the model in use is, worded: file name, memory and what it
    /// computes on, or why it failed. `None` while there is nothing to add to
    /// the state.
    pub ai_detail: Option<String>,
    /// The system brings a recognizer for scans and photos (macOS Vision).
    pub system_reads_scans: bool,
    /// Days after which unused Hermes chats are deleted; `None` never.
    pub chat_keep_days: Option<u32>,
    /// What the index and the rules hold per mailbox.
    pub mail: MailFacts,
}

/// What the Favourites page shows: the app keeps the list, the page reports
/// edits as actions.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FavouritesFacts {
    pub folders: Vec<PathBuf>,
    pub bar_shown: bool,
    /// The first and the last key of the five that open a favourite, when
    /// they are one run of keys; `None` when they are not.
    pub open_keys: Option<(String, String)>,
    /// The key that adds the current folder, when one is bound.
    pub add_key: Option<String>,
}

/// The last search of the Repos tab, for the Git page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LastRepoScan {
    pub at: std::time::SystemTime,
    pub repos: u64,
    pub millis: u64,
}

/// What the Git page shows of the Repos tab: the clock and the last search.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReposScanFacts {
    pub now: std::time::SystemTime,
    pub last: Option<LastRepoScan>,
}

impl Default for ReposScanFacts {
    fn default() -> Self {
        Self {
            now: std::time::UNIX_EPOCH,
            last: None,
        }
    }
}

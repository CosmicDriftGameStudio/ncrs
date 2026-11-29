//! What the chat understood from a typed message. Like a field of a
//! document, it is data: there is no variant that runs or deletes anything.

use std::fmt;

use ncrs_index::{DocumentFields, Kinds, RuleSpec};

use super::mail_condition::MailConditionRequest;
use super::mail_draft::DraftRequest;
use super::turn::{ChatTurn, SearchQuery};
use crate::error::AiError;
use crate::rules::{ContextDocument, Levels, Mismatch, Revision};
use crate::status::LocalModelStatus;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Schedule {
    Once,
    Always,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transfer {
    Copy,
    Move,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    ByMonth,
    ByYear,
    BySender,
    ByKind,
    Flat,
}

/// The `area` of a `change_structure` that is meant for every area.
pub const EVERY_AREA: &str = "*";

/// A part of a file name, taken from what the document says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameBlock {
    Year,
    Month,
    Day,
    Sender,
    Kind,
}

/// The characters a file name may be joined with.
pub const NAME_SEPARATORS: [char; 4] = ['_', '-', ' ', '.'];

/// How the file names are built: these blocks, joined by the separator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameSpec {
    pub blocks: Vec<NameBlock>,
    pub separator: char,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuestionKind {
    Sum,
    Deadline,
    Number,
    Date,
}

impl Order {
    /// The word the model and the eval rows use.
    pub fn word(self) -> &'static str {
        match self {
            Self::ByMonth => "by_month",
            Self::ByYear => "by_year",
            Self::BySender => "by_sender",
            Self::ByKind => "by_kind",
            Self::Flat => "flat",
        }
    }
}

impl NameBlock {
    pub fn word(self) -> &'static str {
        match self {
            Self::Year => "year",
            Self::Month => "month",
            Self::Day => "day",
            Self::Sender => "sender",
            Self::Kind => "kind",
        }
    }
}

/// What the user wants of the space on the drive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpaceAsk {
    /// "Why is the disk full?": measure and explain.
    Why,
    /// "Delete all the safe ones".
    DeleteSafe,
    /// "Clear away the merged worktrees".
    RemoveWorktrees,
    /// "Show me the overview": open the Platz tab.
    Overview,
}

impl SpaceAsk {
    /// The word the model and the eval rows use.
    pub fn word(self) -> &'static str {
        match self {
            Self::Why => "why",
            Self::DeleteSafe => "delete_safe",
            Self::RemoveWorktrees => "remove_worktrees",
            Self::Overview => "overview",
        }
    }
}

/// What is known of a folder when the model is asked to say something about
/// it: no content, only where it is, how big and when it changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderFacts {
    pub path: String,
    pub size_bytes: u64,
    /// A calendar date as the caller shows it; `None` when unknown.
    pub modified: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ChatIntent {
    TidyFolder {
        source: String,
        target: Option<String>,
        schedule: Option<Schedule>,
        transfer: Option<Transfer>,
    },
    ChangeStructure {
        area: String,
        scope: Option<String>,
        /// At least one of `order` and `name` is set.
        order: Option<Order>,
        name: Option<NameSpec>,
    },
    Undo,
    Search(SearchQuery),
    AskContent {
        question_kind: QuestionKind,
        sender: Option<String>,
        kind: Option<String>,
    },
    Explain {
        file: String,
    },
    /// "Open /Bank", "show me what is in Scans": look into one folder.
    OpenFolder {
        folder: String,
    },
    BulkMove {
        filter_kind: Option<String>,
        filter_sender: Option<String>,
        filter_year: Option<u16>,
        target: String,
    },
    /// Index into the turn's question options.
    Answer {
        choice: usize,
    },
    /// A greeting, thanks or "what can you do?": Hermes says what it does.
    SmallTalk,
    /// A question about the space on the drive, or a request to free it; the
    /// run itself always goes through the Platz tab and its confirm.
    Space(SpaceAsk),
    /// "Keep everything as it is", "never mind": nothing is to be changed.
    LeaveAsIs,
    Other,
}

pub trait ChatModel: Send + Sync + fmt::Debug {
    fn understand(&self, turn: &ChatTurn) -> Result<ChatIntent, AiError>;
    /// Like `understand`, for a turn that carries the file names of a folder;
    /// a server needs the agreement to file names for it.
    fn understand_file_names(&self, turn: &ChatTurn) -> Result<ChatIntent, AiError> {
        self.understand(turn)
    }
    /// The rule a described filing means; `documents` are what the model is
    /// shown of the archive.
    fn generate_rule(
        &self,
        description: &str,
        documents: &[ContextDocument],
        kinds: &Kinds,
    ) -> Result<RuleSpec, AiError>;
    /// The levels that wrote these paths, with the fields of each file.
    /// `folder_depth` is the number of folder levels every file of the folder
    /// has, when it is the same for all of them.
    fn recognize_levels(
        &self,
        files: &[(String, DocumentFields)],
        kinds: &Kinds,
        folder_depth: Option<usize>,
    ) -> Result<Levels, AiError>;
    /// The same question once more, after the answer `previous` did not write
    /// the paths of the files in `misfits`.
    fn recognize_levels_again(
        &self,
        files: &[(String, DocumentFields)],
        kinds: &Kinds,
        folder_depth: Option<usize>,
        previous: &Levels,
        misfits: &[Mismatch],
    ) -> Result<Levels, AiError>;
    /// The levels after the user's `sentence` about them: `previous` and the
    /// sentence go in, the changed levels come out.
    fn revise_levels(
        &self,
        files: &[(String, DocumentFields)],
        kinds: &Kinds,
        previous: &Levels,
        sentence: &str,
    ) -> Result<Revision, AiError>;
    /// One short sentence for each folder, in the order given, from its path,
    /// size and date only. The model only explains; what may be deleted is
    /// decided by code. A model that cannot do it says so with an error.
    fn describe_folders(&self, _folders: &[FolderFacts]) -> Result<Vec<String>, AiError> {
        Err(AiError::Model("this model does not describe folders"))
    }
    /// The text of a mail for the wish in `request`. The person reads and
    /// edits it before it is sent. A model that cannot do it says so with an
    /// error.
    fn draft_mail(&self, _request: &DraftRequest) -> Result<String, AiError> {
        Err(AiError::Model("this model does not write mails"))
    }
    /// The word that tells the mails of a sender that belong to a rule from
    /// the others, or `None` when there is none. A model that cannot do it
    /// says so with an error.
    fn propose_mail_condition(
        &self,
        _request: &MailConditionRequest,
    ) -> Result<Option<String>, AiError> {
        Err(AiError::Model("this model does not name mail conditions"))
    }
    /// Never blocks and never reads the disk.
    fn status(&self) -> LocalModelStatus;
    /// Looks for the model file again (after a download).
    fn refresh(&self);
}

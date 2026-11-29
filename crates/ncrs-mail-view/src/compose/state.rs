//! What the form remembers.

use std::path::PathBuf;

use iced::widget::text_editor;
use ncrs_ui_kit::mail_kit::DraftFocus;

use crate::source::{AddressHint, MailRef};
use crate::state::Mode;

/// The fields that take an address or a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    To,
    Cc,
    Bcc,
    Subject,
}

/// The mail that is answered, shown dim below the text and appended to it on sending.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Quote {
    pub header: String,
    pub body: String,
}

/// Why the server did not take the mail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SendFailureKind {
    PasswordRejected,
    SignInExpired,
    Unreachable(String),
    TooLarge,
    Rejected(String),
    AccountMissing,
    NoIndex,
    Interrupted,
    Other(String),
}

impl SendFailureKind {
    /// The account has to be opened in the settings to go on.
    pub fn needs_account(&self) -> bool {
        matches!(self, Self::PasswordRejected | Self::SignInExpired)
    }
}

/// How a send ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SendResult {
    Sent {
        at: i64,
        sent_folder: Option<String>,
    },
    NotSent {
        failure: SendFailureKind,
        draft_folder: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phase {
    Editing,
    Sending {
        done: u64,
        total: u64,
    },
    Sent {
        at: i64,
        folder: Option<String>,
    },
    NotSent {
        failure: SendFailureKind,
        draft_folder: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
    /// Put in by F5 in the other panel.
    pub by_f5: bool,
    /// The folder Hermes filed the file into, when the index knows the file as filed.
    pub filed_in: Option<String>,
}

/// The question when the form is left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ask {
    pub can_keep: bool,
    pub focus: DraftFocus,
}

/// The text field; a clone starts again from the text.
pub struct Editor(pub text_editor::Content);

impl Clone for Editor {
    fn clone(&self) -> Self {
        Self(text_editor::Content::with_text(&self.0.text()))
    }
}

impl std::fmt::Debug for Editor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Editor").finish_non_exhaustive()
    }
}

/// Words the kit holds by reference; `texts::refresh` keeps them current.
#[derive(Debug, Clone, Default)]
pub struct Shown {
    /// `(account, label)` of every account the mail can leave from.
    pub accounts: Vec<(String, String)>,
    /// `(name and count, address)` of the proposals.
    pub suggestions: Vec<(String, String)>,
    pub head_title: String,
    pub head_detail: String,
    /// What the head says while the form is edited, also shown above a send.
    pub form_title: String,
    pub form_detail: String,
    /// "{count} · together {size}".
    pub attachments_total: String,
    pub trouble: String,
    /// `(label, reason)` of the accounts the mail cannot leave from right now.
    pub unavailable: Vec<(String, String)>,
}

#[derive(Debug, Clone)]
pub struct Compose {
    /// The mail an answer belongs to; `None` for files sent by mail.
    pub reply_to: Option<MailRef>,
    /// The mode of the tab to go back to.
    pub back: Mode,
    pub account: String,
    pub to: String,
    pub cc: String,
    pub bcc: String,
    pub subject: String,
    pub show_cc: bool,
    pub editor: Editor,
    pub quote: Option<Quote>,
    pub attachments: Vec<Attachment>,
    pub in_reply_to: Option<String>,
    pub references: Vec<String>,
    pub replied_text: Option<String>,
    pub suggest_field: Field,
    pub suggestions: Vec<AddressHint>,
    pub suggestion_chosen: usize,
    /// Anything was typed, added or removed since the form opened or was saved.
    pub dirty: bool,
    pub phase: Phase,
    pub ask: Option<Ask>,
    /// The folder the draft was put in by "Als Entwurf".
    pub draft_saved_in: Option<String>,
    pub shown: Shown,
}

impl Compose {
    pub fn new(back: Mode) -> Self {
        Self {
            reply_to: None,
            back,
            account: String::new(),
            to: String::new(),
            cc: String::new(),
            bcc: String::new(),
            subject: String::new(),
            show_cc: false,
            editor: Editor(text_editor::Content::new()),
            quote: None,
            attachments: Vec::new(),
            in_reply_to: None,
            references: Vec::new(),
            replied_text: None,
            suggest_field: Field::To,
            suggestions: Vec::new(),
            suggestion_chosen: 0,
            dirty: false,
            phase: Phase::Editing,
            ask: None,
            draft_saved_in: None,
            shown: Shown::default(),
        }
    }

    pub fn text(&self) -> String {
        self.editor.0.text().trim_end().to_owned()
    }

    pub fn has_text(&self) -> bool {
        !self.text().trim().is_empty()
    }

    pub fn attachments_size(&self) -> u64 {
        self.attachments
            .iter()
            .fold(0, |sum, file| sum.saturating_add(file.size))
    }

    pub fn is_reply(&self) -> bool {
        self.reply_to.is_some()
    }

    /// The form takes edits: nothing is going out and nothing went out.
    pub fn is_open_for_edits(&self) -> bool {
        matches!(self.phase, Phase::Editing | Phase::NotSent { .. })
    }

    pub fn is_sending(&self) -> bool {
        matches!(self.phase, Phase::Sending { .. })
    }

    pub fn is_sent(&self) -> bool {
        matches!(self.phase, Phase::Sent { .. })
    }
}

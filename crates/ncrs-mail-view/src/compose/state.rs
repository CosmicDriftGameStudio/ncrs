//! What the form remembers.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use iced::widget::text_editor;
use ncrs_ui_kit::mail_kit::DraftFocus;

pub use super::addresses::Recipient;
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

    /// Sending again changes nothing until the account or the mail is changed.
    pub fn retry_cannot_help(&self) -> bool {
        self.needs_account() || matches!(self, Self::TooLarge)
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
        draft: Option<ncrs_mail::DraftRef>,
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

/// One account of the "Von" list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountChoice {
    pub account: String,
    pub chip: String,
    pub address: String,
    pub provider: String,
    /// The short word why the account does not work; empty when it works.
    pub trouble: String,
}

/// Words the kit holds by reference; `texts::refresh` keeps them current.
#[derive(Debug, Clone, Default)]
pub struct Shown {
    /// Every account the mail can leave from.
    pub accounts: Vec<AccountChoice>,
    /// `(name and count, address)` of the proposals.
    pub suggestions: Vec<(String, String)>,
    pub head_title: String,
    /// Dim, after the title, when the send state has a row of its own.
    pub head_after_title: String,
    /// The coloured words after the title: the state of the send.
    pub head_status: String,
    pub head_detail: String,
    /// Dim, at the right end of the head.
    pub head_right: String,
    /// "{count} · together {size}".
    pub attachments_total: String,
    /// `(label, reason)` of the accounts the mail cannot leave from right now.
    pub unavailable: Vec<(String, String)>,
    pub hint_keys: String,
    pub hint_drafts: String,
}

static NEXT_FORM_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone)]
pub struct Compose {
    /// The mail an answer belongs to; `None` for files sent by mail.
    pub reply_to: Option<MailRef>,
    /// The mode of the tab to go back to.
    pub back: Mode,
    pub account: String,
    /// The recipients that are chips already.
    pub to: Vec<Recipient>,
    /// What is typed in the "An" input and is no chip yet.
    pub to_input: String,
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
    /// Counts every edit, so a saved draft can tell whether the form changed while it was on its way.
    pub revision: u64,
    /// Tells this form from every other one opened in the session, so the answer of a save
    /// started in a form that is gone is not taken by the next one.
    pub form_id: u64,
    pub phase: Phase,
    pub ask: Option<Ask>,
    /// The folder the draft was put in by "Als Entwurf".
    pub draft_saved_in: Option<String>,
    /// The draft on the server that the next save replaces and a send removes.
    pub draft: Option<ncrs_mail::DraftRef>,
    /// When the draft was made, for the head and the not-sent box.
    pub draft_at: Option<std::time::SystemTime>,
    /// The list of accounts of the "Von" field is open.
    pub from_open: bool,
    pub shown: Shown,
}

impl Compose {
    pub fn new(back: Mode) -> Self {
        Self {
            reply_to: None,
            back,
            account: String::new(),
            to: Vec::new(),
            to_input: String::new(),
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
            revision: 0,
            form_id: NEXT_FORM_ID.fetch_add(1, Ordering::Relaxed),
            phase: Phase::Editing,
            ask: None,
            draft_saved_in: None,
            draft: None,
            draft_at: None,
            from_open: false,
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

    /// The key hint under the form; a sent mail has nothing left to do with keys.
    pub fn key_hint(&self) -> &str {
        if self.is_sent() {
            ""
        } else {
            self.shown.hint_keys.as_str()
        }
    }

    /// Where the draft lies; once the mail is sent there is no draft to point to.
    pub fn drafts_hint(&self) -> &str {
        if self.is_sent() {
            ""
        } else {
            self.shown.hint_drafts.as_str()
        }
    }
}

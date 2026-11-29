//! What the mail tab remembers: the mailboxes, the list, the cursor and what lies over them.

use std::collections::HashMap;
use std::path::PathBuf;

use ncrs_index::DocumentId;
use ncrs_ui_kit::confirm::ConfirmFocus;

use crate::compose::Compose;
use crate::message::{Done, Scope};
use crate::source::{
    AccountState, MailBody, MailItem, MailRef, Mailbox, SourceError, SyncProgress,
};
use crate::texts::Shown;

/// The question before mails go to the trash: the marked ones, or the one under the cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteAsk {
    pub mails: Vec<MailRef>,
    /// Subject of the first mail.
    pub subject: String,
    pub account_label: String,
    pub focus: ConfirmFocus,
}

/// What F5 found in the folder: files that carry the name of an attachment already.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveConflict {
    pub mail: MailRef,
    /// The parts that go to the folder.
    pub parts: Vec<String>,
    /// The files that are there already.
    pub existing: Vec<PathBuf>,
    /// The parts whose file is there already and still wait for an answer.
    pub clashing_parts: Vec<String>,
    /// The files the user chose to replace so far.
    pub replace: Vec<PathBuf>,
    /// The parts the user chose to skip so far.
    pub skipped: Vec<String>,
    /// The next answer holds for every file that is left.
    pub for_all: bool,
}

/// What the entries of the menu over the list stand for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickerPurpose {
    /// The folders these mails can be moved to: those of their own account.
    Move(Vec<MailRef>),
    /// Cancel, keep the old file or replace it: a file with the name of an attachment is already there.
    SaveConflict(SaveConflict),
    /// A file came and left by mail: which of its mails to show.
    WhichMail(Vec<MailRef>),
}

/// The last delete or move, which ⌘Z takes back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Undo {
    pub what: Done,
    /// The mails that left their folder, as far as the server said yes; each `folder` is the
    /// one it came from.
    pub mails: Vec<MailRef>,
    /// Where they lie now; `None` for the trash.
    pub now_in: Option<String>,
}

/// The menu over the list. The entries are `(key, label)`: a folder, a choice or a mail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MovePicker {
    pub purpose: PickerPurpose,
    pub folders: Vec<(String, String)>,
    pub cursor: usize,
}

/// The keys of the entries of a [`PickerPurpose::SaveConflict`] menu.
pub const CONFLICT_CANCEL: &str = "cancel";
pub const CONFLICT_SKIP: &str = "skip";
pub const CONFLICT_REPLACE: &str = "replace";
/// Switches "for all files" on or off; the menu stays open.
pub const CONFLICT_ALL: &str = "all";
/// The number of choices before the "for all files" entry, which is the place of that entry.
pub const CONFLICT_CHOICES: usize = 3;

/// Which of the two panels takes the arrow keys: the list or the mail in the other panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pane {
    #[default]
    List,
    Preview,
}

/// The menu of a mail row, open over the list: the entry the cursor is on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RowMenu {
    pub cursor: usize,
    /// Where the row the menu belongs to lies in the window, once the list was measured.
    pub row: Option<iced::Rectangle>,
}

/// What the status bar says about a call that did not work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// The account is out of reach: nothing is queued.
    Offline {
        account_label: String,
    },
    Source(SourceError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// The list with the preview in the other panel.
    #[default]
    List,
    /// One mail read big, in a tab of its own.
    Reading,
    /// The form that writes a mail, in place of the panels.
    Compose,
}

#[derive(Debug, Clone)]
pub struct State {
    pub mode: Mode,
    pub scope: Scope,
    pub mailboxes: Vec<Mailbox>,
    /// The mailboxes could not be read because the index does not exist yet.
    pub no_index: bool,
    pub items: Vec<MailItem>,
    pub cursor: usize,
    /// The mail that gets the cursor once the list is there.
    pub pending_cursor: Option<DocumentId>,
    pub body: Option<MailBody>,
    /// The text of a deleted mail is shown only after the user asked for it.
    pub stored_shown: bool,
    pub generation: u64,
    /// Counts the retries: a sync that gave up starts again when the number changes.
    pub watch_round: u32,
    pub loading: bool,
    pub account_states: HashMap<String, AccountState>,
    pub sync: Option<SyncProgress>,
    /// Mails the filing moved by itself today.
    pub filed_today: usize,
    /// When a sync last brought something into the folders.
    pub synced_at: Option<std::time::SystemTime>,
    pub confirm: Option<DeleteAsk>,
    pub move_picker: Option<MovePicker>,
    pub filing: Option<crate::update::FilingAsk>,
    pub filing_round: u64,
    pub target_pick: Option<crate::update::TargetPick>,
    pub row_menu: Option<RowMenu>,
    /// Esc leaves the mail read big for the list it was opened from.
    pub back_to_list: bool,
    /// The row of "Frühere Mails" that Enter opens on the page of a mail read big.
    pub earlier_cursor: usize,
    pub focus: Pane,
    /// The mails marked with Space, in the order they were marked.
    pub marked: Vec<DocumentId>,
    pub failure: Option<Failure>,
    /// What the status bar says about a call that worked, until the next key.
    pub notice: Option<String>,
    pub compose: Option<Compose>,
    /// Answers that did not go out, until they are sent or opened.
    pub outbox: Vec<crate::compose::Outbox>,
    pub shown: Shown,
    pub undo: Option<Undo>,
    /// The mail read big shows its source instead of the text.
    pub show_source: bool,
    /// The mail whose remote images were loaded once.
    pub images_once: Option<DocumentId>,
    /// Senders (addresses) whose remote images load without asking.
    pub images_always: Vec<String>,
}

impl State {
    pub fn new(scope: Scope, mode: Mode) -> Self {
        Self {
            mode,
            scope,
            mailboxes: Vec::new(),
            no_index: false,
            items: Vec::new(),
            cursor: 0,
            pending_cursor: None,
            body: None,
            earlier_cursor: 0,
            stored_shown: false,
            generation: 0,
            notice: None,
            watch_round: 0,
            loading: false,
            account_states: HashMap::new(),
            sync: None,
            filed_today: 0,
            synced_at: None,
            confirm: None,
            move_picker: None,
            filing: None,
            filing_round: 0,
            target_pick: None,
            row_menu: None,
            back_to_list: false,
            focus: Pane::List,
            marked: Vec::new(),
            failure: None,
            compose: None,
            outbox: Vec::new(),
            shown: Shown::default(),
            undo: None,
            show_source: false,
            images_once: None,
            images_always: Vec::new(),
        }
    }

    pub fn scope(&self) -> &Scope {
        &self.scope
    }

    pub fn items(&self) -> &[MailItem] {
        &self.items
    }

    pub fn synced_at(&self) -> Option<std::time::SystemTime> {
        self.synced_at
    }

    pub fn mailboxes(&self) -> &[Mailbox] {
        &self.mailboxes
    }

    pub fn earlier_cursor(&self) -> usize {
        self.earlier_cursor
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn current(&self) -> Option<&MailItem> {
        self.items.get(self.cursor)
    }

    pub fn body(&self) -> Option<&MailBody> {
        self.body.as_ref()
    }

    pub fn compose(&self) -> Option<&Compose> {
        self.compose.as_ref()
    }

    pub fn marked(&self) -> &[DocumentId] {
        &self.marked
    }

    pub fn is_marked(&self, id: DocumentId) -> bool {
        self.marked.contains(&id)
    }

    pub fn focus(&self) -> Pane {
        self.focus
    }

    /// What F5, F6 and F8 act on: the marked mails that are in the list, else the one under
    /// the cursor.
    pub fn targets(&self) -> Vec<&MailItem> {
        let marked: Vec<&MailItem> = self
            .items
            .iter()
            .filter(|item| self.marked.contains(&item.id))
            .collect();
        if marked.is_empty() {
            self.current().into_iter().collect()
        } else {
            marked
        }
    }

    pub fn is_reading(&self) -> bool {
        self.mode == Mode::Reading
    }

    pub fn is_loading(&self) -> bool {
        self.loading
    }

    pub fn confirm(&self) -> Option<&DeleteAsk> {
        self.confirm.as_ref()
    }

    pub fn filing(&self) -> Option<&crate::update::FilingAsk> {
        self.filing.as_ref()
    }

    pub fn target_pick(&self) -> Option<&crate::update::TargetPick> {
        self.target_pick.as_ref()
    }

    pub fn move_picker(&self) -> Option<&MovePicker> {
        self.move_picker.as_ref()
    }

    pub fn row_menu(&self) -> Option<&RowMenu> {
        self.row_menu.as_ref()
    }

    pub fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    pub fn failure(&self) -> Option<&Failure> {
        self.failure.as_ref()
    }

    pub fn filed_today(&self) -> usize {
        self.filed_today
    }

    pub fn sync(&self) -> Option<&SyncProgress> {
        self.sync.as_ref()
    }

    /// How the account stands: what a failed call said wins over what the mailbox list said.
    pub fn account_state(&self, account: &str) -> AccountState {
        self.account_states
            .get(account)
            .cloned()
            .unwrap_or_else(|| {
                self.mailboxes
                    .iter()
                    .find(|mailbox| mailbox.account == account)
                    .map(|mailbox| mailbox.state.clone())
                    .unwrap_or_default()
            })
    }

    /// The accounts the list shows mail of.
    pub fn scope_accounts(&self) -> Vec<&str> {
        match &self.scope {
            Scope::AllInboxes => {
                let mut accounts: Vec<&str> = Vec::new();
                for mailbox in self.mailboxes.iter().filter(|mailbox| mailbox.is_inbox) {
                    if !accounts.contains(&mailbox.account.as_str()) {
                        accounts.push(&mailbox.account);
                    }
                }
                accounts
            }
            Scope::Folder { account, .. } => vec![account.as_str()],
        }
    }

    /// The first account of the scope that is out of reach.
    pub fn trouble(&self) -> Option<(String, AccountState)> {
        self.scope_accounts().into_iter().find_map(|account| {
            let state = self.account_state(account);
            (!state.is_ready()).then(|| (account.to_owned(), state))
        })
    }

    pub fn unread_total(&self) -> usize {
        self.items.iter().filter(|item| item.unread).count()
    }

    pub fn mailbox_of(&self, account: &str, folder: &str) -> Option<&Mailbox> {
        self.mailboxes
            .iter()
            .find(|mailbox| mailbox.account == account && mailbox.folder == folder)
    }

    /// The places the mailbox list offers, in the order it shows them: all inboxes first.
    pub fn scopes(&self) -> Vec<Scope> {
        let mut scopes = vec![Scope::AllInboxes];
        scopes.extend(self.mailboxes.iter().map(|mailbox| Scope::Folder {
            account: mailbox.account.clone(),
            folder: mailbox.folder.clone(),
        }));
        scopes
    }
}

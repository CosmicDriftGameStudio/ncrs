//! What the mail tab remembers: the mailboxes, the list, the cursor and what lies over them.

use std::collections::HashMap;

use ncrs_index::DocumentId;
use ncrs_ui_kit::confirm::ConfirmFocus;

use crate::compose::Compose;
use crate::message::Scope;
use crate::source::{
    AccountState, MailBody, MailItem, MailRef, Mailbox, SourceError, SyncProgress,
};
use crate::texts::Shown;

/// The question before a mail goes to the trash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteAsk {
    pub mail: MailRef,
    pub subject: String,
    pub account_label: String,
    pub focus: ConfirmFocus,
}

/// The folders a mail can be moved to: those of its own account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MovePicker {
    pub mail: MailRef,
    /// `(folder, label)`.
    pub folders: Vec<(String, String)>,
    pub cursor: usize,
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
    pub confirm: Option<DeleteAsk>,
    pub move_picker: Option<MovePicker>,
    pub row_menu: Option<RowMenu>,
    pub boxes_open: bool,
    pub boxes_cursor: usize,
    pub failure: Option<Failure>,
    /// What the status bar says about a call that worked, until the next key.
    pub notice: Option<String>,
    pub compose: Option<Compose>,
    pub shown: Shown,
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
            stored_shown: false,
            generation: 0,
            notice: None,
            watch_round: 0,
            loading: false,
            account_states: HashMap::new(),
            sync: None,
            confirm: None,
            move_picker: None,
            row_menu: None,
            boxes_open: false,
            boxes_cursor: 0,
            failure: None,
            compose: None,
            shown: Shown::default(),
        }
    }

    pub fn scope(&self) -> &Scope {
        &self.scope
    }

    pub fn items(&self) -> &[MailItem] {
        &self.items
    }

    pub fn mailboxes(&self) -> &[Mailbox] {
        &self.mailboxes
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

    pub fn is_reading(&self) -> bool {
        self.mode == Mode::Reading
    }

    pub fn is_loading(&self) -> bool {
        self.loading
    }

    pub fn confirm(&self) -> Option<&DeleteAsk> {
        self.confirm.as_ref()
    }

    pub fn move_picker(&self) -> Option<&MovePicker> {
        self.move_picker.as_ref()
    }

    pub fn row_menu(&self) -> Option<&RowMenu> {
        self.row_menu.as_ref()
    }

    pub fn boxes_open(&self) -> bool {
        self.boxes_open
    }

    pub fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    pub fn failure(&self) -> Option<&Failure> {
        self.failure.as_ref()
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

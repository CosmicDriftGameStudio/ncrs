//! What the mail tab remembers: the mailboxes, the list, the cursor and what lies over them.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use ncrs_index::DocumentId;
use ncrs_ui_kit::page::keys::KeyMode as PageKeyMode;
use ncrs_ui_kit::page::list_model::Stop;
use ncrs_ui_kit::page::list_page::ListPage;
use ncrs_ui_kit::page::question::Question;
use ncrs_ui_kit::theme::size;

use crate::compose::Compose;
use crate::message::{Done, Message, Scope};
use crate::shortcuts::KeyMode;
use crate::source::{
    AccountState, MailBody, MailItem, MailRef, Mailbox, SourceError, SyncProgress,
};
use crate::texts::Shown;
use crate::update::LIST_ID;

/// The question before mails go to the trash: the marked ones, or the one under the cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteAsk {
    pub mails: Vec<MailRef>,
    /// Subject of the first mail.
    pub subject: String,
    pub account_label: String,
    pub question: Question,
    pub purpose: ConfirmPurpose,
}

/// What the question stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfirmPurpose {
    Delete,
    /// F5: the attachments of these mails go into the folder of the other panel.
    SaveAttachments(SaveAsk),
}

/// The attachments F5 is about to hand over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveAsk {
    pub folder: PathBuf,
    /// How many files the folder gets.
    pub files: usize,
    /// The parts to fetch of the one mail; empty for every attachment of every mail asked for.
    pub parts: Vec<String>,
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

#[derive(Debug)]
pub struct State {
    pub mode: Mode,
    pub scope: Scope,
    pub mailboxes: Vec<Mailbox>,
    /// The mailboxes could not be read because the index does not exist yet.
    pub no_index: bool,
    pub items: Vec<MailItem>,
    /// Counts the changes of `items`, so what is built from them is built once.
    pub items_revision: u64,
    /// The rows with their cursor and marks, the filter and the menu of a row.
    pub page: ListPage<DocumentId, Message>,
    /// The mails the filter leaves in the list, and their places in `items`.
    pub stops: Vec<Stop<DocumentId>>,
    pub shown_rows: Vec<usize>,
    /// Why the list could not be read.
    pub list_failed: Option<SourceError>,
    /// The mail whose text was asked for, so `body` belongs to it.
    pub asked_for: Option<DocumentId>,
    pub body: Option<MailBody>,
    /// The text of a deleted mail is shown only after the user asked for it.
    pub stored_shown: bool,
    pub generation: u64,
    /// The accounts whose entry in `account_states` comes from the background sync; the list of
    /// mailboxes does not wipe those.
    pub watch_states: HashSet<String>,
    pub loading: bool,
    pub account_states: HashMap<String, AccountState>,
    pub sync: Option<SyncProgress>,
    /// When the first progress of the running sync came in; the rate of the estimate starts here.
    pub sync_started: Option<std::time::SystemTime>,
    /// Mails the filing moved by itself today.
    pub filed_today: usize,
    /// What the last run of the plan filed, and when it ended.
    pub filed_by_plan: Option<(usize, std::time::SystemTime)>,
    /// When a sync last brought something into the folders.
    pub synced_at: Option<std::time::SystemTime>,
    pub confirm: Option<DeleteAsk>,
    pub move_picker: Option<MovePicker>,
    pub filing: Option<crate::update::FilingAsk>,
    pub filing_round: u64,
    pub target_pick: Option<crate::update::TargetPick>,
    /// Esc leaves the mail read big for the list it was opened from.
    pub back_to_list: bool,
    /// The row of "Frühere Mails" that Enter opens on the page of a mail read big.
    pub earlier_cursor: usize,
    pub focus: Pane,
    /// The mail under the cursor is open in the other panel, which shows it instead of its files.
    pub preview_open: bool,
    /// The attachment the arrow keys are on while the preview has the focus.
    pub attachment_cursor: usize,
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
            items_revision: 0,
            page: ListPage::new(LIST_ID, size::MAIL_ROW + 1.0),
            stops: Vec::new(),
            shown_rows: Vec::new(),
            list_failed: None,
            asked_for: None,
            body: None,
            earlier_cursor: 0,
            stored_shown: false,
            generation: 0,
            notice: None,
            watch_states: HashSet::new(),
            loading: false,
            account_states: HashMap::new(),
            sync: None,
            sync_started: None,
            filed_today: 0,
            filed_by_plan: None,
            synced_at: None,
            confirm: None,
            move_picker: None,
            filing: None,
            filing_round: 0,
            target_pick: None,
            back_to_list: false,
            focus: Pane::List,
            preview_open: false,
            attachment_cursor: 0,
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

    /// A tab that starts over keeps what the user cannot get back: the open form (with a send
    /// that is still running, whose result lands in it), the outbox and the undo.
    pub fn take_over_unsent(&mut self, previous: State) {
        self.outbox.extend(previous.outbox);
        self.undo = previous.undo;
        if self.compose.is_none() {
            if let Some(mut form) = previous.compose {
                form.back = self.mode;
                self.compose = Some(form);
                self.mode = Mode::Compose;
            }
        }
    }

    pub fn items(&self) -> &[MailItem] {
        &self.items
    }

    /// How many mails of the list Hermes has in this state; what the hint row over the list counts.
    pub fn count_with_status(&self, status: ncrs_ui_kit::hermes_state::HermesFileState) -> usize {
        self.items
            .iter()
            .filter(|item| item.status == Some(status))
            .count()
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

    pub const fn page(&self) -> &ListPage<DocumentId, Message> {
        &self.page
    }

    /// The place in `items` of the mail under the cursor.
    pub fn current_place(&self) -> Option<usize> {
        self.shown_rows
            .get(self.page.list().index(&self.stops))
            .copied()
    }

    pub fn current(&self) -> Option<&MailItem> {
        self.items.get(self.current_place()?)
    }

    /// After `items` changed.
    pub fn items_changed(&mut self) {
        self.items_revision += 1;
        self.rebuild_stops();
    }

    /// The rows the filter leaves: it looks at the sender, the subject, the account and the
    /// second line.
    pub fn rebuild_stops(&mut self) {
        let filter = self.page.filter().trim().to_lowercase();
        let matches = |item: &MailItem| {
            filter.is_empty()
                || [
                    &item.sender,
                    &item.subject,
                    &item.account_label,
                    &item.detail,
                ]
                .iter()
                .any(|text| text.to_lowercase().contains(&filter))
        };
        self.shown_rows.clear();
        self.stops.clear();
        for (place, item) in self.items.iter().enumerate() {
            if matches(item) {
                self.shown_rows.push(place);
                self.stops.push(stop_of(item.id));
            }
        }
        self.page.settle(&self.stops);
    }

    pub fn body(&self) -> Option<&MailBody> {
        self.body.as_ref()
    }

    /// The text of the mail `id`, once it is there.
    pub fn body_of(&self, id: DocumentId) -> Option<&MailBody> {
        self.body.as_ref().filter(|_| self.asked_for == Some(id))
    }

    pub fn compose(&self) -> Option<&Compose> {
        self.compose.as_ref()
    }

    pub fn is_marked(&self, id: DocumentId) -> bool {
        self.page.list().is_on(&stop_of(id)) == Some(true)
    }

    /// The marked mails, also those the filter hides.
    pub fn marked_count(&self) -> usize {
        self.items
            .iter()
            .filter(|item| self.is_marked(item.id))
            .count()
    }

    /// What has the keyboard.
    pub fn key_mode(&self) -> KeyMode {
        let over = |page| KeyMode {
            page,
            ..KeyMode::LIST
        };
        if let Some(form) = &self.compose {
            return if form.ask.is_some() {
                over(PageKeyMode::Question)
            } else {
                KeyMode {
                    form: true,
                    proposals: !form.suggestions.is_empty(),
                    ..over(PageKeyMode::Text)
                }
            };
        }
        if self.confirm.is_some() {
            return over(PageKeyMode::Question);
        }
        if self.target_pick.is_some() {
            return over(PageKeyMode::Menu);
        }
        if self.filing.is_some() {
            return KeyMode {
                plan: true,
                ..over(PageKeyMode::Menu)
            };
        }
        match self.move_picker.as_ref().map(|picker| &picker.purpose) {
            Some(PickerPurpose::SaveConflict(_)) => over(PageKeyMode::Question),
            Some(_) => over(PageKeyMode::Menu),
            None => over(self.page.mode()),
        }
    }

    pub fn focus(&self) -> Pane {
        self.focus
    }

    /// The app moves the keys between the panels; the state follows them.
    pub fn set_focus(&mut self, focus: Pane) {
        self.focus = focus;
    }

    pub fn preview_open(&self) -> bool {
        self.preview_open
    }

    /// The other panel shows mail: the preview, or the plan of "Einsortieren…". Otherwise it is
    /// a file panel.
    pub fn other_side_shown(&self) -> bool {
        self.mode == Mode::List
            && self.compose.is_none()
            && (self.preview_open || self.filing.is_some())
    }

    pub fn attachment_cursor(&self) -> usize {
        self.attachment_cursor
    }

    /// What F5, F6 and F8 act on: the marked mails that are in the list, else the one under
    /// the cursor.
    pub fn targets(&self) -> Vec<&MailItem> {
        let marked: Vec<&MailItem> = self
            .items
            .iter()
            .filter(|item| self.is_marked(item.id))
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

    /// Also before the first list is asked for: the mailboxes are read first.
    pub fn is_loading(&self) -> bool {
        self.loading || (self.generation == 0 && self.list_failed.is_none())
    }

    pub fn confirm(&self) -> Option<&DeleteAsk> {
        self.confirm.as_ref()
    }

    pub fn filing(&self) -> Option<&crate::update::FilingAsk> {
        self.filing.as_ref()
    }

    /// A delete or move can be taken back.
    pub fn can_undo(&self) -> bool {
        self.undo.is_some()
    }

    pub fn target_pick(&self) -> Option<&crate::update::TargetPick> {
        self.target_pick.as_ref()
    }

    pub fn move_picker(&self) -> Option<&MovePicker> {
        self.move_picker.as_ref()
    }

    pub fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    pub fn failure(&self) -> Option<&Failure> {
        self.failure.as_ref()
    }

    pub fn filed_by_plan(&self) -> Option<(usize, std::time::SystemTime)> {
        self.filed_by_plan
    }

    pub fn filed_today(&self) -> usize {
        self.filed_today
    }

    pub fn sync(&self) -> Option<&SyncProgress> {
        self.sync.as_ref()
    }

    /// Minutes the running sync still needs at the rate it has had so far; None until mails
    /// came in and some time has passed.
    pub fn sync_minutes_left(&self, now: std::time::SystemTime) -> Option<u32> {
        let sync = self.sync.as_ref()?;
        let elapsed = now.duration_since(self.sync_started?).ok()?.as_secs();
        minutes_left(sync.done, sync.of, elapsed)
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

    /// The first of `sources` that reads a folder the list shows: its own folder, or any inbox
    /// when the list shows all inboxes.
    pub fn plan_among<'s>(
        &self,
        sources: impl IntoIterator<Item = &'s ncrs_intake::MailSortSource>,
    ) -> Option<&'s ncrs_intake::MailSortSource> {
        sources.into_iter().find(|source| match &self.scope {
            Scope::Folder { account, folder } => {
                source.account == *account && source.folder == *folder
            }
            Scope::AllInboxes => self.mailboxes.iter().any(|mailbox| {
                mailbox.is_inbox
                    && mailbox.account == source.account
                    && mailbox.folder == source.folder
            }),
        })
    }

    /// The first account of the scope that is out of reach.
    pub fn trouble(&self) -> Option<(String, AccountState)> {
        self.scope_accounts().into_iter().find_map(|account| {
            let state = self.account_state(account);
            (!state.is_ready()).then(|| (account.to_owned(), state))
        })
    }

    /// The trouble of the account of the mail under the cursor, not of another account of the scope.
    pub fn trouble_of_current_mail(&self) -> Option<(String, AccountState)> {
        let account = &self.current()?.account;
        let state = self.account_state(account);
        (!state.is_ready()).then(|| (account.clone(), state))
    }

    pub fn unread_total(&self) -> usize {
        self.items.iter().filter(|item| item.unread).count()
    }

    /// The unread mails of the shown place as the mailbox counts say it, the number the list head shows.
    pub fn scope_unread(&self) -> usize {
        match &self.scope {
            Scope::AllInboxes => self
                .mailboxes
                .iter()
                .filter(|mailbox| mailbox.is_inbox)
                .map(|mailbox| mailbox.unread)
                .sum(),
            Scope::Folder { account, folder } => self
                .mailbox_of(account, folder)
                .map_or(0, |mailbox| mailbox.unread),
        }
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

/// The row of a mail: it starts unmarked.
const fn stop_of(id: DocumentId) -> Stop<DocumentId> {
    Stop::row(id, 0, Some(false))
}

/// The minutes still to go when `done` of `total` took `elapsed_seconds`, at least one.
pub fn minutes_left(done: usize, total: usize, elapsed_seconds: u64) -> Option<u32> {
    if done == 0 || done >= total || elapsed_seconds == 0 {
        return None;
    }
    let remaining = u64::try_from(total - done).ok()?;
    let rate_base = u64::try_from(done).ok()?;
    let seconds = remaining
        .saturating_mul(elapsed_seconds)
        .checked_div(rate_base)?;
    u32::try_from((seconds + 30).checked_div(60)?.max(1)).ok()
}

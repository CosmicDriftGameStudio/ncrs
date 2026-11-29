//! The mail tab: the mailboxes of every account, a mail list with the preview in the other panel,
//! a mail read in full with its attachments. The connection itself lives in `ncrs-mail`; this
//! crate only knows the [`MailSource`] port the app plugs it into.

mod action;
mod compose;
mod ctx;
mod live;
mod menu;
mod message;
mod shortcuts;
mod source;
mod state;
mod texts;
mod update;
mod view;

pub use action::Action;
pub use compose::{
    compose_facts, open_files, run_send, sending, set_compose_text, start_files, Compose,
    ComposeFacts, Field as ComposeField, Message as ComposeMessage, Phase as ComposePhase,
    SendFailureKind, SendResult,
};
pub use ctx::{Ctx, ViewCtx};
pub use live::LiveSource;
pub use menu::{menu_items, MenuItem};
pub use message::{Done, Message, RowEntry, Scope};
pub use shortcuts::{
    commands, mail_key, message_of_command, KeyMode, MailKeys, MailKeysError, Shortcut,
};
pub use source::{
    AccountState, AddressHint, AttachmentItem, AttachmentProblem, EarlierMail, FilingFacts,
    FilingSuggestion, MailBody, MailEvent, MailFiling, MailItem, MailRef, MailSource, Mailbox,
    Recognized, SourceError, SyncProgress,
};
pub use state::{
    DeleteAsk, Failure, Mode, MovePicker, Pane, PickerPurpose, RowMenu, SaveConflict, State, Undo,
    CONFLICT_ALL, CONFLICT_CHOICES, CONFLICT_KEEP_BOTH, CONFLICT_REPLACE, CONFLICT_SKIP,
};
pub use texts::{source_error_text, state_word};
pub use update::{
    list_job, open, open_reading, run_job, sender_address, subscription, update, FilingAsk,
    FilingOption, FilingRow, Job, Outcome, LIST_ID, PREVIEW_ID, READ_ID,
};
pub use view::{tab_title, view};

//! The mail tab: the mailboxes of every account, a mail list with the preview in the other panel,
//! a mail read in full with its attachments. The connection itself lives in `ncrs-mail`; this
//! crate only knows the [`MailSource`] port the app plugs it into.

mod action;
mod background;
mod compose;
mod ctx;
mod live;
mod menu;
mod message;
mod save;
mod shortcuts;
mod source;
mod state;
mod texts;
mod update;
mod view;

pub use action::Action;
pub use background::{failure_word, keep_failures, sync, sync_keys, SyncKey};
pub use compose::{
    open_files, outbox_words, run_send, sending, start_files, status_words as compose_status_words,
    unsent_drafts, Compose, Field as ComposeField, Message as ComposeMessage, Outbox, OutboxWords,
    Phase as ComposePhase, SendFailureKind, SendResult,
};
pub use ctx::{Ctx, FilingTarget, ViewCtx};
pub use live::LiveSource;
pub use menu::{menu_items, MenuItem};
pub use message::{Done, Message, RowEntry, Scope, TargetPickMessage};
pub use save::save_attachments;
pub use shortcuts::{
    commands, mail_key, message_of_command, KeyMode, MailKeys, MailKeysError, Shortcut,
};
pub use source::{
    AccountState, AddressHint, AttachmentItem, AttachmentProblem, EarlierMail, FilingFacts,
    FilingSuggestion, MailBody, MailEvent, MailFiling, MailItem, MailRef, MailSource, Mailbox,
    Recognized, SourceError, SyncProgress,
};
pub use state::{
    minutes_left, ConfirmPurpose, DeleteAsk, Failure, Mode, MovePicker, Pane, PickerPurpose,
    RowMenu, SaveAsk, SaveConflict, State, Undo, CONFLICT_ALL, CONFLICT_CANCEL, CONFLICT_CHOICES,
    CONFLICT_REPLACE, CONFLICT_SKIP,
};
pub use texts::{source_error_text, state_word};
pub use update::{
    list_job, open, open_reading, run_job, sender_address, update, FilingAsk, FilingOption,
    FilingRow, Job, Outcome, TargetPick, LIST_ID, PREVIEW_ID, READ_ID,
};
pub use view::{
    body, filed_today_text, list_view, overlay, place_text, preview_view, read_view, side_hints,
    side_list, side_other, side_titles, status_bar, sync_head_text, sync_text, tab_title, view,
    waiting_text, writes_are_refused,
};

//! Everything that can happen in the mail tab.

use ncrs_index::DocumentId;

use crate::source::{MailBody, MailEvent, MailItem, MailRef, Mailbox, SourceError};

/// What the list shows.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Scope {
    /// The inbox of every account together.
    AllInboxes,
    Folder {
        account: String,
        folder: String,
    },
}

/// What a finished call on a mail was for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Done {
    Deleted,
    Moved,
    Seen,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    Up,
    Down,
    PageUp,
    PageDown,
    First,
    Last,
    /// Enter: reads the mail big, or chooses the folder while the mailboxes are open.
    Enter,
    Escape,
    /// A press that does nothing: the kit rows need a message for every click.
    Noop,
    /// A click on a row of the list.
    RowPressed(usize),
    RowOpened(usize),
    NextMail,
    PreviousMail,
    OpenBig,
    Delete,
    Move,
    SaveAttachments,
    Reply,
    ReplyAll,
    AskHermes,
    ToggleBoxes,
    ChooseScope(Scope),
    OpenAccounts,
    /// "Plan zeigen": the filing plan of the open folder.
    ShowPlan,
    ShowFile(std::path::PathBuf),
    /// The text of a mail the server deleted is read from the index.
    ReadStored,
    Retry,
    ConfirmAccept,
    ConfirmCancel,
    ConfirmSwitchFocus,
    ConfirmEnter,
    MenuUp,
    MenuDown,
    MenuEnter,
    MenuCursor(usize),
    MenuPicked(String),
    CloseMenu,
    Event(MailEvent),
    BoxesLoaded(Result<Vec<Mailbox>, SourceError>),
    Listed {
        generation: u64,
        result: Result<Vec<MailItem>, SourceError>,
    },
    BodyLoaded {
        id: DocumentId,
        result: Result<MailBody, SourceError>,
    },
    Finished {
        mail: MailRef,
        what: Done,
        result: Result<(), SourceError>,
    },
}

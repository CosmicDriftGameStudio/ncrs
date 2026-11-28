//! Everything that can happen in the mail tab.

use ncrs_index::DocumentId;

use crate::compose::Message as ComposeMessage;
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

/// What the menu of a mail row offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowEntry {
    Read,
    Move,
    File,
    Delete,
    SaveAttachments,
    ShowPlan,
    RuleFromMail,
}

/// What a finished call on a mail was for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Done {
    Deleted,
    Moved,
    Seen,
    /// A deleted or moved mail was put back.
    Restored,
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
    /// The mails of a file that came and left by mail: the menu asks which one to show.
    WhichMail(Vec<(MailRef, String)>),
    /// Tab: the arrow keys scroll the mail in the other panel, or go back to the list.
    SwitchPane,
    /// Space: marks the mail under the cursor, or takes the mark off, and steps down.
    ToggleMark,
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
    /// "Einsortieren…": the marked mails, or the one under the cursor, go to a place.
    File,
    /// The filing says which rules would move the mails of the question that is open.
    FilingSuggested {
        round: u64,
        result: Result<Vec<crate::source::FilingSuggestion>, crate::source::SourceError>,
    },
    /// "Regel vorschlagen lassen": the rule form for a rule made from the mail.
    SuggestRule,
    /// Takes back the last delete or move.
    Undo,
    /// "Ansicht | Quelltext" of the mail read big: `true` shows the source.
    ShowSource(bool),
    /// "Einmal laden": the remote images of this mail.
    LoadImagesOnce,
    /// "Für <Absender> immer": every mail of the sender may load remote images.
    LoadImagesAlways,
    /// "Regel ansehen": opens the rule that filed the mail.
    ShowRule,
    SaveAttachments,
    Reply,
    ReplyAll,
    /// What happens in the form that writes a mail.
    Compose(ComposeMessage),
    /// Enter while the question about the draft is open.
    ComposeEnterAsk,
    /// Tab while the question about the draft is open.
    ComposeSwitchAsk,
    AskHermes,
    /// The button of the notice about the missing index.
    StartHermes,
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
    /// The key for the menu of the row under the cursor (a tap of Option).
    OpenMenuKey,
    /// A right click on the row at this place.
    OpenMenuAt(usize),
    RowMenuPicked(RowEntry),
    /// Measure the marked row, for the place of its menu.
    MeasureRow,
    RowMeasured(Option<iced::Rectangle>),
    CloseMenu,
    Event(MailEvent),
    BoxesLoaded(Result<Vec<Mailbox>, SourceError>),
    Listed {
        generation: u64,
        result: Result<Vec<MailItem>, SourceError>,
    },
    BodyLoaded {
        id: DocumentId,
        result: Result<Box<MailBody>, SourceError>,
    },
    Finished {
        mail: MailRef,
        what: Done,
        result: Result<(), SourceError>,
    },
    /// The attachments the app fetched into a folder: the files, or why it failed.
    Saved(Result<Vec<std::path::PathBuf>, SourceError>),
}

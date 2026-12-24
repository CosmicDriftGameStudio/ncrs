//! Everything that can happen in the mail tab.

use ncrs_index::DocumentId;
use ncrs_ui_kit::page::keys::PageKey;
use ncrs_ui_kit::page::list_page::PageMessage;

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

/// What the question "Ziel wählen…" takes besides the keys of every page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetPickMessage {
    /// The target at this place of the tree.
    Cursor(usize),
    /// The folder `folder` below the target at place `target` of the tree.
    Subfolder { target: usize, folder: usize },
    /// The folder at this place of the list under the check.
    Folder(usize),
    /// The check "Mail danach verschieben".
    ToggleMove,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    /// The keys and clicks that work the same on every page with a list.
    Page(PageMessage<DocumentId>),
    /// An entry of the menu of the mail's row.
    OnRow(RowEntry, DocumentId),
    /// The mails of a file that came and left by mail: the menu asks which one to show.
    WhichMail(Vec<(MailRef, String)>),
    /// A press that does nothing: the kit rows need a message for every click.
    Noop,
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
    /// What happens in the question "Ziel wählen…".
    TargetPick(TargetPickMessage),
    /// The folders below the targets of the question "Ziel wählen…", read off the UI thread.
    TargetFoldersListed(Vec<(ncrs_index::TargetId, Vec<std::path::PathBuf>)>),
    /// The app filed the attachments of a mail into a target: where the files lie now.
    FiledOnce {
        mail: MailRef,
        result: Result<Vec<std::path::PathBuf>, SourceError>,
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
    /// "Erneut senden" on the mail whose answer did not go out.
    OutboxResend,
    /// "Entwurf öffnen" on the mail whose answer did not go out.
    OutboxOpenDraft,
    /// The pill of the disk warning: the Platz tab opens.
    OpenSpace,
    /// "Aktivität" in the state band of the mail read big.
    ShowActivity,
    /// A row of "Frühere Mails von …" (the place in the list): the mail is read in this tab.
    OpenEarlier(usize),
    /// An arrow down at the end of the text of a mail read big.
    EarlierReached,
    /// The button of the notice about the missing index.
    StartHermes,
    /// Alt+F1: the drive menu, whose Mailboxes group chooses what the list shows.
    OpenMailboxes,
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
    MenuCursor(usize),
    /// A mail of the plan was pressed: the bar goes to it, and its own choice opens when no rule fits it.
    PlanMail(ncrs_index::DocumentId),
    /// A link of the plan: put the cursor on the row and take it.
    MenuRow(usize),
    /// A digit in the plan: the 1st to 3rd choice under the mail at the bar.
    MenuChoice(usize),
    /// The explanation box of the plan: hide it, or bring it back.
    ToggleExplanation,
    /// The tree of targets under the plan: fold it, or open it.
    ToggleTree,
    MenuPicked(String),
    CloseMenu,
    Event(MailEvent),
    BoxesLoaded(Result<Vec<Mailbox>, SourceError>),
    /// How many mails the filing moved by itself today.
    FiledToday(usize),
    /// The plan of the filing tab ran and filed this many mails.
    FiledByPlan(usize),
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
    /// `Finished` for several mails that one job handled together.
    FinishedMany {
        what: Done,
        results: Vec<(MailRef, Result<(), SourceError>)>,
    },
    /// The attachments the app fetched into a folder: the files, or why it failed.
    Saved(Result<Vec<std::path::PathBuf>, SourceError>),
}

impl Message {
    /// What a key of every page does here; the buttons that stand for a key send the same.
    pub const fn key(key: PageKey) -> Self {
        Self::Page(PageMessage::Key(key))
    }
}

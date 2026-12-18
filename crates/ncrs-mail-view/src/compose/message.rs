//! What happens in the form.

use std::path::PathBuf;

use iced::widget::text_editor;

use super::state::{Field, SendResult};
use crate::source::{AddressHint, SourceError};

#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    /// A press that does nothing: the kit rows need a message for every click.
    Noop,
    /// The form is drawn: the keys go into its first field.
    FocusStart,
    FromChosen(String),
    Input(Field, String),
    Edited(text_editor::Action),
    /// Enter in a field.
    Submitted(Field),
    SuggestionUp,
    SuggestionDown,
    SuggestionPicked(usize),
    Suggested {
        prefix: String,
        hints: Vec<AddressHint>,
    },
    /// The cross of a chip in the "An" input.
    RemoveRecipient(usize),
    ToggleCc,
    /// The list of accounts of the "Von" field opens or closes.
    ToggleFrom,
    /// Tab: the next field, or the other panel from the text.
    NextField,
    /// Tab from a field before the text: the next widget.
    FocusNext,
    /// Tab from the text, the last field: the keyboard goes to the other panel.
    LeaveForm,
    AddAttachment,
    AttachmentPicked(Option<PathBuf>),
    /// F5 in the other panel: its marked files go into the form that is open.
    AttachFiles(Vec<PathBuf>),
    /// The folder each of these files was filed into, as the index knows it.
    FiledIn(Vec<(PathBuf, String)>),
    RemoveAttachment(usize),
    Send,
    SendProgress {
        done: u64,
        total: u64,
    },
    SendFinished(SendResult),
    SaveDraft,
    DraftSaved {
        result: Result<ncrs_mail::DraftRef, SourceError>,
        then_close: bool,
        /// The revision of the form the draft was made from.
        revision: u64,
        /// The form the draft was made from; the answer of a closed form is dropped.
        form_id: u64,
    },
    /// "Verwerfen…": asks, without the offer to keep the draft.
    AskDiscard,
    Keep,
    Discard,
    AskCancel,
    OpenSent,
    OpenAccounts,
}

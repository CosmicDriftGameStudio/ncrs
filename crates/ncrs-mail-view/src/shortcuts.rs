//! The actions of the mail tab with the keys they ship with, and what a press does.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use ncrs_config::keymap::{ChordTableError, ShortcutKeys};
use ncrs_i18n::Msg;
use ncrs_ui_kit::page::keys::{page_key, KeyMode as PageKeyMode};

use crate::compose::Message as ComposeMessage;
use crate::message::Message;

/// Why `[keys.mail]` cannot be applied: the place of the line in the overrides, and what is
/// wrong with it.
pub type MailKeysError = ChordTableError;

/// The keys of every action of the tab, the first one of an action is the one shown.
pub type MailKeys = ShortcutKeys<Shortcut>;

ncrs_config::tab_shortcuts! {
    Shortcut -> Message;
    table: "mail",
    retired: ["ask_hermes"],
    symbols_with_shift: false,
    // The keys the tab ships with share the function keys with the panels on purpose.
    only_rebound_clash: true,
    shares_app_keys: [],
    fn label_message -> Msg;
    OpenBig, "open_big", ["f3"], Msg::MailViewKeyOpen, Message::OpenBig;
    SaveAttachments, "save_attachments", ["f5"], Msg::MailViewKeySave, Message::SaveAttachments;
    Move, "move", ["f6"], Msg::MailViewKeyMove, Message::Move;
    Delete, "delete", ["f8"], Msg::MailViewKeyDelete, Message::Delete;
    Reply, "reply", ["primary+r"], Msg::MailViewKeyReply, Message::Reply;
    ReplyAll, "reply_all", ["primary+shift+r"], Msg::MailViewKeyReplyAll, Message::ReplyAll;
    NextMail, "next_mail", ["alt+down"], Msg::MailViewKeyNext, Message::NextMail;
    PreviousMail, "previous_mail", ["alt+up"], Msg::MailViewKeyPrevious, Message::PreviousMail;
    Mailboxes, "mailboxes", ["alt+f1"], Msg::MailViewKeyMailboxes, Message::OpenMailboxes;
    Undo, "undo", ["primary+z"], Msg::MailViewKeyUndo, Message::Undo;
}

ncrs_config::tab_shortcut_tests!(Shortcut, OpenBig, SaveAttachments);

/// What has the keyboard: the rules of every page, and what the form and the plan add to them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeyMode {
    pub page: PageKeyMode,
    /// The form that writes a mail, also under the question about its draft.
    pub form: bool,
    /// The form offers addresses, which the arrows walk.
    pub proposals: bool,
    /// The plan of "Einsortieren…" beside the list.
    pub plan: bool,
}

impl KeyMode {
    pub const LIST: Self = Self {
        page: PageKeyMode::List,
        form: false,
        proposals: false,
        plan: false,
    };
}

/// The keys of the form: its fields take every other one themselves.
fn form_key(key: &Key, held: Modifiers, proposals: bool) -> Option<ComposeMessage> {
    let command = if cfg!(target_os = "macos") {
        Modifiers::LOGO
    } else {
        Modifiers::CTRL
    };
    match key.as_ref() {
        Key::Named(Named::Enter) if held == command => Some(ComposeMessage::Send),
        Key::Named(Named::Tab) if held.is_empty() => Some(ComposeMessage::NextField),
        Key::Named(Named::ArrowUp) if held.is_empty() && proposals => {
            Some(ComposeMessage::SuggestionUp)
        }
        Key::Named(Named::ArrowDown) if held.is_empty() && proposals => {
            Some(ComposeMessage::SuggestionDown)
        }
        _ => None,
    }
}

/// The keys of the plan beside the list: 1 to 3 answer for the mail at the bar, ? the explanation,
/// Option and Left the tree.
fn plan_key(key: &Key, modifiers: Modifiers) -> Option<Message> {
    let plain = modifiers.difference(Modifiers::SHIFT).is_empty();
    match key.as_ref() {
        Key::Character("1") if plain => Some(Message::MenuChoice(1)),
        Key::Character("2") if plain => Some(Message::MenuChoice(2)),
        Key::Character("3") if plain => Some(Message::MenuChoice(3)),
        Key::Character("?") if plain => Some(Message::ToggleExplanation),
        Key::Named(Named::ArrowLeft) if modifiers == Modifiers::ALT => Some(Message::ToggleTree),
        _ => None,
    }
}

/// The message of a press. `menu_pressed`: the key that opens the menu of a row was hit.
pub fn mail_key(
    keys: &MailKeys,
    key: &Key,
    held: Modifiers,
    mode: KeyMode,
    menu_pressed: bool,
) -> Option<Message> {
    let own = if mode.form && mode.page != PageKeyMode::Question {
        form_key(key, held, mode.proposals).map(Message::Compose)
    } else if mode.plan {
        plan_key(key, held)
    } else {
        None
    };
    own.or_else(|| {
        page_key(
            mode.page,
            key,
            held,
            menu_pressed,
            || keys.pressed(key, held).map(Shortcut::message),
            Message::key,
        )
    })
}

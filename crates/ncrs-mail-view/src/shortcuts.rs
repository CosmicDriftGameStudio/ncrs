//! The actions of the mail tab with the keys they ship with, and what a press does.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use ncrs_config::keymap::{ChordTableError, ShortcutKeys};
use ncrs_i18n::Msg;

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

/// What has the keyboard besides the list.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct KeyMode {
    pub confirm_open: bool,
    pub move_open: bool,
    pub row_menu_open: bool,
    pub compose_open: bool,
    pub draft_ask_open: bool,
    pub suggestions_open: bool,
}

/// The keys while the form is open: the fields take every other key themselves.
fn compose_key(key: &Key, modifiers: Modifiers, mode: KeyMode) -> Option<Message> {
    let command = if cfg!(target_os = "macos") {
        Modifiers::LOGO
    } else {
        Modifiers::CTRL
    };
    if mode.draft_ask_open {
        if !modifiers.is_empty() {
            return None;
        }
        return match key.as_ref() {
            Key::Named(Named::Tab | Named::ArrowLeft | Named::ArrowRight) => {
                Some(Message::ComposeSwitchAsk)
            }
            Key::Named(Named::Enter) => Some(Message::ComposeEnterAsk),
            _ => None,
        };
    }
    match key.as_ref() {
        Key::Named(Named::Enter) if modifiers == command => {
            Some(Message::Compose(ComposeMessage::Send))
        }
        Key::Named(Named::Tab) if modifiers.is_empty() => {
            Some(Message::Compose(ComposeMessage::NextField))
        }
        Key::Named(Named::ArrowUp) if modifiers.is_empty() && mode.suggestions_open => {
            Some(Message::Compose(ComposeMessage::SuggestionUp))
        }
        Key::Named(Named::ArrowDown) if modifiers.is_empty() && mode.suggestions_open => {
            Some(Message::Compose(ComposeMessage::SuggestionDown))
        }
        _ => None,
    }
}

/// The keys of the plan beside the list: 1 to 3 answer for the mail at the bar, ? the explanation,
/// Option and Left the tree. Menus that are not the plan ignore them.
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

/// The message of a press. Escape is not here: the app sends [`Message::Escape`] whatever
/// field took the key.
pub fn mail_key(
    keys: &MailKeys,
    key: &Key,
    modifiers: Modifiers,
    mode: KeyMode,
) -> Option<Message> {
    if mode.compose_open {
        return compose_key(key, modifiers, mode);
    }
    if mode.confirm_open {
        if !modifiers.is_empty() {
            return None;
        }
        return match key.as_ref() {
            Key::Named(Named::Tab | Named::ArrowLeft | Named::ArrowRight) => {
                Some(Message::ConfirmSwitchFocus)
            }
            Key::Named(Named::Enter) => Some(Message::ConfirmEnter),
            _ => None,
        };
    }
    if mode.move_open || mode.row_menu_open {
        if let Some(message) = plan_key(key, modifiers) {
            return Some(message);
        }
        if !modifiers.is_empty() {
            return None;
        }
        return match key.as_ref() {
            Key::Named(Named::ArrowUp) => Some(Message::MenuUp),
            Key::Named(Named::ArrowDown) => Some(Message::MenuDown),
            Key::Named(Named::Enter) => Some(Message::MenuEnter),
            Key::Named(Named::ArrowLeft) => Some(Message::MenuSide(-1)),
            Key::Named(Named::ArrowRight | Named::Tab) => Some(Message::MenuSide(1)),
            Key::Named(Named::Space) => Some(Message::MenuSpace),
            _ => None,
        };
    }
    if let Some(shortcut) = keys.pressed(key, modifiers) {
        return Some(shortcut.message());
    }
    if !modifiers.is_empty() {
        return None;
    }
    match key.as_ref() {
        Key::Named(Named::ArrowUp) => Some(Message::Up),
        Key::Named(Named::ArrowDown) => Some(Message::Down),
        Key::Named(Named::PageUp) => Some(Message::PageUp),
        Key::Named(Named::PageDown) => Some(Message::PageDown),
        Key::Named(Named::Home) => Some(Message::First),
        Key::Named(Named::End) => Some(Message::Last),
        Key::Named(Named::Enter) => Some(Message::Enter),
        Key::Named(Named::Tab) => Some(Message::SwitchPane),
        Key::Named(Named::Space) => Some(Message::ToggleMark),
        _ => None,
    }
}

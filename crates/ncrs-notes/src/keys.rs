//! What a key does while the notes tab is up.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use ncrs_ui_kit::page::keys::{page_key, KeyMode, PageKey};
use ncrs_ui_kit::page::list_page::PageMessage;

use crate::message::{Message, Mode};

/// The message of a press. `editing` says that the [`KeyMode::Text`] is the text of a note and not
/// the name in a question; `menu_pressed` that the key asks for the menu of the row.
pub fn notes_key(
    mode: KeyMode,
    editing: bool,
    key: &Key,
    held: Modifiers,
    menu_pressed: bool,
) -> Option<Message> {
    if mode == KeyMode::Text && editing {
        if let Some(message) = text_key(key, held) {
            return Some(message);
        }
    }
    if mode == KeyMode::Field {
        if let Some(message) = key_everywhere(key, held) {
            return Some(message);
        }
    }
    page_key(
        mode,
        key,
        held,
        menu_pressed,
        || own_key(key, held),
        |pressed| Message::Page(PageMessage::Key(pressed)),
    )
}

/// The keys of a note being edited; every other one is the text's. Tab too: it does nothing
/// there, Shift+Tab leaves the text.
fn text_key(key: &Key, held: Modifiers) -> Option<Message> {
    let page = |command| Some(Message::Page(PageMessage::Key(command)));
    match (key.as_ref(), held) {
        (Key::Character("f"), Modifiers::COMMAND) => page(PageKey::Find),
        (Key::Named(Named::Tab), Modifiers::SHIFT) => page(PageKey::NextStop { back: true }),
        _ => key_everywhere(key, held),
    }
}

/// The keys that work in the text, in the search field and in the list.
fn key_everywhere(key: &Key, held: Modifiers) -> Option<Message> {
    match (key.as_ref(), held) {
        (Key::Character("n"), Modifiers::COMMAND) => Some(Message::NewNote),
        (Key::Character("l"), Modifiers::COMMAND) => Some(Message::ToggleLock),
        (Key::Named(Named::F7), _) if held.is_empty() => Some(Message::NewFolder),
        _ => None,
    }
}

fn own_key(key: &Key, held: Modifiers) -> Option<Message> {
    match (key.as_ref(), held) {
        (Key::Named(Named::F6), Modifiers::SHIFT) => Some(Message::Rename),
        (Key::Named(named), _) if held.is_empty() => match named {
            Named::F4 => Some(Message::SetMode(Mode::Edit)),
            Named::F6 => Some(Message::MoveTo),
            Named::F8 | Named::Delete | Named::Backspace => Some(Message::Delete),
            _ => key_everywhere(key, held),
        },
        _ => key_everywhere(key, held),
    }
}

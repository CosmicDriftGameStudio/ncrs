//! What a key does while the viewer tab is up.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use ncrs_ui_kit::page::keys::{page_key, KeyMode, PageKey};

use crate::message::Message;

/// The message of a press, for a tab that shows Markdown or not. Keys the
/// viewer does not know go on to the app.
pub fn viewer_key(key: &Key, held: Modifiers, markdown: bool) -> Option<Message> {
    let edit = || (held.is_empty() && *key == Key::Named(Named::F4)).then_some(Some(Message::Edit));
    page_key(KeyMode::List, key, held, false, edit, |pressed| {
        meant(pressed, markdown)
    })
    .flatten()
}

fn meant(pressed: PageKey, markdown: bool) -> Option<Message> {
    match pressed {
        PageKey::Move(step) => Some(Message::Scroll(step)),
        PageKey::Escape => Some(Message::Close),
        PageKey::NextStop { .. } if markdown => Some(Message::ToggleMode),
        _ => None,
    }
}

//! What a key does in the dialogs of the comparison and over the panels it compares.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use ncrs_config::keymap::{chord_label, same_key};
use ncrs_ui_kit::page::keys::{page_key, KeyMode, PageKey};

use crate::core::Direction;
use crate::message::Message;

type BarKey = (Modifiers, Key<&'static str>, Message);

/// The keys of the bar; its controls name them.
const BAR_KEYS: [BarKey; 5] = [
    (
        Modifiers::COMMAND,
        Key::Named(Named::ArrowRight),
        Message::OpenSync(Direction::ToRight),
    ),
    (
        Modifiers::COMMAND,
        Key::Named(Named::ArrowLeft),
        Message::OpenSync(Direction::ToLeft),
    ),
    (Modifiers::COMMAND, Key::Character("r"), Message::Again),
    (
        Modifiers::COMMAND,
        Key::Character("e"),
        Message::ToggleOnlyDifferences,
    ),
    (Modifiers::empty(), Key::Named(Named::Escape), Message::Done),
];

/// A press in the start or the sync dialog.
pub fn dialog_key(key: &Key, held: Modifiers) -> Option<Message> {
    page_key(KeyMode::List, key, held, false, || None, |pressed| pressed)
        .filter(|pressed| {
            !matches!(
                pressed,
                PageKey::Extend(_) | PageKey::MarkAll | PageKey::Find | PageKey::Menu
            )
        })
        .map(Message::Key)
}

/// A press over the panels while a comparison is up. The app asks the user's own keys first.
pub fn bar_key(key: &Key, held: Modifiers) -> Option<Message> {
    BAR_KEYS
        .into_iter()
        .find(|(modifiers, chord, _)| *modifiers == held && same_key(key, &owned(chord)))
        .map(|(_, _, message)| message)
}

/// How the key that sends `message` over the panels is written; `None` while the user's own keys
/// have it.
pub fn bar_key_label(
    message: &Message,
    is_taken: impl Fn(&Key, Modifiers) -> bool,
) -> Option<String> {
    BAR_KEYS
        .iter()
        .find(|(_, _, sent)| sent == message)
        .map(|(held, key, _)| (owned(key), *held))
        .filter(|(key, held)| !is_taken(key, *held))
        .map(|(key, held)| chord_label(held, &key))
}

fn owned(key: &Key<&'static str>) -> Key {
    match key {
        Key::Named(named) => Key::Named(*named),
        Key::Character(letter) => Key::Character((*letter).into()),
        Key::Unidentified => Key::Unidentified,
    }
}

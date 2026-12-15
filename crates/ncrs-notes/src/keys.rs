//! What a key does while the notes tab is up.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use ncrs_ui_kit::splitter::{key_message, Axis, PaneSide};

use crate::message::{Message, Mode};
use crate::panes::Split;

/// Who has the keys of the tab right now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum KeyMode {
    /// The tree: arrows, Enter and the plain keys are the tab's.
    #[default]
    Tree,
    /// A note is edited: the arrows, Enter and the plain keys are the text's.
    Editing,
    /// A name is typed in a dialog: every key is the field's.
    Typing,
    /// A question or a folder choice is open: arrows, Tab and Enter answer it.
    Question,
    /// The menu of a row is open: arrows and Enter pick an entry.
    Menu,
    /// A bar has the keys: arrows move it, Home sets it back, Tab goes on.
    Bar(Split),
}

impl From<bool> for KeyMode {
    fn from(editing: bool) -> Self {
        if editing {
            Self::Editing
        } else {
            Self::Tree
        }
    }
}

/// The message of a press. Escape is not here: the app sends
/// [`Message::Escape`] whatever field took the key. While a note is edited
/// only the chords with ⌘ and F7 count; the arrow keys, Enter, the other
/// function keys and the plain keys are the text's.
pub fn notes_key(key: &Key, modifiers: Modifiers, key_mode: impl Into<KeyMode>) -> Option<Message> {
    let mode = key_mode.into();
    match mode {
        KeyMode::Typing => return None,
        KeyMode::Question => return question_key(key, modifiers),
        KeyMode::Menu => return menu_key(key, modifiers),
        KeyMode::Bar(split) => return bar_key(split, key, modifiers),
        KeyMode::Tree | KeyMode::Editing => {}
    }
    let editing = mode == KeyMode::Editing;
    // Tab is not the text's to give up (it does nothing there), Shift+Tab leaves the text for the bars.
    let tab_stop = tab_key(key, modifiers);
    if !editing || tab_stop == Some(Message::PreviousStop) {
        if let Some(stop) = tab_stop {
            return Some(stop);
        }
    }
    if modifiers == Modifiers::COMMAND {
        return match key.as_ref() {
            Key::Character("n") => Some(Message::NewNote),
            Key::Character("l") => Some(Message::ToggleLock),
            Key::Character("f") => Some(Message::FocusSearch),
            _ => None,
        };
    }
    if modifiers.is_empty() {
        return match key.as_ref() {
            Key::Named(Named::F7) => Some(Message::NewFolder),
            _ if editing => None,
            Key::Named(Named::F6) => Some(Message::MoveTo),
            Key::Named(Named::F8) => Some(Message::Delete),
            Key::Named(Named::ContextMenu) => Some(Message::OpenMenuKey),
            Key::Named(Named::Delete | Named::Backspace) => Some(Message::Delete),
            Key::Named(Named::ArrowUp) => Some(Message::Up),
            Key::Named(Named::ArrowDown) => Some(Message::Down),
            Key::Named(Named::ArrowLeft) => Some(Message::Left),
            Key::Named(Named::ArrowRight) => Some(Message::Right),
            Key::Named(Named::Enter) => Some(Message::Enter),
            Key::Named(Named::F4) => Some(Message::SetMode(Mode::Edit)),
            Key::Character("/") => Some(Message::FocusSearch),
            _ => None,
        };
    }
    if modifiers == Modifiers::SHIFT && !editing {
        return match key.as_ref() {
            Key::Named(Named::F6) => Some(Message::Rename),
            Key::Named(Named::F10) => Some(Message::OpenMenuKey),
            // "/" needs Shift on some layouts.
            Key::Character("/") => Some(Message::FocusSearch),
            _ => None,
        };
    }
    None
}

fn question_key(key: &Key, modifiers: Modifiers) -> Option<Message> {
    if !modifiers.is_empty() {
        return None;
    }
    match key.as_ref() {
        Key::Named(Named::ArrowUp) => Some(Message::Up),
        Key::Named(Named::ArrowDown) => Some(Message::Down),
        Key::Named(Named::ArrowLeft | Named::ArrowRight | Named::Tab) => {
            Some(Message::DialogToggleFocus)
        }
        Key::Named(Named::Enter) => Some(Message::Enter),
        _ => None,
    }
}

fn menu_key(key: &Key, modifiers: Modifiers) -> Option<Message> {
    if !modifiers.is_empty() {
        return None;
    }
    match key.as_ref() {
        Key::Named(Named::ArrowUp) => Some(Message::Up),
        Key::Named(Named::ArrowDown) => Some(Message::Down),
        Key::Named(Named::Enter) => Some(Message::Enter),
        _ => None,
    }
}

/// Tab and Shift+Tab walk through the tree and the bars.
fn tab_key(key: &Key, modifiers: Modifiers) -> Option<Message> {
    match (key.as_ref(), modifiers) {
        (Key::Named(Named::Tab), Modifiers::SHIFT) => Some(Message::PreviousStop),
        (Key::Named(Named::Tab), other) if other.is_empty() => Some(Message::NextStop),
        _ => None,
    }
}

fn bar_key(split: Split, key: &Key, modifiers: Modifiers) -> Option<Message> {
    if let Some(stop) = tab_key(key, modifiers) {
        return Some(stop);
    }
    let side = match split {
        Split::Sidebar => PaneSide::Start,
        Split::Preview => PaneSide::End,
    };
    key_message(split, Axis::Columns, side, key, modifiers).map(Message::Split)
}

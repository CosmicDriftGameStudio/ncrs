//! The keys of the Platz tab once `[keys.space]` is applied, and what a press does
//! while the tab is up. The app builds [`SpaceKeys`] from the config and hands them
//! to the tab; the key handler, the menus and the status bar read them.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use ncrs_config::keymap::{ChordTableError, ShortcutKeys};

pub use ncrs_config::keymap::KeyOverride;

use crate::message::Message;
use crate::shortcuts::Shortcut;

/// Why `[keys.space]` cannot be applied: the place of the line in the overrides,
/// and what is wrong with it.
pub type SpaceKeysError = ChordTableError;

/// The keys of every action of the tab, the first one of an action is the one shown.
pub type SpaceKeys = ShortcutKeys<Shortcut>;

/// A key of the app's own keymap that the tab answers for the row under its cursor:
/// the app resolves the press, so the tab follows what the user bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppKey {
    ContextMenu,
}

/// What has the keyboard besides the list.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct KeyMode {
    pub filter_focused: bool,
    pub menu_open: bool,
    pub confirm_open: bool,
}

/// The message of a press; `app_key` is what the app's keymap makes of it. Escape is not
/// here: the app sends [`Message::Escape`] whatever field took the key. While the filter
/// has the keyboard only the keys that leave it count.
pub fn space_key(
    keys: &SpaceKeys,
    key: &Key,
    modifiers: Modifiers,
    mode: KeyMode,
    app_key: Option<AppKey>,
) -> Option<Message> {
    if mode.menu_open {
        if !modifiers.is_empty() {
            return None;
        }
        return match key.as_ref() {
            Key::Named(Named::ArrowUp) => Some(Message::MenuUp),
            Key::Named(Named::ArrowDown) => Some(Message::MenuDown),
            Key::Named(Named::Enter | Named::Space) => Some(Message::MenuEnter),
            _ => None,
        };
    }
    if mode.confirm_open {
        if matches!(
            keys.pressed(key, modifiers),
            Some(Shortcut::DeleteSafe | Shortcut::RemoveWorktrees)
        ) {
            return Some(Message::ConfirmAccept);
        }
        if !modifiers.is_empty() {
            return None;
        }
        return match key.as_ref() {
            Key::Named(Named::Space) => Some(Message::ConfirmWithWorktreesToggled),
            Key::Named(Named::Tab | Named::ArrowLeft | Named::ArrowRight) => {
                Some(Message::ConfirmSwitchFocus)
            }
            Key::Named(Named::Enter) => Some(Message::ConfirmEnter),
            _ => None,
        };
    }
    if mode.filter_focused {
        return match (modifiers.is_empty(), key.as_ref()) {
            (true, Key::Named(Named::ArrowDown)) => Some(Message::Down),
            (true, Key::Named(Named::ArrowUp)) => Some(Message::Up),
            (true, Key::Named(Named::Enter)) => Some(Message::FilterSubmitted),
            _ => None,
        };
    }
    if let Some(AppKey::ContextMenu) = app_key {
        return Some(Message::OpenMenuKey);
    }
    if let Some(shortcut) = keys.pressed(key, modifiers) {
        return Some(shortcut.message());
    }
    if matches!(key.as_ref(), Key::Named(Named::Tab)) {
        if modifiers == Modifiers::SHIFT {
            return Some(Message::PreviousStop);
        }
        return modifiers.is_empty().then_some(Message::NextStop);
    }
    if modifiers == Modifiers::SHIFT {
        return match key.as_ref() {
            Key::Named(
                arrow @ (Named::ArrowLeft | Named::ArrowRight | Named::ArrowUp | Named::ArrowDown),
            ) => Some(Message::BarCoarse(arrow)),
            _ => None,
        };
    }
    if !modifiers.is_empty() {
        return None;
    }
    match key.as_ref() {
        Key::Named(Named::ArrowUp) => Some(Message::Up),
        Key::Named(Named::ArrowDown) => Some(Message::Down),
        Key::Named(Named::ArrowLeft) => Some(Message::Left),
        Key::Named(Named::ArrowRight) => Some(Message::Right),
        Key::Named(Named::PageUp) => Some(Message::PageUp),
        Key::Named(Named::PageDown) => Some(Message::PageDown),
        Key::Named(Named::Home) => Some(Message::First),
        Key::Named(Named::End) => Some(Message::Last),
        Key::Named(Named::Space) => Some(Message::Toggle),
        Key::Named(Named::Enter) => Some(Message::Enter),
        _ => None,
    }
}

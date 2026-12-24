//! The keys of the Platz tab once `[keys.space]` is applied, and what a press does
//! while the tab is up. The app builds [`SpaceKeys`] from the config and hands them
//! to the tab; the key handler, the menus and the status bar read them.

use iced::keyboard::{Key, Modifiers};
use ncrs_config::keymap::{ChordTableError, ShortcutKeys};
use ncrs_ui_kit::page::keys::{page_key, KeyMode};
use ncrs_ui_kit::page::list_page::PageMessage;

pub use ncrs_config::keymap::KeyOverride;

use crate::message::{Message, Ui};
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

/// The message of a press; `app_key` is what the app's keymap makes of it. The keys that ask for
/// a delete also answer the question they opened.
pub fn space_key(
    keys: &SpaceKeys,
    mode: KeyMode,
    key: &Key,
    held: Modifiers,
    app_key: Option<AppKey>,
) -> Option<Message> {
    let shortcut = || keys.pressed(key, held);
    if mode == KeyMode::Question
        && matches!(
            shortcut(),
            Some(Shortcut::DeleteSafe | Shortcut::RemoveWorktrees)
        )
    {
        return Some(Message::Ui(Ui::Answered(true)));
    }
    let own = || shortcut().map(Shortcut::message);
    let menu_pressed = app_key == Some(AppKey::ContextMenu);
    page_key(mode, key, held, menu_pressed, own, |pressed| {
        Message::Page(PageMessage::Key(pressed))
    })
}

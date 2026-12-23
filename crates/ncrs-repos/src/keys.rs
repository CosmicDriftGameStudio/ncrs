//! The keys of the Repos tab once `[keys.repos]` is applied, and what a press
//! does while the tab is up. The app builds [`ReposKeys`] from the config and
//! hands them to the tab; the key handler, the menus and the tooltips read them.

use iced::keyboard::{Key, Modifiers};
use ncrs_config::keymap::{ChordTableError, ShortcutKeys};
use ncrs_ui_kit::page::keys::{page_key, KeyMode};
use ncrs_ui_kit::page::list_page::PageMessage;

pub use ncrs_config::keymap::KeyOverride;

use crate::message::{AtCursor, Message, Ui};
use crate::shortcuts::Shortcut;

/// Why `[keys.repos]` cannot be applied: the place of the line in the
/// overrides, and what is wrong with it.
pub type ReposKeysError = ChordTableError;

/// The keys of every action of the tab, the first one of an action is the one shown.
pub type ReposKeys = ShortcutKeys<Shortcut>;

/// A key of the app's own keymap that the tab answers for the row under its
/// cursor: the app resolves the press, so the tab follows what the user bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppKey {
    ContextMenu,
    OpenTerminal,
    CopyPath,
}

/// The message of a press; `app_key` is what the app's keymap makes of it.
pub fn repos_key(
    keys: &ReposKeys,
    mode: KeyMode,
    key: &Key,
    held: Modifiers,
    app_key: Option<AppKey>,
) -> Option<Message> {
    let at_cursor = |shortcut| Some(Message::Ui(Ui::AtCursor(shortcut)));
    let own = || match app_key {
        Some(AppKey::OpenTerminal) => at_cursor(AtCursor::OpenTerminal),
        Some(AppKey::CopyPath) => at_cursor(AtCursor::CopyPath),
        Some(AppKey::ContextMenu) | None => keys.pressed(key, held).map(Shortcut::message),
    };
    let menu_pressed = app_key == Some(AppKey::ContextMenu);
    page_key(mode, key, held, menu_pressed, own, |pressed| {
        Message::Page(PageMessage::Key(pressed))
    })
}

#[cfg(test)]
mod tests {
    use iced::keyboard::key::Named;
    use ncrs_ui_kit::page::keys::{PageKey, Step};

    use super::*;

    #[test]
    fn the_star_key_works_with_and_without_shift() {
        let keys = ReposKeys::defaults_for(false);
        let star = Key::Character("*".into());
        assert_eq!(
            keys.pressed(&star, Modifiers::empty()),
            Some(Shortcut::Favourite)
        );
        assert_eq!(
            keys.pressed(&star, Modifiers::SHIFT),
            Some(Shortcut::Favourite)
        );
        assert_eq!(keys.pressed(&star, Modifiers::CTRL), None);
    }

    fn page(key: PageKey) -> Option<Message> {
        Some(Message::Page(PageMessage::Key(key)))
    }

    #[test]
    fn the_arrows_move_and_shift_extends() {
        let keys = ReposKeys::defaults_for(false);
        let press = |held| {
            let down = Key::Named(Named::ArrowDown);
            repos_key(&keys, KeyMode::List, &down, held, None)
        };
        assert_eq!(press(Modifiers::empty()), page(PageKey::Move(Step::Down)));
        assert_eq!(press(Modifiers::SHIFT), page(PageKey::Extend(Step::Down)));
    }

    #[test]
    fn the_keys_open_and_walk_the_menu() {
        let keys = ReposKeys::defaults_for(false);
        let press =
            |key: Named, mode| repos_key(&keys, mode, &Key::Named(key), Modifiers::empty(), None);
        let menu_key = Some(AppKey::ContextMenu);
        let f10 = |mode, app_key| {
            repos_key(
                &keys,
                mode,
                &Key::Named(Named::F10),
                Modifiers::SHIFT,
                app_key,
            )
        };
        assert_eq!(f10(KeyMode::List, menu_key), page(PageKey::Menu));
        assert_eq!(f10(KeyMode::List, None), None);
        assert_eq!(f10(KeyMode::Field, menu_key), None);
        assert_eq!(f10(KeyMode::Menu, menu_key), page(PageKey::Menu));
        let up = page(PageKey::Move(Step::Up));
        assert_eq!(press(Named::ArrowUp, KeyMode::Menu), up);
        assert_eq!(press(Named::Enter, KeyMode::Menu), page(PageKey::Enter));
        assert_eq!(press(Named::Space, KeyMode::Menu), page(PageKey::Space));
        assert_eq!(press(Named::Delete, KeyMode::Menu), None);
    }

    #[test]
    fn the_filter_takes_the_letters() {
        let keys = ReposKeys::defaults_for(false);
        let press = |mode| {
            let space = Key::Named(Named::Space);
            repos_key(&keys, mode, &space, Modifiers::empty(), None)
        };
        assert_eq!(press(KeyMode::Field), None);
        assert_eq!(press(KeyMode::List), page(PageKey::Space));
    }
}

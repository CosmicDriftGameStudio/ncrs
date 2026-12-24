//! What a key does while a menu of the panels is open, and which typed
//! character jumps to a file.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use ncrs_ui_kit::page::keys::{page_key, KeyMode, PageKey, Step};

use crate::menu_message::MenuMessage;
use crate::message::PanelMessage;

/// Escape closes a menu whatever is held with it.
fn menu_key(key: &Key, held: Modifiers, menu_pressed: bool) -> Option<PageKey> {
    if matches!(key.as_ref(), Key::Named(Named::Escape)) {
        return Some(PageKey::Escape);
    }
    page_key(
        KeyMode::Menu,
        key,
        held,
        menu_pressed,
        || None,
        |pressed| pressed,
    )
}

/// The keys of the open context menu; Left and Right walk between the menu
/// and its Hermes submenu, and `menu_pressed`, the key that opens the menu, closes it.
pub fn context_menu_key(
    submenu_is_open: bool,
    key: &Key,
    held: Modifiers,
    menu_pressed: bool,
) -> Option<MenuMessage> {
    match menu_key(key, held, menu_pressed)? {
        PageKey::Move(Step::Up) => Some(MenuMessage::ContextMenuMove(-1)),
        PageKey::Move(Step::Down) => Some(MenuMessage::ContextMenuMove(1)),
        PageKey::Move(Step::First | Step::PageUp) => Some(MenuMessage::ContextMenuFirst),
        PageKey::Move(Step::Last | Step::PageDown) => Some(MenuMessage::ContextMenuLast),
        PageKey::Enter | PageKey::Space => Some(MenuMessage::ContextMenuActivate),
        PageKey::Side {
            right: true,
            coarse: false,
        } => Some(MenuMessage::ContextMenuOpenSub),
        PageKey::Side {
            right: false,
            coarse: false,
        } => Some(MenuMessage::ContextMenuCloseSub),
        PageKey::Escape if submenu_is_open => Some(MenuMessage::ContextMenuCloseSub),
        PageKey::Escape | PageKey::Menu => Some(MenuMessage::ContextMenuClose),
        _ => None,
    }
}

/// The keys of the column menu over a header; nothing else reaches the
/// panels behind it.
pub fn header_menu_key(key: &Key, held: Modifiers) -> Option<PanelMessage> {
    match menu_key(key, held, false)? {
        PageKey::Move(Step::Up) => Some(PanelMessage::HeaderMenuMove(-1)),
        PageKey::Move(Step::Down) => Some(PanelMessage::HeaderMenuMove(1)),
        PageKey::Move(Step::First | Step::PageUp) => Some(PanelMessage::HeaderMenuFirst),
        PageKey::Move(Step::Last | Step::PageDown) => Some(PanelMessage::HeaderMenuLast),
        PageKey::Enter | PageKey::Space => Some(PanelMessage::HeaderMenuChoose),
        PageKey::Escape => Some(PanelMessage::HeaderMenuClose),
        _ => None,
    }
}

/// The keys of the drive menu; any other key does nothing until it is closed.
pub fn volume_menu_key(key: &Key, held: Modifiers) -> Option<PanelMessage> {
    if matches!(key.as_ref(), Key::Named(Named::Delete | Named::Backspace)) {
        return Some(PanelMessage::VolumeMenuRemove);
    }
    match menu_key(key, held, false)? {
        PageKey::Move(Step::Up) => Some(PanelMessage::VolumeMenuMove(-1)),
        PageKey::Move(Step::Down) => Some(PanelMessage::VolumeMenuMove(1)),
        PageKey::Move(Step::First | Step::PageUp) => Some(PanelMessage::VolumeMenuFirst),
        PageKey::Move(Step::Last | Step::PageDown) => Some(PanelMessage::VolumeMenuLast),
        PageKey::Enter | PageKey::Space => Some(PanelMessage::VolumeMenuActivate),
        PageKey::Escape => Some(PanelMessage::VolumeMenuClose),
        _ => None,
    }
}

/// A printable character with at most Shift held. On a Mac, Option types
/// another character (`@`, `[`, `|` on a German layout), so it counts as typing
/// there; the callers try the key bindings first. Ctrl and Cmd never type.
pub fn type_ahead_message(key: &Key, modifiers: Modifiers) -> Option<PanelMessage> {
    let Key::Character(typed) = key else {
        return None;
    };
    let typing = if cfg!(target_os = "macos") {
        Modifiers::SHIFT | Modifiers::ALT
    } else {
        Modifiers::SHIFT
    };
    ((modifiers - typing).is_empty() && typed.chars().all(|c| !c.is_control()))
        .then(|| PanelMessage::TypeAhead(typed.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: Modifiers = Modifiers::empty();

    const EVERY_HELD: [Modifiers; 4] = [
        Modifiers::SHIFT,
        Modifiers::ALT,
        Modifiers::CTRL,
        Modifiers::LOGO,
    ];

    fn in_file_menu(submenu_is_open: bool, named: Named, held: Modifiers) -> Option<MenuMessage> {
        context_menu_key(submenu_is_open, &Key::Named(named), held, false)
    }

    fn in_drive_menu(named: Named, held: Modifiers) -> Option<PanelMessage> {
        volume_menu_key(&Key::Named(named), held)
    }

    fn in_column_menu(named: Named, held: Modifiers) -> Option<PanelMessage> {
        header_menu_key(&Key::Named(named), held)
    }

    #[test]
    fn every_menu_takes_home_end_page_and_space() {
        use {MenuMessage as Menu, PanelMessage as Panel};
        let table = [
            (
                Named::ArrowUp,
                Menu::ContextMenuMove(-1),
                Panel::VolumeMenuMove(-1),
                Panel::HeaderMenuMove(-1),
            ),
            (
                Named::ArrowDown,
                Menu::ContextMenuMove(1),
                Panel::VolumeMenuMove(1),
                Panel::HeaderMenuMove(1),
            ),
            (
                Named::Home,
                Menu::ContextMenuFirst,
                Panel::VolumeMenuFirst,
                Panel::HeaderMenuFirst,
            ),
            (
                Named::PageUp,
                Menu::ContextMenuFirst,
                Panel::VolumeMenuFirst,
                Panel::HeaderMenuFirst,
            ),
            (
                Named::End,
                Menu::ContextMenuLast,
                Panel::VolumeMenuLast,
                Panel::HeaderMenuLast,
            ),
            (
                Named::PageDown,
                Menu::ContextMenuLast,
                Panel::VolumeMenuLast,
                Panel::HeaderMenuLast,
            ),
            (
                Named::Enter,
                Menu::ContextMenuActivate,
                Panel::VolumeMenuActivate,
                Panel::HeaderMenuChoose,
            ),
            (
                Named::Space,
                Menu::ContextMenuActivate,
                Panel::VolumeMenuActivate,
                Panel::HeaderMenuChoose,
            ),
        ];
        for (named, file, drive, column) in table {
            for submenu_is_open in [false, true] {
                assert_eq!(
                    in_file_menu(submenu_is_open, named, PLAIN),
                    Some(file.clone()),
                    "{named:?}"
                );
            }
            assert_eq!(in_drive_menu(named, PLAIN), Some(drive), "{named:?}");
            assert_eq!(in_column_menu(named, PLAIN), Some(column), "{named:?}");
            for held in EVERY_HELD {
                assert_eq!(in_file_menu(false, named, held), None, "{held:?} {named:?}");
                assert_eq!(in_drive_menu(named, held), None, "{held:?} {named:?}");
                assert_eq!(in_column_menu(named, held), None, "{held:?} {named:?}");
            }
        }
    }

    #[test]
    fn only_the_file_menu_walks_sideways_and_not_with_a_modifier() {
        let sides = [
            (Named::ArrowRight, MenuMessage::ContextMenuOpenSub),
            (Named::ArrowLeft, MenuMessage::ContextMenuCloseSub),
        ];
        for (named, file) in sides {
            assert_eq!(in_file_menu(false, named, PLAIN), Some(file));
            assert_eq!(in_drive_menu(named, PLAIN), None);
            assert_eq!(in_column_menu(named, PLAIN), None);
            for held in EVERY_HELD {
                assert_eq!(in_file_menu(false, named, held), None, "{held:?} {named:?}");
            }
        }
    }

    #[test]
    fn escape_closes_the_submenu_first_and_ignores_modifiers() {
        for held in EVERY_HELD.into_iter().chain([PLAIN]) {
            assert_eq!(
                in_file_menu(true, Named::Escape, held),
                Some(MenuMessage::ContextMenuCloseSub)
            );
            assert_eq!(
                in_file_menu(false, Named::Escape, held),
                Some(MenuMessage::ContextMenuClose)
            );
            assert_eq!(
                in_drive_menu(Named::Escape, held),
                Some(PanelMessage::VolumeMenuClose)
            );
            assert_eq!(
                in_column_menu(Named::Escape, held),
                Some(PanelMessage::HeaderMenuClose)
            );
        }
    }

    #[test]
    fn the_menu_key_closes_the_file_menu_also_with_a_submenu_open() {
        for submenu_is_open in [false, true] {
            for (named, held) in [(Named::ContextMenu, PLAIN), (Named::F10, Modifiers::SHIFT)] {
                assert_eq!(
                    context_menu_key(submenu_is_open, &Key::Named(named), held, true),
                    Some(MenuMessage::ContextMenuClose)
                );
            }
        }
    }

    #[test]
    fn delete_and_backspace_remove_only_in_the_drive_menu() {
        for named in [Named::Delete, Named::Backspace] {
            assert_eq!(
                in_drive_menu(named, PLAIN),
                Some(PanelMessage::VolumeMenuRemove)
            );
            assert_eq!(in_file_menu(false, named, PLAIN), None);
            assert_eq!(in_column_menu(named, PLAIN), None);
        }
        for named in [Named::Tab, Named::F5, Named::F8] {
            assert_eq!(in_file_menu(false, named, PLAIN), None);
            assert_eq!(in_drive_menu(named, PLAIN), None);
            assert_eq!(in_column_menu(named, PLAIN), None);
        }
    }
}

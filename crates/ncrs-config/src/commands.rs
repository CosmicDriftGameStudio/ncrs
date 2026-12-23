//! The one list of commands: what the command list (the Lab) shows, and what
//! the native menu will show. Each command is a key action with a group, a
//! plain label and, for the playful ones, a theme name. Its shortcut is read
//! from the keymap, so a `[keys]` override shows up everywhere.

use crate::keymap::KeyAction;
use ncrs_i18n::{FuturamaName, Msg};

/// The headings of the Lab and of the menu, in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CommandGroup {
    File,
    Edit,
    View,
    Go,
    Search,
    Hermes,
    Window,
    Help,
}

impl CommandGroup {
    pub const ALL: [Self; 8] = [
        Self::File,
        Self::Edit,
        Self::View,
        Self::Go,
        Self::Search,
        Self::Hermes,
        Self::Window,
        Self::Help,
    ];

    pub fn label(self) -> Msg {
        match self {
            Self::File => Msg::GroupFile,
            Self::Edit => Msg::GroupEdit,
            Self::View => Msg::GroupView,
            Self::Go => Msg::GroupGo,
            Self::Search => Msg::GroupSearch,
            Self::Hermes => Msg::GroupHermes,
            Self::Window => Msg::GroupWindow,
            Self::Help => Msg::GroupHelp,
        }
    }

    pub fn theme_name(self) -> Option<FuturamaName> {
        match self {
            Self::Hermes => Some(FuturamaName::GroupHermes),
            Self::File
            | Self::Edit
            | Self::View
            | Self::Go
            | Self::Search
            | Self::Window
            | Self::Help => None,
        }
    }
}

/// A submenu of a group's menu, for the commands that are long or rarely
/// used. The order is the order the submenus have within a section.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Submenu {
    Favourites,
    Places,
    HermesReview,
    HermesSetup,
}

impl Submenu {
    pub fn label(self) -> Msg {
        match self {
            Self::Favourites => Msg::MenuSubmenuFavourites,
            Self::Places => Msg::MenuSubmenuPlaces,
            Self::HermesReview => Msg::MenuSubmenuHermesReview,
            Self::HermesSetup => Msg::MenuSubmenuHermesSetup,
        }
    }
}

/// How the menu shows a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    Plain,
    /// Opens a dialog or a list first, so the title ends with "…".
    Dialog,
    /// Switches something on or off and shows which.
    Toggle,
}

/// Where a command stands in the menu of its group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuPlace {
    /// The commands of a group with the same section stand together, with a
    /// separator between the sections, in ascending order.
    pub section: u8,
    pub submenu: Option<Submenu>,
    pub kind: EntryKind,
}

impl MenuPlace {
    pub const fn section(section: u8) -> Self {
        Self {
            section,
            submenu: None,
            kind: EntryKind::Plain,
        }
    }

    pub const fn dialog(self) -> Self {
        Self {
            kind: EntryKind::Dialog,
            ..self
        }
    }

    pub const fn toggle(self) -> Self {
        Self {
            kind: EntryKind::Toggle,
            ..self
        }
    }

    pub const fn within(self, submenu: Submenu) -> Self {
        Self {
            submenu: Some(submenu),
            ..self
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Command {
    pub action: KeyAction,
    pub group: CommandGroup,
    pub label: Msg,
    pub theme_name: Option<FuturamaName>,
    pub menu: MenuPlace,
}

/// The command of `action`, or `None` for cursor and tag movement. What it
/// says stands in the row of the action (`keymap`).
pub fn command_of(action: KeyAction) -> Option<Command> {
    action.command()
}

/// Every command, in the order of the key actions. Granting folders is
/// offered only where the sandbox makes it necessary: the App Store build.
pub fn all() -> impl Iterator<Item = Command> {
    KeyAction::ALL
        .iter()
        .filter(|action| action.is_offered())
        .filter_map(|&action| command_of(action))
}

// A failing assertion in a test is the signal, so `unwrap` belongs here; the
// lint is meant for the production paths.
#[cfg(test)]
mod tests {
    use super::*;
    use ncrs_i18n::Language;

    #[test]
    fn only_movement_is_not_a_command() {
        let mut others: Vec<&str> = KeyAction::ALL
            .iter()
            .filter(|action| command_of(**action).is_none())
            .map(|action| action.name())
            .collect();
        others.sort_unstable();
        assert_eq!(
            others,
            [
                "cursor_down",
                "cursor_up",
                "first",
                "last",
                "page_down",
                "page_up",
                "tag_down",
                "tag_up"
            ]
        );
    }

    #[test]
    fn every_command_has_its_texts_in_both_languages() {
        // Not `all()`: that leaves out the commands of the App Store build,
        // and their texts are needed there.
        for command in KeyAction::ALL
            .iter()
            .filter_map(|&action| command_of(action))
        {
            let name = command.action.name();
            assert_eq!(
                command.label.key(),
                format!("action.{name}"),
                "the label key follows the config name"
            );
            if let Some(theme_name) = command.theme_name {
                assert_eq!(theme_name.key(), format!("action.{name}.theme"));
            }
            for lang in [Language::English, Language::German] {
                assert!(!lang.text(command.label).trim().is_empty(), "{name}");
                assert!(!lang.text(command.group.label()).trim().is_empty());
            }
            if let Some(theme_name) = command.theme_name {
                for lang in [Language::EnglishFuturama, Language::GermanFuturama] {
                    let shown = lang.futurama_name(theme_name).unwrap();
                    assert!(!shown.trim().is_empty(), "{name}");
                }
            }
        }
    }

    #[test]
    fn the_groups_come_in_their_fixed_order() {
        let mut sorted = CommandGroup::ALL;
        sorted.sort();
        assert_eq!(sorted, CommandGroup::ALL);
        assert_eq!(CommandGroup::ALL.first(), Some(&CommandGroup::File));
        assert_eq!(CommandGroup::ALL.last(), Some(&CommandGroup::Help));
    }
}

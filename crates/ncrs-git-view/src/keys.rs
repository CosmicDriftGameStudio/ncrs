//! What a key does while the Git tab is up.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};

use ncrs_ui_kit::page::keys::{page_key, KeyMode, PageKey};

use crate::git_keys::GitKeys;
use crate::message::Message;
use crate::shortcuts::Shortcut;
use crate::state::Area;

/// What the tab is doing, as far as the keys care.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeyContext {
    pub mode: KeyMode,
    /// `None` while a bar between two areas has the keys.
    pub area: Option<Area>,
    pub in_diff: bool,
    /// A diff, a history, a blame or a conflict is where the commit list would be.
    pub list_hidden: bool,
    pub picker_open: bool,
    /// The menu behind Pull or Push is open: it takes the arrows, Enter and its letters.
    pub sync_menu_open: bool,
    /// The clean-up dialog is open: a list without the shortcuts of the tab.
    pub cleanup_open: bool,
    /// The title or the text of the commit has the keyboard.
    pub commit_field: bool,
}

impl KeyContext {
    /// Whether the menu key, or a tap of Option, opens the menu of the row or shuts it.
    pub fn takes_menu_key(&self) -> bool {
        let busy =
            self.cleanup_open || self.picker_open || self.sync_menu_open || self.commit_field;
        self.mode == KeyMode::Menu || (self.mode == KeyMode::List && !busy)
    }

    /// Whether a text field may have the keyboard.
    pub fn takes_text(&self) -> bool {
        self.mode.takes_text() || self.picker_open || self.commit_field
    }
}

/// The message of a press; `None` leaves the key to the app.
pub fn git_view_key(
    keys: &GitKeys,
    key: &Key,
    modifiers: Modifiers,
    context: KeyContext,
    menu_pressed: bool,
) -> Option<Message> {
    let list_only = |mode| page_key(mode, key, modifiers, false, || None, |found| found);
    if context.mode == KeyMode::Text {
        // The field that has the keyboard sends its own Enter; a ticked box has taken it away.
        let enter = modifiers.is_empty() && key.as_ref() == Key::Named(Named::Enter);
        let found = list_only(KeyMode::Text).or_else(|| enter.then_some(PageKey::Enter));
        return found.map(Message::Key);
    }
    if context.cleanup_open {
        return list_only(KeyMode::List).map(Message::Key);
    }
    if context.mode == KeyMode::List {
        if context.picker_open {
            return picker_key(keys, key, modifiers);
        }
        if context.sync_menu_open {
            return sync_menu_key(key, modifiers);
        }
    }
    page_key(
        context.mode,
        key,
        modifiers,
        menu_pressed,
        || own_key(keys, key, modifiers, context),
        Message::Key,
    )
}

/// What the shortcuts of the tab make of a press.
fn own_key(
    keys: &GitKeys,
    key: &Key,
    modifiers: Modifiers,
    context: KeyContext,
) -> Option<Message> {
    let on_the_right = matches!(context.area, Some(Area::Files | Area::Wip(_)));
    let in_commits = context.area == Some(Area::Commits) && !context.list_hidden;
    if let Some(shortcut) = Shortcut::pressed(keys, key, modifiers) {
        let applies = match shortcut {
            Shortcut::ToggleStage if in_commits && !context.in_diff => {
                return Some(Message::MarkCommit)
            }
            Shortcut::ToggleStage if context.area == Some(Area::Sidebar) => {
                return Some(Message::Key(PageKey::Space))
            }
            Shortcut::ToggleStage => on_the_right,
            // A field keeps the keyboard: the cursor must not go to the files without it.
            Shortcut::PreviousFile | Shortcut::NextFile => {
                !context.commit_field && (context.in_diff || on_the_right)
            }
            Shortcut::CherryPick => in_commits,
            _ => true,
        };
        return applies.then(|| shortcut.message());
    }
    if !(modifiers.is_empty() && context.in_diff) {
        return None;
    }
    match key.as_ref() {
        Key::Named(Named::F3) => Some(Message::ViewFile),
        Key::Character("n") => Some(Message::NextHunk),
        Key::Character("p") => Some(Message::PreviousHunk),
        _ => None,
    }
}

/// The keys of a short list over the page: up and down, Enter, Escape and Space.
fn short_list_key(key: &Key, modifiers: Modifiers) -> Option<PageKey> {
    page_key(KeyMode::Menu, key, modifiers, false, || None, |found| found).filter(|found| {
        matches!(
            found,
            PageKey::Move(_) | PageKey::Enter | PageKey::Escape | PageKey::Space
        )
    })
}

/// The open Pull or Push menu: its list and the letter of an entry. The shortcuts of the tab wait
/// until it is shut.
fn sync_menu_key(key: &Key, modifiers: Modifiers) -> Option<Message> {
    if let Key::Character(typed) = key.as_ref() {
        let mut letters = typed.chars();
        return match (letters.next(), letters.next()) {
            (Some(letter), None) if modifiers.is_empty() => Some(Message::SyncMenuLetter(letter)),
            _ => None,
        };
    }
    short_list_key(key, modifiers).map(Message::Key)
}

/// An open picker keeps its list and its own two keys; the search field gets the rest.
fn picker_key(keys: &GitKeys, key: &Key, modifiers: Modifiers) -> Option<Message> {
    if modifiers == Modifiers::COMMAND && key.as_ref() == Key::Named(Named::Enter) {
        return Some(Message::PickerEnterWithStash);
    }
    if Shortcut::pressed(keys, key, modifiers) == Some(Shortcut::NewBranch) {
        return Some(Message::PickerNewBranch);
    }
    match short_list_key(key, modifiers)? {
        PageKey::Space => None,
        PageKey::Enter => Some(Message::PickerSubmit),
        found => Some(Message::Key(found)),
    }
}

/// What a press means while a field of the commit box has the keyboard: the
/// commit keys and the jump to the title, and Tab, which would type a tab.
pub fn commit_field_key(keys: &GitKeys, key: &Key, modifiers: Modifiers) -> Option<Message> {
    if key.as_ref() == Key::Named(Named::Tab) {
        let back = modifiers == Modifiers::SHIFT;
        return (back || modifiers.is_empty()).then_some(Message::Key(PageKey::NextStop { back }));
    }
    match Shortcut::pressed(keys, key, modifiers)? {
        shortcut @ (Shortcut::Commit | Shortcut::CommitAndPush | Shortcut::FocusCommitTitle) => {
            Some(shortcut.message())
        }
        _ => None,
    }
}

//! What a key does while the Git tab is up.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};

use ncrs_ui_kit::page::keys::{page_key, KeyMode, PageKey};
use ncrs_ui_kit::splitter::key_message;

use crate::git_keys::GitKeys;
use crate::message::Message;
use crate::panes::Split;
use crate::shortcuts::Shortcut;
use crate::state::Area;

/// What the tab is doing, as far as the keys care.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct KeyContext {
    pub filter_focused: bool,
    pub in_diff: bool,
    /// A diff, a history or a blame lies over the commit list.
    pub list_covered: bool,
    pub dialog_open: bool,
    /// The dialog is a question: its buttons take Tab and the sides.
    pub question_open: bool,
    /// The clean-up dialog is open: it has its own keys.
    pub cleanup_open: bool,
    pub picker_open: bool,
    /// The title or the text of the commit has the keyboard.
    pub commit_field: bool,
    /// The menu behind Pull or Push is open: it takes the arrows, Enter and its letters.
    pub sync_menu_open: bool,
    pub area: Area,
}

impl KeyContext {
    /// Whether the menu key, or a tap of Option, opens the menu of the row:
    /// nothing that takes its own keys is open.
    pub const fn takes_menu_key(&self) -> bool {
        !(self.cleanup_open
            || self.dialog_open
            || self.picker_open
            || self.sync_menu_open
            || self.filter_focused
            || self.commit_field)
    }

    /// Whether a text field may have the keyboard. A question and the
    /// clean-up have none; every other dialog has one.
    pub const fn takes_text(&self) -> bool {
        self.filter_focused
            || self.picker_open
            || self.commit_field
            || (self.dialog_open && !self.question_open && !self.cleanup_open)
    }
}

/// The message of a press. Escape is not here: the app sends
/// [`Message::Escape`] whatever field took the key. While the filter has the
/// keyboard only the arrows that leave it count.
pub fn git_view_key(
    keys: &GitKeys,
    key: &Key,
    modifiers: Modifiers,
    context: KeyContext,
    menu_pressed: bool,
) -> Option<Message> {
    if context.question_open {
        // Escape is left out: the app already sends it.
        return page_key(
            KeyMode::Question,
            key,
            modifiers,
            false,
            || None,
            |found| found,
        )
        .filter(|found| *found != PageKey::Escape)
        .map(Message::QuestionKey);
    }
    if context.cleanup_open {
        return cleanup_key(key, modifiers);
    }
    if context.dialog_open {
        return (modifiers.is_empty() && key.as_ref() == Key::Named(Named::Enter))
            .then_some(Message::Enter);
    }
    if context.picker_open {
        return picker_key(keys, key, modifiers);
    }
    if context.sync_menu_open {
        if let Some(message) = sync_menu_key(key, modifiers) {
            return Some(message);
        }
    }
    if context.filter_focused {
        return None;
    }
    if menu_pressed {
        return Some(Message::OpenMenuKey);
    }
    if let Some(shortcut) = Shortcut::pressed(keys, key, modifiers) {
        let in_commit_list =
            context.area == Area::Commits && !context.in_diff && !context.list_covered;
        if shortcut == Shortcut::ToggleStage && in_commit_list {
            return Some(Message::MarkCommit);
        }
        if shortcut == Shortcut::ToggleStage && context.area == Area::Sidebar {
            return Some(Message::MarkBranch);
        }
        let applies = match shortcut {
            Shortcut::PreviousFile | Shortcut::NextFile => {
                context.in_diff || context.area == Area::Detail
            }
            Shortcut::ToggleStage => context.area == Area::Detail,
            Shortcut::CherryPick => context.area == Area::Commits && !context.list_covered,
            _ => true,
        };
        return applies.then(|| shortcut.message());
    }
    // "/" is a shifted key on some layouts.
    let slash_modifiers = modifiers.is_empty() || modifiers == Modifiers::SHIFT;
    if slash_modifiers && key.as_ref() == Key::Character("/") {
        return Some(Message::FocusFilter);
    }
    if modifiers == Modifiers::SHIFT && key.as_ref() == Key::Named(Named::Tab) {
        return Some(Message::PreviousArea);
    }
    if let Some(split) = context.area.split() {
        return splitter_key(split, key, modifiers);
    }
    let selecting =
        context.area == Area::Sidebar || (context.area == Area::Commits && !context.list_covered);
    if modifiers == Modifiers::SHIFT && selecting {
        match key.as_ref() {
            Key::Named(Named::ArrowUp) => return Some(Message::Extend(-1)),
            Key::Named(Named::ArrowDown) => return Some(Message::Extend(1)),
            _ => {}
        }
    }
    if !modifiers.is_empty() {
        return None;
    }
    match key.as_ref() {
        Key::Named(Named::ArrowUp) => Some(Message::Up),
        Key::Named(Named::ArrowDown) => Some(Message::Down),
        Key::Named(Named::ArrowLeft) => Some(Message::Left),
        Key::Named(Named::ArrowRight) => Some(Message::Right),
        Key::Named(Named::Enter) => Some(Message::Enter),
        Key::Named(Named::Tab) => Some(Message::NextArea),
        Key::Named(Named::F3) if context.in_diff => Some(Message::ViewFile),
        Key::Character("n") if context.in_diff => Some(Message::NextHunk),
        Key::Character("p") if context.in_diff => Some(Message::PreviousHunk),
        _ => None,
    }
}

/// The clean-up dialog: arrows, Space, Tab and Enter. Esc is the app's.
fn cleanup_key(key: &Key, modifiers: Modifiers) -> Option<Message> {
    use crate::cleanup::CleanupMessage as Clean;
    let message = match (key.as_ref(), modifiers) {
        (Key::Named(Named::Tab), m) if m == Modifiers::SHIFT => Clean::Tab(true),
        (_, m) if !m.is_empty() => return None,
        (Key::Named(Named::ArrowUp), _) => Clean::Up,
        (Key::Named(Named::ArrowDown), _) => Clean::Down,
        (Key::Named(Named::ArrowLeft), _) => Clean::Fold(false),
        (Key::Named(Named::ArrowRight), _) => Clean::Fold(true),
        (Key::Named(Named::Space), _) => Clean::Space,
        (Key::Named(Named::Tab), _) => Clean::Tab(false),
        (Key::Named(Named::Enter), _) => Clean::Confirm,
        _ => return None,
    };
    Some(Message::Cleanup(message))
}

/// The open Pull or Push menu: arrows, Enter and the letter of an entry. Other
/// keys, the chords of the menus themselves among them, go on to the shortcuts.
fn sync_menu_key(key: &Key, modifiers: Modifiers) -> Option<Message> {
    if !modifiers.is_empty() {
        return None;
    }
    match key.as_ref() {
        Key::Named(Named::ArrowUp) => Some(Message::Up),
        Key::Named(Named::ArrowDown) => Some(Message::Down),
        Key::Named(Named::Enter) => Some(Message::Enter),
        Key::Character(typed) => {
            let mut letters = typed.chars();
            match (letters.next(), letters.next()) {
                (Some(letter), None) => Some(Message::SyncMenuLetter(letter)),
                _ => None,
            }
        }
        _ => None,
    }
}

/// An open picker keeps the arrows, Enter and its own two keys; the search
/// field gets the rest.
fn picker_key(keys: &GitKeys, key: &Key, modifiers: Modifiers) -> Option<Message> {
    if modifiers == Modifiers::COMMAND && key.as_ref() == Key::Named(Named::Enter) {
        return Some(Message::PickerEnterWithStash);
    }
    if Shortcut::pressed(keys, key, modifiers) == Some(Shortcut::NewBranch) {
        return Some(Message::PickerNewBranch);
    }
    if !modifiers.is_empty() {
        return None;
    }
    match key.as_ref() {
        Key::Named(Named::ArrowUp) => Some(Message::Up),
        Key::Named(Named::ArrowDown) => Some(Message::Down),
        Key::Named(Named::Enter) => Some(Message::PickerSubmit),
        _ => None,
    }
}

/// The arrows on a focused splitter move the bar, Home resets it, Tab goes on.
fn splitter_key(split: Split, key: &Key, modifiers: Modifiers) -> Option<Message> {
    if let Some(message) = key_message(split, split.axis(), split.side(), key, modifiers) {
        return Some(Message::Split(message));
    }
    match key.as_ref() {
        Key::Named(Named::Tab) if modifiers.is_empty() => Some(Message::NextArea),
        _ => None,
    }
}

/// What a press means while a field of the commit box has the keyboard: the
/// commit keys and the jump to the title, and Tab, which would type a tab.
pub fn commit_field_key(keys: &GitKeys, key: &Key, modifiers: Modifiers) -> Option<Message> {
    if key.as_ref() == Key::Named(Named::Tab) {
        return match modifiers {
            m if m.is_empty() => Some(Message::NextArea),
            m if m == Modifiers::SHIFT => Some(Message::PreviousArea),
            _ => None,
        };
    }
    match Shortcut::pressed(keys, key, modifiers)? {
        shortcut @ (Shortcut::Commit | Shortcut::CommitAndPush | Shortcut::FocusCommitTitle) => {
            Some(shortcut.message())
        }
        _ => None,
    }
}

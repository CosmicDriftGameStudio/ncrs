//! The actions of the mail tab with the keys they ship with, and what a press does.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use ncrs_config::keymap::{Chord, ChordTable, ChordTableError, KeyOverride, TabActions};
use ncrs_i18n::{Language, Msg};

use crate::compose::Message as ComposeMessage;
use crate::message::Message;

/// Why `[keys.mail]` cannot be applied: the place of the line in the overrides, and what is
/// wrong with it.
pub type MailKeysError = ChordTableError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    OpenBig,
    SaveAttachments,
    Move,
    Delete,
    Reply,
    ReplyAll,
    NextMail,
    PreviousMail,
    Mailboxes,
    Undo,
}

impl Shortcut {
    pub const ALL: &'static [Self] = &[
        Self::OpenBig,
        Self::SaveAttachments,
        Self::Move,
        Self::Delete,
        Self::Reply,
        Self::ReplyAll,
        Self::NextMail,
        Self::PreviousMail,
        Self::Mailboxes,
        Self::Undo,
    ];

    /// The name of the action in `[keys.mail]`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::OpenBig => "open_big",
            Self::SaveAttachments => "save_attachments",
            Self::Move => "move",
            Self::Delete => "delete",
            Self::Reply => "reply",
            Self::ReplyAll => "reply_all",
            Self::NextMail => "next_mail",
            Self::PreviousMail => "previous_mail",
            Self::Mailboxes => "mailboxes",
            Self::Undo => "undo",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|shortcut| shortcut.name() == name)
    }

    /// The place in [`Self::ALL`], which is where [`MailKeys`] keeps the keys.
    pub fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|shortcut| *shortcut == self)
            .unwrap_or_default()
    }

    /// The key it ships with; `command` is what Cmd or Ctrl is on the platform.
    pub fn default_chord(self, command: Modifiers) -> Chord {
        let named = |held: Modifiers, named: Named| (held, Key::Named(named));
        let none = Modifiers::empty();
        match self {
            Self::OpenBig => named(none, Named::F3),
            Self::SaveAttachments => named(none, Named::F5),
            Self::Move => named(none, Named::F6),
            Self::Delete => named(none, Named::F8),
            Self::Reply => (command, Key::Character("r".into())),
            Self::ReplyAll => (command | Modifiers::SHIFT, Key::Character("r".into())),
            Self::NextMail => named(Modifiers::ALT, Named::ArrowDown),
            Self::PreviousMail => named(Modifiers::ALT, Named::ArrowUp),
            Self::Mailboxes => named(Modifiers::ALT, Named::F1),
            Self::Undo => (command, Key::Character("z".into())),
        }
    }

    pub const fn label_message(self) -> Msg {
        match self {
            Self::OpenBig => Msg::MailViewKeyOpen,
            Self::SaveAttachments => Msg::MailViewKeySave,
            Self::Move => Msg::MailViewKeyMove,
            Self::Delete => Msg::MailViewKeyDelete,
            Self::Reply => Msg::MailViewKeyReply,
            Self::ReplyAll => Msg::MailViewKeyReplyAll,
            Self::NextMail => Msg::MailViewKeyNext,
            Self::PreviousMail => Msg::MailViewKeyPrevious,
            Self::Mailboxes => Msg::MailViewKeyMailboxes,
            Self::Undo => Msg::MailViewKeyUndo,
        }
    }

    pub fn message(self) -> Message {
        match self {
            Self::OpenBig => Message::OpenBig,
            Self::SaveAttachments => Message::SaveAttachments,
            Self::Move => Message::Move,
            Self::Delete => Message::Delete,
            Self::Reply => Message::Reply,
            Self::ReplyAll => Message::ReplyAll,
            Self::NextMail => Message::NextMail,
            Self::PreviousMail => Message::PreviousMail,
            Self::Mailboxes => Message::OpenMailboxes,
            Self::Undo => Message::Undo,
        }
    }
}

/// The keys of every action of the tab, the first one of an action is the one shown.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MailKeys {
    /// By [`Shortcut::index`].
    table: ChordTable,
}

impl Default for MailKeys {
    fn default() -> Self {
        Self::defaults_for(cfg!(target_os = "macos"))
    }
}

impl MailKeys {
    /// The keys the actions ship with on a Mac (`mac`) or elsewhere, whatever this binary runs on.
    pub fn defaults_for(mac: bool) -> Self {
        let command = if mac {
            Modifiers::LOGO
        } else {
            Modifiers::CTRL
        };
        Self {
            table: ChordTable::new(
                Shortcut::ALL
                    .iter()
                    .map(|&shortcut| vec![shortcut.default_chord(command)])
                    .collect(),
            ),
        }
    }

    /// The default keys with the actions of `overrides` rebound: a named action loses its
    /// default key and gets exactly the listed ones, `[]` leaves it without a key.
    pub fn with_overrides(overrides: &[KeyOverride], mac: bool) -> Result<Self, MailKeysError> {
        let table = Self::defaults_for(mac).table.with_overrides(
            overrides,
            &TabActions {
                table: "mail",
                place_of: |name| Shortcut::from_name(name).map(Shortcut::index),
                name_of: |index| {
                    Shortcut::ALL
                        .get(index)
                        .map_or("", |shortcut| shortcut.name())
                },
                retired: &["ask_hermes"],
            },
        )?;
        Ok(Self { table })
    }

    /// The keys of one action, the one shown first.
    pub fn chords(&self, shortcut: Shortcut) -> &[Chord] {
        self.table.chords(shortcut.index())
    }

    pub fn pressed(&self, key: &Key, modifiers: Modifiers) -> Option<Shortcut> {
        let index = self.table.pressed(key, modifiers)?;
        Shortcut::ALL.get(index).copied()
    }

    /// The first key of the action as this platform spells it; empty for an action without a key.
    pub fn label(&self, shortcut: Shortcut) -> String {
        self.table.label(shortcut.index())
    }
}

/// What has the keyboard besides the list.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct KeyMode {
    pub confirm_open: bool,
    pub move_open: bool,
    pub row_menu_open: bool,
    pub compose_open: bool,
    pub draft_ask_open: bool,
    pub suggestions_open: bool,
}

/// The keys while the form is open: the fields take every other key themselves.
fn compose_key(key: &Key, modifiers: Modifiers, mode: KeyMode) -> Option<Message> {
    let command = if cfg!(target_os = "macos") {
        Modifiers::LOGO
    } else {
        Modifiers::CTRL
    };
    if mode.draft_ask_open {
        if !modifiers.is_empty() {
            return None;
        }
        return match key.as_ref() {
            Key::Named(Named::Tab | Named::ArrowLeft | Named::ArrowRight) => {
                Some(Message::ComposeSwitchAsk)
            }
            Key::Named(Named::Enter) => Some(Message::ComposeEnterAsk),
            _ => None,
        };
    }
    match key.as_ref() {
        Key::Named(Named::Enter) if modifiers == command => {
            Some(Message::Compose(ComposeMessage::Send))
        }
        Key::Named(Named::Tab) if modifiers.is_empty() => {
            Some(Message::Compose(ComposeMessage::NextField))
        }
        Key::Named(Named::ArrowUp) if modifiers.is_empty() && mode.suggestions_open => {
            Some(Message::Compose(ComposeMessage::SuggestionUp))
        }
        Key::Named(Named::ArrowDown) if modifiers.is_empty() && mode.suggestions_open => {
            Some(Message::Compose(ComposeMessage::SuggestionDown))
        }
        _ => None,
    }
}

/// The keys of the plan beside the list: 1 to 3 answer for the mail at the bar, ? the explanation,
/// Option and Left the tree. Menus that are not the plan ignore them.
fn plan_key(key: &Key, modifiers: Modifiers) -> Option<Message> {
    let plain = modifiers.difference(Modifiers::SHIFT).is_empty();
    match key.as_ref() {
        Key::Character("1") if plain => Some(Message::MenuChoice(1)),
        Key::Character("2") if plain => Some(Message::MenuChoice(2)),
        Key::Character("3") if plain => Some(Message::MenuChoice(3)),
        Key::Character("?") if plain => Some(Message::ToggleExplanation),
        Key::Named(Named::ArrowLeft) if modifiers == Modifiers::ALT => Some(Message::ToggleTree),
        _ => None,
    }
}

/// The message of a press. Escape is not here: the app sends [`Message::Escape`] whatever
/// field took the key.
pub fn mail_key(
    keys: &MailKeys,
    key: &Key,
    modifiers: Modifiers,
    mode: KeyMode,
) -> Option<Message> {
    if mode.compose_open {
        return compose_key(key, modifiers, mode);
    }
    if mode.confirm_open {
        if !modifiers.is_empty() {
            return None;
        }
        return match key.as_ref() {
            Key::Named(Named::Tab | Named::ArrowLeft | Named::ArrowRight) => {
                Some(Message::ConfirmSwitchFocus)
            }
            Key::Named(Named::Enter) => Some(Message::ConfirmEnter),
            _ => None,
        };
    }
    if mode.move_open || mode.row_menu_open {
        if let Some(message) = plan_key(key, modifiers) {
            return Some(message);
        }
        if !modifiers.is_empty() {
            return None;
        }
        return match key.as_ref() {
            Key::Named(Named::ArrowUp) => Some(Message::MenuUp),
            Key::Named(Named::ArrowDown) => Some(Message::MenuDown),
            Key::Named(Named::Enter) => Some(Message::MenuEnter),
            Key::Named(Named::ArrowLeft) => Some(Message::MenuSide(-1)),
            Key::Named(Named::ArrowRight | Named::Tab) => Some(Message::MenuSide(1)),
            Key::Named(Named::Space) => Some(Message::MenuSpace),
            _ => None,
        };
    }
    if let Some(shortcut) = keys.pressed(key, modifiers) {
        return Some(shortcut.message());
    }
    if !modifiers.is_empty() {
        return None;
    }
    match key.as_ref() {
        Key::Named(Named::ArrowUp) => Some(Message::Up),
        Key::Named(Named::ArrowDown) => Some(Message::Down),
        Key::Named(Named::PageUp) => Some(Message::PageUp),
        Key::Named(Named::PageDown) => Some(Message::PageDown),
        Key::Named(Named::Home) => Some(Message::First),
        Key::Named(Named::End) => Some(Message::Last),
        Key::Named(Named::Enter) => Some(Message::Enter),
        Key::Named(Named::Tab) => Some(Message::SwitchPane),
        Key::Named(Named::Space) => Some(Message::ToggleMark),
        _ => None,
    }
}

/// Every action the command list offers while the mail tab is shown, with its label and key.
/// The place in the list is what the app sends back to [`message_of_command`].
pub fn commands(lang: Language, keys: &MailKeys) -> Vec<(String, String)> {
    Shortcut::ALL
        .iter()
        .map(|shortcut| {
            (
                lang.text(shortcut.label_message()).to_owned(),
                keys.label(*shortcut),
            )
        })
        .collect()
}

/// The message of the command at `place` in [`commands`].
pub fn message_of_command(place: usize) -> Option<Message> {
    Shortcut::ALL.get(place).map(|shortcut| shortcut.message())
}

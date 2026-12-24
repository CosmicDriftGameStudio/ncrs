//! What a key does while the search view is up.

use iced::keyboard::{Key, Modifiers};
use ncrs_ui_kit::page::keys::{page_key, KeyMode};

use crate::message::SearchMessage;

#[derive(Debug, Clone, PartialEq)]
pub enum SearchKey {
    Message(SearchMessage),
    /// The key is bound to something that is not the search's: the app sends
    /// that binding on.
    Bound,
}

/// What the app resolved from the press before the search decides.
#[derive(Debug, Clone, Default)]
pub struct SearchKeyFacts {
    /// The search's version of the binding, when it is a tagging or toggle
    /// message.
    pub tag_or_toggle: Option<SearchMessage>,
    /// The press is bound to something and is not a key a text field types.
    pub bound_untyped: bool,
    /// The character a press types into the query, when it types one.
    pub type_ahead: Option<String>,
}

/// Keys while the search view is up. A text field captures what it types, so what arrives here in
/// `KeyMode::Field` is not text (arrows, function keys, chords); on the hits and the origin every
/// key arrives.
pub fn search_key(
    mode: KeyMode,
    key: &Key,
    held: Modifiers,
    facts: SearchKeyFacts,
) -> Option<SearchKey> {
    let message = |message| Some(SearchKey::Message(message));
    // First, for its keys mean something else to the page keys (Space, Shift+arrows) or are
    // typing (`*`), and the Alt chords work in a text field, too.
    if let Some(tagging) = facts.tag_or_toggle {
        return message(tagging);
    }
    if let Some(pressed) = page_key(mode, key, held, false, || None, SearchMessage::Key) {
        return message(pressed);
    }
    if facts.bound_untyped {
        return Some(SearchKey::Bound);
    }
    message(SearchMessage::AppendToQuery(facts.type_ahead?))
}

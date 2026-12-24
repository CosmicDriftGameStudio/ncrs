//! The status bar: the keys that work at this moment.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::Element;
use ncrs_config::keymap::chord_label;
use ncrs_i18n::Msg;
use ncrs_ui_kit::format::menu_key_label;
use ncrs_ui_kit::kit::ENTER_KEY;
use ncrs_ui_kit::page::status_keys::{keys_over_the_list, KeyHint};
use ncrs_ui_kit::page_status_bar::{page_status_bar, DiskWarning, PageStatusBar, PageStatusLine};

use crate::ctx::ViewCtx;
use crate::message::Message;
use crate::panes::{tab_stops, Area, Layout};
use crate::state::State;
use crate::store::Kind;
use crate::tree::RowKey;

const UP_DOWN: &str = "\u{2191}\u{2193}";
const LEFT_RIGHT: &str = "\u{2190}\u{2192}";

pub fn status_bar<'a>(state: &State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let hints = key_hints(state, ctx);
    let keys: Vec<(&str, &str)> = hints
        .iter()
        .map(|(key, does)| (key.as_str(), ctx.lang.text(*does)))
        .collect();
    let line = state
        .problem
        .as_deref()
        .map_or(PageStatusLine::Keys(&keys), PageStatusLine::Failure);
    page_status_bar(
        PageStatusBar {
            mode: ctx.lang.text(Msg::NotesMode),
            line,
            right: state
                .is_typing()
                .then(|| ctx.lang.text(Msg::NotesSavesTyping)),
        },
        DiskWarning::of(ctx.disk_warning, ctx.lang, Message::AskWhyDiskFull)
            .map(|warning| warning.with_key(ctx.space_key)),
        ctx.palette,
    )
}

/// The keys of whoever has them, in the order of the bar.
pub fn key_hints(state: &State, ctx: ViewCtx<'_>) -> Vec<KeyHint> {
    let layout = Layout::of(state, ctx.window.width, ctx.panes);
    let bar = state
        .nav
        .focus
        .bar(&tab_stops(state, layout.preview_is_shown()))
        .map(|(_, axis, _)| axis);
    let chord = |held, named| chord_label(held, &Key::Named(named));
    let plain = |named| chord(Modifiers::empty(), named);
    let command = |letter: &str| chord_label(Modifiers::COMMAND, &Key::Character(letter.into()));
    let named = |name| ctx.lang.text(name).to_owned();
    let tab = (named(Msg::SpaceKeyNameTab), Msg::SpaceKeyNextArea);
    let escape = |does| (named(Msg::SpaceKeyNameEscape), does);
    let making = [
        (command("n"), Msg::NotesKeyNewNote),
        (plain(Named::F7), Msg::NotesKeyNewFolder),
    ];

    if state.is_typing() {
        let mut hints = vec![
            escape(Msg::SpaceKeyBack),
            (chord(Modifiers::SHIFT, Named::Tab), Msg::SpaceKeyNextArea),
            (command("f"), Msg::SpaceKeySearch),
        ];
        hints.extend(making);
        return hints;
    }
    if let Some(hints) = keys_over_the_list(state.key_mode(), bar, ctx.lang) {
        return hints;
    }
    let leaves = escape(if state.editing() || state.searching() {
        Msg::SpaceKeyBack
    } else {
        Msg::SplitterEscapeCloses
    });
    let enter = |does| (ENTER_KEY.to_owned(), does);
    let edit_or_unlock = if state.shown_is_locked() {
        Msg::NotesKeyUnlock
    } else {
        Msg::PageKeyEdit
    };
    let mut hints = Vec::new();
    if state.has_keys(Area::Note) {
        if !state.shown_is_locked() {
            hints.push((UP_DOWN.to_owned(), Msg::SpaceKeyScroll));
        }
        hints.push(enter(edit_or_unlock));
        hints.extend(making);
        hints.extend([tab, leaves]);
        return hints;
    }

    let cursor = state.cursor();
    if let Some(key) = &cursor {
        let is_shown = matches!(key, RowKey::Note(path) if state.current.as_ref() == Some(path));
        hints.push((UP_DOWN.to_owned(), Msg::SpaceKeyChoose));
        if !state.searching() {
            hints.push((LEFT_RIGHT.to_owned(), Msg::MonitorHintKeyFold));
        }
        hints.push(enter(if is_shown {
            edit_or_unlock
        } else {
            Msg::MonitorHintKeyOpen
        }));
    }
    hints.extend(making);
    // The group of the notes on files is no folder, and a note on a file has the name and the
    // place of that file.
    let is_row = !matches!(cursor, None | Some(RowKey::Files));
    let is_on_a_file = matches!(&cursor, Some(RowKey::Note(path))
        if state.note(path).is_some_and(|note| note.kind != Kind::Topic));
    if is_row && !is_on_a_file {
        hints.push((chord(Modifiers::SHIFT, Named::F6), Msg::PageKeyRename));
        hints.push((plain(Named::F6), Msg::NotesKeyMove));
    }
    if is_row {
        hints.push((plain(Named::F8), Msg::SpaceKeyTrash));
    }
    hints.push(("/".to_owned(), Msg::SpaceKeySearch));
    if is_row {
        hints.push((menu_key_label().to_owned(), Msg::ReposKeyMenu));
    }
    hints.extend([tab, leaves]);
    hints
}

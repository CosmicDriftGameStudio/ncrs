//! What every key does on every page, as a table in `page_keys.txt`.
//!
//! It only looks at what comes out: the message of a key, what the Mac menu enables. How the
//! routing keeps its state is free to change; a line of the table is not.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use iced::event::{Event, Status};
use iced::keyboard::key::{Named, NativeCode, Physical};
use iced::keyboard::{Event as KeyEvent, Location};

use crate::app::keys::route_press;
use crate::app::*;

#[path = "page_keys_fixtures.rs"]
mod page_keys_fixtures;
#[path = "page_presses_tests.rs"]
mod page_presses_tests;

const TABLE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/app/tests/page_keys.txt");
const WRITE_VARIABLE: &str = "NCRS_WRITE_KEY_TABLE";
const NOTHING: &str = "nothing";
const SEVERAL: &str = " MESSAGES: ";
const CAPTURED: &str = "captured: ";
const MENU_ENABLES: &str = "Mac menu enables";
const TEXT_FIELD: &str = "text field has the keys";
const ARROW: &str = " <- ";
const PAGE: &str = "== ";
const HEADER: &str = "\
What comes out of every key, per page. Written by page_keys_tests.rs, not by hand.
A key is one no text field took; \"captured\" is one a text field took, listed only where it does something.
\"2 MESSAGES\": two readers answer the same key press.
";

const ARROWS: [Named; 4] = [
    Named::ArrowUp,
    Named::ArrowDown,
    Named::ArrowLeft,
    Named::ArrowRight,
];
const OTHER_NAMED: [Named; 23] = [
    Named::PageUp,
    Named::PageDown,
    Named::Home,
    Named::End,
    Named::Enter,
    Named::Space,
    Named::Tab,
    Named::Escape,
    Named::Backspace,
    Named::Delete,
    Named::ContextMenu,
    Named::F1,
    Named::F2,
    Named::F3,
    Named::F4,
    Named::F5,
    Named::F6,
    Named::F7,
    Named::F8,
    Named::F9,
    Named::F10,
    Named::F11,
    Named::F12,
];

struct Press {
    label: String,
    key: Key,
    modifiers: Modifiers,
}

fn presses() -> Vec<Press> {
    let mut all = Vec::new();
    let mut add = |prefix: &str, key: Key, modifiers: Modifiers| {
        let name = match &key {
            Key::Named(named) => format!("{named:?}").replace("Arrow", ""),
            Key::Character(character) => character.to_string(),
            Key::Unidentified => "Unidentified".to_owned(),
        };
        all.push(Press {
            label: format!("{prefix}{name}"),
            key,
            modifiers,
        });
    };
    for named in ARROWS.into_iter().chain(OTHER_NAMED) {
        add("", Key::Named(named), Modifiers::empty());
        add("Shift+", Key::Named(named), Modifiers::SHIFT);
    }
    for named in ARROWS.into_iter().chain([Named::Enter, Named::Tab]) {
        add("Cmd+", Key::Named(named), Modifiers::COMMAND);
        add("Alt+", Key::Named(named), Modifiers::ALT);
    }
    for character in ["a", "r", "x", "/", "*", "1"] {
        add("", Key::Character(character.into()), Modifiers::empty());
    }
    for letter in 'a'..='z' {
        let key = || Key::Character(letter.to_string().into());
        add("Cmd+", key(), Modifiers::COMMAND);
        add("Cmd+Shift+", key(), Modifiers::COMMAND | Modifiers::SHIFT);
    }
    all
}

fn key_event(key: &Key, modifiers: Modifiers) -> Event {
    Event::Keyboard(KeyEvent::KeyPressed {
        key: key.clone(),
        modified_key: key.clone(),
        physical_key: Physical::Unidentified(NativeCode::Unidentified),
        location: Location::Standard,
        modifiers,
        text: None,
        repeat: false,
    })
}

/// Both readers of an ignored key, in the order the subscription asks them.
fn ignored_key(app: &App, press: &Press) -> Vec<Message> {
    let first = app
        .input
        .lock()
        .handle(&key_event(&press.key, press.modifiers), Status::Ignored);
    let second = route_press(
        &app.prompt_key_state(),
        press.key.clone(),
        Physical::Unidentified(NativeCode::Unidentified),
        press.modifiers,
        false,
    );
    first.into_iter().chain(second).collect()
}

fn option_tap(app: &App) -> Vec<Message> {
    let mut input = app.input.lock();
    [
        Event::Keyboard(KeyEvent::ModifiersChanged(Modifiers::ALT)),
        key_event(&Key::Named(Named::Alt), Modifiers::ALT),
        Event::Keyboard(KeyEvent::ModifiersChanged(Modifiers::empty())),
    ]
    .iter()
    .filter_map(|event| input.handle(event, Status::Ignored))
    .collect()
}

fn outcome(messages: &[Message]) -> String {
    match messages {
        [] => NOTHING.to_owned(),
        [one] => format!("{one:?}"),
        several => {
            let listed: Vec<String> = several.iter().map(|one| format!("{one:?}")).collect();
            format!("{}{SEVERAL}{}", several.len(), listed.join(" AND "))
        }
    }
}

/// The block of one page: every distinct outcome with the keys that lead to it.
fn block(name: &str, app: &mut App) -> String {
    app.publish_key_state();
    let mut keys_of: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut add = |left: String, right: String| keys_of.entry(left).or_default().push(right);
    add(outcome(&option_tap(app)), "Option tap".to_owned());
    for press in presses() {
        add(outcome(&ignored_key(app, &press)), press.label.clone());
        let captured = app
            .input
            .lock()
            .handle(&key_event(&press.key, press.modifiers), Status::Captured);
        if let Some(message) = captured {
            add(format!("{CAPTURED}{message:?}"), press.label);
        }
    }
    let availability = app.menu_state().availability;
    for action in KeyAction::ALL {
        if availability.enables(*action) {
            add(MENU_ENABLES.to_owned(), action.name().to_owned());
        }
    }
    add(TEXT_FIELD.to_owned(), app.text_field_has_keys().to_string());

    let mut text = format!("{PAGE}{name}\n");
    for (left, keys) in keys_of {
        let _ = writeln!(text, "{left}{ARROW}{}", keys.join(", "));
    }
    text
}

/// Page and key to what the table says about them.
fn cells(table: &str) -> BTreeMap<(String, String), String> {
    let mut found = BTreeMap::new();
    let mut page = String::new();
    for line in table.lines() {
        if let Some(name) = line.strip_prefix(PAGE) {
            page = name.to_owned();
        }
        let Some((left, keys)) = line.rsplit_once(ARROW) else {
            continue;
        };
        for key in keys.split(", ") {
            let (cell, says) = if left == MENU_ENABLES {
                (format!("Mac menu {key}"), "enabled")
            } else if left == TEXT_FIELD {
                (TEXT_FIELD.to_owned(), key)
            } else if let Some(message) = left.strip_prefix(CAPTURED) {
                (format!("captured {key}"), message)
            } else {
                (key.to_owned(), left)
            };
            found.insert((page.clone(), cell), says.to_owned());
        }
    }
    found
}

/// The changed keys, the ones that changed the same way together.
fn difference(recorded: &str, now: &str) -> String {
    let (old, new) = (cells(recorded), cells(now));
    let mut changes: BTreeMap<(&str, &str), BTreeMap<&str, Vec<&str>>> = BTreeMap::new();
    for cell in old
        .keys()
        .chain(new.keys().filter(|cell| !old.contains_key(*cell)))
    {
        let was = old.get(cell).map_or(NOTHING, String::as_str);
        let is = new.get(cell).map_or(NOTHING, String::as_str);
        if was != is {
            let pages = changes.entry((was, is)).or_default();
            pages.entry(&cell.0).or_default().push(&cell.1);
        }
    }
    let mut text = String::new();
    for ((was, is), pages) in changes {
        let _ = writeln!(text, "was: {was}\nnow: {is}");
        for (page, keys) in pages {
            let _ = writeln!(text, "  on {page}: {}", keys.join(", "));
        }
    }
    text
}

#[tokio::test]
async fn every_key_does_on_every_page_what_the_table_says() {
    // The keys and the pages differ per system and in the App Store build.
    if !ncrs_ui_kit::snapshot_support::REFERENCES_COMPARABLE || cfg!(feature = "sandbox") {
        return;
    }
    let blocks: Vec<String> = page_keys_fixtures::PAGES
        .iter()
        .map(|(name, page)| block(name, &mut page()))
        .collect();
    let now = format!("{HEADER}\n{}", blocks.join("\n"));
    if std::env::var_os(WRITE_VARIABLE).is_some() {
        std::fs::write(TABLE, &now).unwrap();
        panic!("wrote {TABLE}: read its diff, then run again without {WRITE_VARIABLE}");
    }
    assert!(
        !now.contains(SEVERAL),
        "one press is one message, on every page"
    );
    let recorded = std::fs::read_to_string(TABLE).unwrap();
    let changed = difference(&recorded, &now);
    assert!(
        changed.is_empty(),
        "keys changed; if that is meant, run once with {WRITE_VARIABLE}=1\n\n{changed}"
    );
}

#[test]
fn a_difference_names_page_key_old_and_new_message() {
    let recorded = "== panels\nCopy <- F5, F6\nnothing <- F7\nMac menu enables <- copy\n";
    let now = "== panels\nCopy <- F5\nMove <- F6\nnothing <- F7\n";
    assert_eq!(
        difference(recorded, now),
        "was: Copy\nnow: Move\n  on panels: F6\n\
         was: enabled\nnow: nothing\n  on panels: Mac menu copy\n"
    );
    assert_eq!(difference(now, now), "");
}

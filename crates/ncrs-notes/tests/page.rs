//! The notes tab by its keys, as a person uses it: the list, the search, the menu, the questions,
//! the note and the text.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{write, FolderTrash};
use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::widget::text_editor::{Action as TextAction, Edit};
use iced::Size;
use ncrs_config::keymap::chord_label;
use ncrs_i18n::{Language, Msg};
use ncrs_notes::crypt::NoteKey;
use ncrs_notes::manage::Dialog;
use ncrs_notes::panes::tab_stops;
use ncrs_notes::status::key_hints;
use ncrs_notes::store::scan;
use ncrs_notes::tree::RowKey;
use ncrs_notes::vault::{MemoryKeyStore, Vault};
use ncrs_notes::{
    flush_now, notes_key, update, Action, Area, Ctx, Message, Mode, SavedPanes, Split, State,
    TrashSlot, ViewCtx,
};
use ncrs_ui_kit::format::{menu_key_label, DateFormat};
use ncrs_ui_kit::page::keys::KeyMode;
use ncrs_ui_kit::page::list_page::PageMessage;
use ncrs_ui_kit::page::test_support::{Rig, WINDOW};
use ncrs_ui_kit::palette::ThemePreset;

const FOLDERS: [&str; 6] = ["Books", "Car", "Garden", "House", "Taxes", "Travel"];
const NOTED_FILE: &str = "/home/anna/Offer.pdf";

struct Tab {
    root: tempfile::TempDir,
    bin: tempfile::TempDir,
    rig: Rig<State, Ctx, Message, Action>,
}

/// Ten notes in each of six folders and one on a file; no note is shown.
fn tab() -> Tab {
    let root = tempfile::tempdir().unwrap();
    let bin = tempfile::tempdir().unwrap();
    for folder in FOLDERS {
        for number in 0..10 {
            write(
                root.path(),
                &format!("{folder}/{folder} {number}.md"),
                &format!("Number {number} about {folder}\n"),
            );
        }
    }
    write(
        root.path(),
        ".files/Offer-1a2b3c4d.md",
        &format!("---\nfile: {NOTED_FILE}\n---\nValid until December.\n"),
    );
    let mut state = State::new(root.path().to_owned());
    state.open = true;
    state.vault = Vault::with_store(Arc::new(MemoryKeyStore::default()));
    state.trash = TrashSlot::new(Arc::new(FolderTrash {
        folder: bin.path().to_owned(),
    }));
    let rig = Rig {
        state,
        ctx: Ctx {
            lang: Language::English,
            window_width: WINDOW.width,
            panes: SavedPanes::default(),
        },
        key: |notes, _, key, held| {
            let menu_pressed = *key == Key::Named(Named::ContextMenu);
            notes_key(notes.key_mode(), notes.editing(), key, held, menu_pressed)
        },
        update: |notes, message, ctx| update(notes, message, ctx).1.into_iter().collect(),
        answers: |action| match action {
            Action::Picked(message) => Some(vec![(**message).clone()]),
            _ => None,
        },
    };
    let mut tab = Tab { root, bin, rig };
    tab.read_again();
    tab
}

fn folder(name: &str) -> RowKey {
    RowKey::Folder(PathBuf::from(name))
}

impl Tab {
    fn press(&mut self, chords: &str) -> Vec<Action> {
        self.rig.press(chords)
    }

    fn page(&mut self, message: PageMessage<RowKey>) {
        self.rig.send(Message::Page(message));
    }

    fn read_again(&mut self) {
        let found = scan(self.root.path());
        self.rig.send(Message::Loaded(Box::new(found)));
    }

    fn state(&mut self) -> &mut State {
        &mut self.rig.state
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.root.path().join(relative)
    }

    fn note(&self, relative: &str) -> RowKey {
        RowKey::Note(self.path(relative))
    }

    fn file_note(&self) -> RowKey {
        self.note(".files/Offer-1a2b3c4d.md")
    }

    fn put_cursor(&mut self, key: RowKey) {
        self.state().put_cursor(key);
    }

    fn cursor(&self) -> Option<RowKey> {
        self.rig.state.cursor()
    }

    /// The place of the cursor in the list.
    fn at(&self) -> usize {
        let cursor = self.cursor().unwrap();
        let stops = self.rig.state.stops();
        stops.iter().position(|stop| stop.key == cursor).unwrap()
    }

    fn is_unfolded(&self, key: &RowKey) -> bool {
        self.rig.state.is_unfolded(key)
    }

    fn search(&mut self, text: &str) {
        self.press("/");
        self.page(PageMessage::Typed(text.to_owned()));
    }

    /// Shows a note as a click does; its folder is open then.
    fn show(&mut self, folder: &str, name: &str) -> PathBuf {
        self.state().open_folder(Path::new(folder));
        let path = self.path(&format!("{folder}/{name}"));
        self.rig.send(Message::Pressed(RowKey::Note(path.clone())));
        path
    }

    fn type_text(&mut self, text: &str) {
        let paste = Edit::Paste(Arc::new(text.to_owned()));
        self.rig.send(Message::Edited(TextAction::Edit(paste)));
    }

    fn bar(&self) -> Option<Split> {
        let state = &self.rig.state;
        let stops = tab_stops(state, state.editing());
        state.nav.focus.bar(&stops).map(|(bar, ..)| bar)
    }

    fn unlock(&mut self, at: Instant) {
        let key = NoteKey::generate().unwrap();
        self.rig.send(Message::Unlocked(Ok(Some(key)), at));
        assert!(
            self.rig.state.vault.is_unlocked(),
            "the key opens the vault"
        );
    }
}

#[test]
fn home_end_and_the_page_keys_walk_the_tree_and_the_hits() {
    let mut tab = tab();
    for folder in FOLDERS {
        tab.state().open_folder(Path::new(folder));
    }
    let rows = tab.rig.state.stops().len();
    assert_eq!(rows, 6 + 60 + 2);
    // Twenty rows of the tree fit; a page leaves one of them in sight.
    tab.page(PageMessage::Sized(Size::new(256.0, 440.0)));
    tab.press("home");
    assert_eq!(tab.at(), 0);
    tab.press("pagedown");
    assert_eq!(tab.at(), 19);
    tab.press("pageup");
    assert_eq!(tab.at(), 0);
    tab.press("end");
    assert_eq!(tab.at(), rows - 1);

    tab.search("about");
    tab.press("enter");
    assert_eq!(tab.rig.state.stops().len(), 60);
    assert_eq!(tab.at(), 0);
    // Seven of the taller hits fit.
    tab.press("pagedown");
    assert_eq!(tab.at(), 6);
    tab.press("end");
    assert_eq!(tab.at(), 59);
    tab.press("home");
    assert_eq!(tab.at(), 0);
}

#[test]
fn the_side_keys_and_enter_fold_and_a_new_read_keeps_the_place() {
    let mut tab = tab();
    let books = folder("Books");
    tab.press("home");
    assert_eq!(tab.cursor(), Some(books.clone()));
    for (chord, is_open) in [
        ("right", true),
        ("left", false),
        ("enter", true),
        ("enter", false),
    ] {
        tab.press(chord);
        assert_eq!(tab.is_unfolded(&books), is_open, "after {chord}");
        assert_eq!(tab.cursor(), Some(books.clone()));
    }

    tab.press("end");
    assert_eq!(tab.cursor(), Some(tab.file_note()));
    tab.press("left");
    assert_eq!(tab.cursor(), Some(RowKey::Files));
    tab.press("left");
    assert!(!tab.is_unfolded(&RowKey::Files));
    tab.press("enter");
    assert!(tab.is_unfolded(&RowKey::Files));

    tab.press("home right down down down");
    let third = tab.note("Books/Books 2.md");
    assert_eq!(tab.cursor(), Some(third.clone()));
    tab.read_again();
    assert_eq!(tab.cursor(), Some(third));
    assert!(tab.is_unfolded(&books));
}

#[test]
fn deleting_starts_on_cancel_and_leaves_the_cursor_at_its_place() {
    let mut tab = tab();
    tab.state().open_folder(Path::new("Car"));
    tab.put_cursor(tab.note("Car/Car 4.md"));
    tab.press("f8 enter");
    assert!(tab.rig.state.dialog.is_none());
    assert!(tab.path("Car/Car 4.md").exists());

    tab.press("f8 tab enter");
    assert!(!tab.path("Car/Car 4.md").exists());
    assert!(tab.bin.path().join("Car 4.md").exists());
    assert_eq!(tab.cursor(), Some(tab.note("Car/Car 5.md")));

    // The panels mark the files that have a note.
    assert!(tab.rig.state.noted.contains(Path::new(NOTED_FILE)));
    tab.put_cursor(tab.file_note());
    tab.press("f8 tab enter");
    assert!(!tab.rig.state.noted.contains(Path::new(NOTED_FILE)));
}

#[tokio::test]
async fn a_hit_is_opened_and_edited_and_escape_leads_back_to_it_in_the_tree() {
    let mut tab = tab();
    let wanted = tab.note("Car/Car 4.md");
    tab.press("home");
    tab.search("car 4");
    assert_eq!(tab.rig.state.key_mode(), KeyMode::Field);
    tab.press("enter");
    assert_eq!(tab.rig.state.key_mode(), KeyMode::List);
    assert_eq!(tab.cursor(), Some(wanted.clone()));
    assert_eq!(tab.rig.state.current, None);

    tab.press("enter");
    assert_eq!(tab.rig.state.current, Some(tab.path("Car/Car 4.md")));
    assert!(tab.rig.state.searching());
    tab.press("enter");
    assert!(tab.rig.state.is_typing());

    assert!(tab.press("esc").is_empty());
    assert!(!tab.rig.state.editing());
    assert!(tab.rig.state.searching());
    assert!(tab.press("esc").is_empty());
    assert!(!tab.rig.state.searching());
    assert_eq!(tab.cursor(), Some(wanted));
    assert!(tab.is_unfolded(&folder("Car")));
    assert_eq!(tab.press("esc"), [Action::Close]);
}

#[test]
fn a_search_left_without_opening_a_hit_goes_back_to_where_it_began() {
    let mut tab = tab();
    tab.put_cursor(folder("Taxes"));
    tab.search("about");
    tab.press("enter down down esc");
    assert_eq!(tab.cursor(), Some(folder("Taxes")));
}

#[test]
fn a_deleted_hit_leaves_the_end_of_the_search_on_its_folder() {
    let mut tab = tab();
    tab.search("4 about car");
    tab.press("enter enter f8 tab enter esc");
    assert!(!tab.path("Car/Car 4.md").exists());
    assert_eq!(tab.cursor(), Some(folder("Car")));
}

#[test]
fn a_hit_is_renamed_moved_and_deleted() {
    let mut tab = tab();
    tab.search("4 about car");
    tab.press("enter shift+f6");
    tab.rig.send(Message::RenameInput("Wheel".to_owned()));
    tab.rig.send(Message::RenameSubmit);
    assert!(tab.path("Car/Wheel.md").exists());
    assert_eq!(tab.cursor(), Some(tab.note("Car/Wheel.md")));

    tab.press("f6");
    let Some(Dialog::Move(ask)) = &tab.rig.state.dialog else {
        panic!("no move question is open");
    };
    let is_house = |offered: &PathBuf| offered == Path::new("House");
    let house = ask.folders.iter().position(is_house).unwrap();
    tab.press("home");
    for _ in 0..house {
        tab.press("down");
    }
    tab.press("enter");
    assert!(tab.path("House/Wheel.md").exists());
    assert_eq!(tab.cursor(), Some(tab.note("House/Wheel.md")));

    tab.press("f8 tab enter");
    assert!(!tab.path("House/Wheel.md").exists());
    assert!(tab.rig.state.hits.is_empty());
}

#[test]
fn a_renamed_folder_stays_open_with_the_folders_below_it() {
    let mut tab = tab();
    write(tab.root.path(), "House/Attic/Boxes.md", "Eleven\n");
    tab.read_again();
    tab.state().open_folder(Path::new("House/Attic"));
    tab.put_cursor(folder("House"));
    tab.press("shift+f6");
    tab.rig.send(Message::RenameInput("Home".to_owned()));
    tab.rig.send(Message::RenameSubmit);
    assert_eq!(tab.cursor(), Some(folder("Home")));
    assert!(tab.is_unfolded(&folder("Home")));
    assert!(tab.is_unfolded(&folder("Home/Attic")));
}

#[test]
fn the_menu_opens_at_folders_and_notes_and_runs_what_it_offers() {
    let mut tab = tab();
    tab.state().open_folder(Path::new("Car"));
    for key in [folder("Car"), tab.note("Car/Car 4.md")] {
        tab.put_cursor(key.clone());
        tab.press("menu");
        assert_eq!(tab.rig.state.key_mode(), KeyMode::Menu);
        tab.press("menu");
        assert_eq!(tab.rig.state.key_mode(), KeyMode::List);

        tab.press("menu end enter");
        assert!(
            matches!(&tab.rig.state.dialog, Some(Dialog::Delete(ask)) if ask.target == key),
            "the last entry asks to delete"
        );
        tab.press("esc");
    }
    tab.put_cursor(RowKey::Files);
    tab.press("menu");
    assert_eq!(tab.rig.state.key_mode(), KeyMode::List);

    let on_a_file = tab.file_note();
    let entries = |open: &mut Tab| {
        open.page(PageMessage::MenuAt(on_a_file.clone()));
        let menu = open.rig.state.nav.page.menu().unwrap();
        menu.groups().iter().flatten().count()
    };
    tab.unlock(Instant::now());
    assert_eq!(entries(&mut tab), 2);
    tab.press("home enter");
    assert!(!tab.rig.state.vault.is_unlocked());
    assert_eq!(entries(&mut tab), 1);
    tab.press("enter");
    assert!(matches!(tab.rig.state.dialog, Some(Dialog::Delete(_))));
}

#[test]
fn tab_walks_round_and_the_row_keys_rest_while_the_list_has_not_the_keys() {
    let mut tab = tab();
    tab.press("tab");
    assert_eq!(tab.bar(), Some(Split::Sidebar));
    tab.press("tab");
    assert!(tab.rig.state.has_keys(Area::List), "no note is shown");

    tab.show("Car", "Car 4.md");
    for is_in_the_note in [false, true] {
        tab.press("tab");
        assert_eq!(tab.rig.state.has_keys(Area::Note), is_in_the_note);
        tab.press("f6 shift+f6 f8");
        assert!(tab.rig.state.dialog.is_none());

        tab.read_again();
        let saved = Message::Saved(tab.path("Car/Car 4.md"), 0, Ok(0));
        tab.rig.send(saved);
        assert_eq!(tab.rig.state.has_keys(Area::Note), is_in_the_note);
        assert!(!tab.rig.state.has_keys(Area::List));
    }
}

#[tokio::test]
async fn enter_in_the_note_edits_it_and_leaving_the_text_loses_nothing() {
    let mut tab = tab();
    let path = tab.show("Car", "Car 4.md");
    tab.press("tab tab enter");
    assert!(tab.rig.state.is_typing());
    tab.type_text("one ");
    tab.press("shift+tab");
    assert_eq!(tab.bar(), Some(Split::Sidebar));
    tab.press("tab");
    assert!(tab.rig.state.is_typing());
    tab.type_text("two ");
    tab.press("esc");
    assert!(!tab.rig.state.editing());
    assert_eq!(
        flush_now(&mut tab.rig.state, &tab.rig.ctx),
        Vec::<String>::new()
    );
    let kept = fs::read_to_string(path).unwrap();
    assert!(kept.contains("one two "), "{kept}");
    assert!(kept.contains("Number 4 about Car"), "{kept}");
}

/// A new note whose first line is not its title yet.
fn new_note_with_a_first_line(tab: &mut Tab) -> RowKey {
    tab.put_cursor(RowKey::Files);
    tab.rig.send(Message::NewNote);
    tab.type_text("Alpha");
    tab.note("Alpha.md")
}

#[tokio::test]
async fn a_question_on_a_hit_that_gets_another_title_stays_on_that_note() {
    let mut tab = tab();
    write(tab.root.path(), "Old.md", "How to start a new note\n");
    tab.read_again();
    let alpha = new_note_with_a_first_line(&mut tab);
    tab.press("cmd+f");
    tab.page(PageMessage::Typed("new note".to_owned()));
    tab.press("enter home");
    assert_eq!(tab.rig.state.stops().len(), 2);
    assert_eq!(tab.cursor(), Some(tab.note("New note.md")));
    tab.press("f8");
    assert_eq!(tab.rig.state.stops().len(), 1);
    let Some(Dialog::Delete(ask)) = &tab.rig.state.dialog else {
        panic!("no delete question is open");
    };
    assert_eq!(ask.target, alpha);
    tab.press("tab enter");
    assert!(!tab.path("Alpha.md").exists());
    assert!(tab.path("Old.md").exists());
}

#[tokio::test]
async fn the_menu_of_a_new_note_encrypts_it_under_its_new_title() {
    let mut tab = tab();
    tab.unlock(Instant::now());
    let alpha = new_note_with_a_first_line(&mut tab);
    let untitled = tab.cursor().unwrap();
    tab.page(PageMessage::MenuAt(untitled));
    assert_eq!(tab.cursor(), Some(alpha));
    tab.press("down down enter");
    assert_eq!(tab.cursor(), Some(tab.note("Alpha.md.enc")));
}

#[tokio::test]
async fn a_press_of_a_button_takes_the_keys_from_the_search_field() {
    for button in [Message::SetMode(Mode::View), Message::Close] {
        let mut tab = tab();
        tab.show("Car", "Car 4.md");
        tab.press("enter cmd+f");
        assert_eq!(tab.rig.state.key_mode(), KeyMode::Field);
        tab.rig.send(button);
        assert!(!tab.rig.state.editing());
        assert_eq!(tab.rig.state.key_mode(), KeyMode::List);
    }
}

#[test]
fn a_new_size_of_the_list_does_not_put_off_the_lock_and_the_lock_shuts_the_menu() {
    let mut tab = tab();
    let start = Instant::now();
    let minutes = |count: u64| start + Duration::from_secs(count * 60);
    tab.unlock(start);
    tab.put_cursor(folder("Car"));
    tab.press("menu");
    tab.rig.send(Message::Tick(minutes(1)));
    tab.page(PageMessage::Sized(Size::new(256.0, 700.0)));
    tab.rig.send(Message::Tick(minutes(17)));
    assert!(!tab.rig.state.vault.is_unlocked());
    assert!(tab.rig.state.nav.page.menu().is_none());
}

/// The presses a key cap of the status bar stands for.
fn presses(cap: &str) -> Vec<(Key, Modifiers)> {
    let none = Modifiers::empty();
    let text = |name| Language::English.text(name);
    let named = |key, held| (Key::Named(key), held);
    let caps = [
        ("\u{2191}\u{2193}", [Named::ArrowUp, Named::ArrowDown], none),
        (
            "\u{2190}\u{2192}",
            [Named::ArrowLeft, Named::ArrowRight],
            none,
        ),
        (
            "\u{21e7}\u{2190}\u{2192}",
            [Named::ArrowLeft, Named::ArrowRight],
            Modifiers::SHIFT,
        ),
        ("\u{21b5}", [Named::Enter; 2], none),
        (text(Msg::SpaceKeyNameEscape), [Named::Escape; 2], none),
        (text(Msg::SpaceKeyNameTab), [Named::Tab; 2], none),
        (text(Msg::PageKeyNameHome), [Named::Home; 2], none),
        (text(Msg::PageKeyNameEnd), [Named::End; 2], none),
        (menu_key_label(), [Named::ContextMenu; 2], none),
    ];
    if let Some((_, keys, held)) = caps.iter().find(|(known, ..)| *known == cap) {
        return keys.iter().map(|key| named(*key, *held)).collect();
    }
    let chords = [
        named(Named::Tab, Modifiers::SHIFT),
        named(Named::F6, Modifiers::SHIFT),
        named(Named::F6, none),
        named(Named::F7, none),
        named(Named::F8, none),
        (Key::Character("n".into()), Modifiers::COMMAND),
        (Key::Character("f".into()), Modifiers::COMMAND),
        (Key::Character("/".into()), none),
    ];
    let chord = chords
        .into_iter()
        .find(|(key, held)| chord_label(*held, key) == cap);
    vec![chord.unwrap_or_else(|| panic!("no key is called {cap}"))]
}

/// What the status bar names, each with a key that works.
#[track_caller]
fn named_keys(tab: &Tab) -> Vec<Msg> {
    let palette = ThemePreset::Cosmic.palette();
    let ctx = ViewCtx {
        disk_warning: None,
        space_key: "",
        lang: Language::English,
        palette: &palette,
        home: Path::new("/home/anna"),
        date_format: DateFormat::Iso,
        window: WINDOW,
        panes: SavedPanes::default(),
    };
    let hints = key_hints(&tab.rig.state, ctx);
    assert!(!hints.is_empty(), "the status bar names keys");
    for (cap, does) in &hints {
        for (key, held) in presses(cap) {
            assert!(
                (tab.rig.key)(&tab.rig.state, &tab.rig.ctx, &key, held).is_some(),
                "{cap} is named for {does:?} and does nothing"
            );
        }
    }
    hints.into_iter().map(|(_, does)| does).collect()
}

#[tokio::test]
async fn the_status_bar_names_only_keys_that_work() {
    let mut tab = tab();
    let on_a_row = [
        Msg::PageKeyRename,
        Msg::NotesKeyMove,
        Msg::SpaceKeyTrash,
        Msg::ReposKeyMenu,
    ];
    let row_keys = |shown: &Tab| {
        let named = named_keys(shown);
        on_a_row.map(|does| named.contains(&does))
    };
    tab.put_cursor(folder("Car"));
    assert_eq!(row_keys(&tab), [true; 4]);
    tab.put_cursor(RowKey::Files);
    assert_eq!(row_keys(&tab), [false; 4]);
    tab.put_cursor(tab.file_note());
    assert_eq!(row_keys(&tab), [false, false, true, true]);

    // Over the list: the menu, the three questions and the search field.
    tab.put_cursor(folder("Car"));
    for chord in ["menu", "f8", "f6", "shift+f6", "/"] {
        tab.press(chord);
        named_keys(&tab);
        tab.press("esc");
        assert_eq!(tab.rig.state.key_mode(), KeyMode::List, "after {chord}");
    }

    tab.search("about");
    tab.press("enter");
    let named = named_keys(&tab);
    assert!(named.contains(&Msg::SpaceKeyBack));
    assert!(!named.contains(&Msg::MonitorHintKeyFold));
    tab.press("esc");

    tab.show("Car", "Car 4.md");
    assert!(named_keys(&tab).contains(&Msg::PageKeyEdit));
    tab.press("tab");
    named_keys(&tab);
    tab.press("tab");
    assert!(named_keys(&tab).contains(&Msg::SpaceKeyScroll));
    tab.press("enter");
    assert!(tab.rig.state.is_typing());
    assert_eq!(
        named_keys(&tab),
        [
            Msg::SpaceKeyBack,
            Msg::SpaceKeyNextArea,
            Msg::SpaceKeySearch,
            Msg::NotesKeyNewNote,
            Msg::NotesKeyNewFolder,
        ]
    );
}

#[test]
fn an_empty_tab_names_no_key_of_a_row() {
    let mut tab = tab();
    let nowhere = tab.path("not there");
    tab.rig.send(Message::Loaded(Box::new(scan(&nowhere))));
    assert_eq!(tab.cursor(), None);
    let named = named_keys(&tab);
    assert!(named.contains(&Msg::NotesKeyNewNote));
    assert!(!named.contains(&Msg::SpaceKeyChoose));
}

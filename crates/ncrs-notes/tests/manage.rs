//! Renaming, moving and deleting notes and folders, through `update`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use ncrs_fs::{RestoreError, Trash, TrashReach, TrashedItem};
use ncrs_i18n::Language;
use ncrs_notes::manage::Dialog;
use ncrs_notes::store::scan;
use ncrs_notes::tree::RowKey;
use ncrs_notes::{notes_key, update, Action, Ctx, KeyMode, Message, State, TrashSlot};

const CTX: Ctx = Ctx {
    lang: Language::English,
    window_width: 1200.0,
    panes: ncrs_notes::SavedPanes {
        sidebar: None,
        preview: None,
    },
};

/// A trash that is a folder of the test.
struct FolderTrash {
    folder: PathBuf,
}

impl Trash for FolderTrash {
    fn trash(&self, path: &Path) -> Result<(), String> {
        let name = path.file_name().ok_or("no file name")?;
        fs::rename(path, self.folder.join(name)).map_err(|err| err.to_string())
    }

    fn reach(&self) -> TrashReach {
        TrashReach::Everything
    }

    fn list(&self) -> Result<Vec<TrashedItem>, String> {
        Ok(Vec::new())
    }

    fn restore(&self, _item: &TrashedItem) -> Result<(), RestoreError> {
        Err(RestoreError::Failed("not needed".to_owned()))
    }
}

struct Setup {
    root: tempfile::TempDir,
    bin: tempfile::TempDir,
    state: State,
}

fn write(root: &Path, relative: &str, text: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn setup() -> Setup {
    let root = tempfile::tempdir().unwrap();
    let bin = tempfile::tempdir().unwrap();
    write(root.path(), "House/Heating.md", "Service in October\n");
    write(root.path(), "House/Groceries.md", "Bread\n");
    write(root.path(), "Travel.md", "Italy\n");
    write(root.path(), "Ideas.md", "Something small\n");
    write(root.path(), "Groceries.md", "Top level list\n");
    fs::create_dir_all(root.path().join("Trips")).unwrap();
    let mut state = State::new(root.path().to_owned());
    state.trash = TrashSlot::new(Arc::new(FolderTrash {
        folder: bin.path().to_owned(),
    }));
    send(&mut state, Message::Loaded(Box::new(scan(root.path()))));
    Setup { root, bin, state }
}

fn send(state: &mut State, message: Message) -> Option<Action> {
    update(state, message, &CTX).1
}

fn on_note(setup: &mut Setup, relative: &str) {
    setup.state.cursor = Some(RowKey::Note(setup.root.path().join(relative)));
}

fn on_folder(setup: &mut Setup, relative: &str) {
    setup.state.cursor = Some(RowKey::Folder(PathBuf::from(relative)));
}

fn rename_to(setup: &mut Setup, name: &str) -> Option<Action> {
    send(&mut setup.state, Message::Rename);
    send(&mut setup.state, Message::RenameInput(name.to_owned()));
    send(&mut setup.state, Message::RenameSubmit)
}

fn exists(setup: &Setup, relative: &str) -> bool {
    setup.root.path().join(relative).exists()
}

fn choose_folder(setup: &mut Setup, relative: &str) {
    let Some(Dialog::Move(ask)) = &setup.state.dialog else {
        panic!("no move question is open");
    };
    let index = ask
        .folders
        .iter()
        .position(|folder| folder == Path::new(relative))
        .unwrap_or_else(|| panic!("{relative} is not offered: {:?}", ask.folders));
    send(&mut setup.state, Message::MoveChoose(index));
}

#[test]
fn a_note_is_renamed_on_disk_and_the_cursor_follows() {
    let mut setup = setup();
    on_note(&mut setup, "Travel.md");
    let said = rename_to(&mut setup, "Journey");
    assert_eq!(said, None);
    assert!(setup.state.dialog.is_none());
    assert!(exists(&setup, "Journey.md"));
    assert!(!exists(&setup, "Travel.md"));
    let renamed = setup.root.path().join("Journey.md");
    assert_eq!(setup.state.cursor, Some(RowKey::Note(renamed.clone())));
    assert_eq!(setup.state.note(&renamed).unwrap().title, "Journey");
    assert_eq!(fs::read_to_string(renamed).unwrap(), "Italy\n");
}

#[test]
fn a_name_that_is_taken_gets_a_number_and_is_said() {
    let mut setup = setup();
    on_note(&mut setup, "Ideas.md");
    let said = rename_to(&mut setup, "Travel");
    assert!(matches!(said, Some(Action::Notice(text)) if text.contains("Travel 2")));
    assert!(exists(&setup, "Travel 2.md"));
    assert_eq!(
        fs::read_to_string(setup.root.path().join("Travel.md")).unwrap(),
        "Italy\n"
    );
    assert!(!exists(&setup, "Ideas.md"));
}

#[test]
fn an_empty_name_is_refused_and_the_question_stays() {
    let mut setup = setup();
    on_note(&mut setup, "Travel.md");
    let said = rename_to(&mut setup, "  ");
    assert_eq!(said, None);
    let Some(Dialog::Rename(ask)) = &setup.state.dialog else {
        panic!("the question closed");
    };
    assert!(ask.error.is_some());
    assert!(exists(&setup, "Travel.md"));
}

#[test]
fn an_encrypted_note_keeps_its_bytes_and_its_ending_when_renamed() {
    let mut setup = setup();
    let sealed = setup.root.path().join("Secret.md.enc");
    fs::write(&sealed, b"not readable without the key").unwrap();
    send(
        &mut setup.state,
        Message::Loaded(Box::new(scan(setup.root.path()))),
    );
    on_note(&mut setup, "Secret.md.enc");
    rename_to(&mut setup, "Hidden");
    assert!(!sealed.exists());
    assert_eq!(
        fs::read(setup.root.path().join("Hidden.md.enc")).unwrap(),
        b"not readable without the key"
    );
}

#[test]
fn a_folder_is_renamed_with_everything_in_it() {
    let mut setup = setup();
    on_folder(&mut setup, "House");
    setup.state.expanded.insert(PathBuf::from("House"));
    rename_to(&mut setup, "Home");
    assert!(exists(&setup, "Home/Heating.md"));
    assert!(!exists(&setup, "House"));
    assert_eq!(setup.state.cursor, Some(RowKey::Folder("Home".into())));
    assert!(setup.state.folders.contains(&PathBuf::from("Home")));
    assert!(setup.state.expanded.contains(&PathBuf::from("Home")));
    let heating = setup.root.path().join("Home/Heating.md");
    assert_eq!(
        setup.state.note(&heating).unwrap().folder,
        Path::new("Home")
    );
}

#[test]
fn a_note_goes_to_the_trash_after_the_question_and_the_cursor_lands_beside_it() {
    let mut setup = setup();
    on_note(&mut setup, "Ideas.md");
    send(&mut setup.state, Message::Delete);
    assert!(matches!(setup.state.dialog, Some(Dialog::Delete(_))));
    assert!(exists(&setup, "Ideas.md"));
    send(&mut setup.state, Message::DeleteConfirm);
    assert!(!exists(&setup, "Ideas.md"));
    assert!(setup.bin.path().join("Ideas.md").exists());
    assert!(setup.state.dialog.is_none());
    assert_eq!(
        setup.state.cursor,
        Some(RowKey::Note(setup.root.path().join("Travel.md")))
    );
}

#[test]
fn enter_on_the_default_button_of_the_delete_question_keeps_the_note() {
    let mut setup = setup();
    on_note(&mut setup, "Ideas.md");
    send(&mut setup.state, Message::Delete);
    send(&mut setup.state, Message::Enter);
    assert!(setup.state.dialog.is_none());
    assert!(exists(&setup, "Ideas.md"));

    send(&mut setup.state, Message::Delete);
    send(&mut setup.state, Message::DialogToggleFocus);
    send(&mut setup.state, Message::Enter);
    assert!(!exists(&setup, "Ideas.md"));
}

#[test]
fn escape_closes_the_question_and_deletes_nothing() {
    let mut setup = setup();
    on_note(&mut setup, "Ideas.md");
    send(&mut setup.state, Message::Delete);
    send(&mut setup.state, Message::Escape);
    assert!(setup.state.dialog.is_none());
    assert!(exists(&setup, "Ideas.md"));
}

#[test]
fn a_folder_goes_to_the_trash_with_its_notes_and_the_shown_note_is_cleared() {
    let mut setup = setup();
    setup.state.expanded.insert(PathBuf::from("House"));
    let heating = setup.root.path().join("House/Heating.md");
    send(&mut setup.state, Message::Pressed(RowKey::Note(heating)));
    on_folder(&mut setup, "House");
    send(&mut setup.state, Message::Delete);
    send(&mut setup.state, Message::DeleteConfirm);
    assert!(!exists(&setup, "House"));
    assert!(setup.bin.path().join("House/Heating.md").exists());
    assert!(!setup.state.folders.contains(&PathBuf::from("House")));
    let house = setup.root.path().join("House");
    assert!(setup
        .state
        .notes
        .iter()
        .all(|note| !note.path.starts_with(&house)));
    assert_eq!(setup.state.current, None);
}

#[test]
fn a_failing_trash_says_why_and_loses_nothing() {
    let mut setup = setup();
    setup.state.trash = TrashSlot::default();
    on_note(&mut setup, "Ideas.md");
    send(&mut setup.state, Message::Delete);
    let said = send(&mut setup.state, Message::DeleteConfirm);
    assert!(matches!(said, Some(Action::Error(_))));
    assert!(exists(&setup, "Ideas.md"));
    let kept = setup.root.path().join("Ideas.md");
    assert!(setup.state.note(&kept).is_some());
}

#[test]
fn a_note_is_moved_into_a_folder_and_to_the_top_level() {
    let mut setup = setup();
    on_note(&mut setup, "Travel.md");
    send(&mut setup.state, Message::MoveTo);
    choose_folder(&mut setup, "Trips");
    send(&mut setup.state, Message::Enter);
    assert!(exists(&setup, "Trips/Travel.md"));
    assert!(!exists(&setup, "Travel.md"));
    assert!(setup.state.expanded.contains(&PathBuf::from("Trips")));

    let moved = setup.root.path().join("Trips/Travel.md");
    setup.state.cursor = Some(RowKey::Note(moved));
    send(&mut setup.state, Message::MoveTo);
    choose_folder(&mut setup, "");
    send(&mut setup.state, Message::Enter);
    assert!(exists(&setup, "Travel.md"));
    assert!(!exists(&setup, "Trips/Travel.md"));
}

#[test]
fn the_folder_the_note_is_in_is_not_offered() {
    let mut setup = setup();
    on_note(&mut setup, "House/Heating.md");
    send(&mut setup.state, Message::MoveTo);
    let Some(Dialog::Move(ask)) = &setup.state.dialog else {
        panic!("no move question is open");
    };
    assert!(!ask.folders.contains(&PathBuf::from("House")));
    assert!(ask.folders.contains(&PathBuf::new()));
    assert!(ask.folders.contains(&PathBuf::from("Trips")));
}

#[test]
fn a_moved_note_with_a_taken_name_gets_a_number() {
    let mut setup = setup();
    on_note(&mut setup, "House/Groceries.md");
    send(&mut setup.state, Message::MoveTo);
    choose_folder(&mut setup, "");
    let said = send(&mut setup.state, Message::Enter);
    assert!(matches!(said, Some(Action::Notice(text)) if text.contains("Groceries 2")));
    assert_eq!(
        fs::read_to_string(setup.root.path().join("Groceries.md")).unwrap(),
        "Top level list\n"
    );
    assert_eq!(
        fs::read_to_string(setup.root.path().join("Groceries 2.md")).unwrap(),
        "Bread\n"
    );
}

#[test]
fn a_folder_moves_into_another_but_never_into_itself() {
    let mut setup = setup();
    on_folder(&mut setup, "House");
    send(&mut setup.state, Message::MoveTo);
    let Some(Dialog::Move(ask)) = &setup.state.dialog else {
        panic!("no move question is open");
    };
    assert!(!ask.folders.iter().any(|folder| folder.starts_with("House")));
    choose_folder(&mut setup, "Trips");
    send(&mut setup.state, Message::Enter);
    assert!(exists(&setup, "Trips/House/Heating.md"));
    assert!(!exists(&setup, "House"));
    let heating = setup.root.path().join("Trips/House/Heating.md");
    assert_eq!(
        setup.state.note(&heating).unwrap().folder,
        Path::new("Trips/House")
    );
}

#[test]
fn a_note_on_a_file_is_not_renamed_or_moved() {
    let mut setup = setup();
    write(
        setup.root.path(),
        ".files/Offer-1a2b3c4d.md",
        "---\nfile: /home/anna/Offer.pdf\n---\nValid until December.\n",
    );
    send(
        &mut setup.state,
        Message::Loaded(Box::new(scan(setup.root.path()))),
    );
    let file_note = setup.root.path().join(".files/Offer-1a2b3c4d.md");
    setup.state.cursor = Some(RowKey::Note(file_note));
    assert!(matches!(
        send(&mut setup.state, Message::Rename),
        Some(Action::Notice(_))
    ));
    assert!(setup.state.dialog.is_none());
    assert!(matches!(
        send(&mut setup.state, Message::MoveTo),
        Some(Action::Notice(_))
    ));
    assert!(setup.state.dialog.is_none());
}

#[test]
fn a_new_note_can_take_the_name_of_a_deleted_one() {
    let mut setup = setup();
    on_note(&mut setup, "Ideas.md");
    send(&mut setup.state, Message::Delete);
    send(&mut setup.state, Message::DeleteConfirm);
    on_note(&mut setup, "Travel.md");
    rename_to(&mut setup, "Ideas");
    assert!(exists(&setup, "Ideas.md"));
    assert_eq!(
        fs::read_to_string(setup.root.path().join("Ideas.md")).unwrap(),
        "Italy\n"
    );
}

#[test]
fn the_keys_ask_and_the_question_takes_the_keys() {
    let key = |named| Key::Named(named);
    assert_eq!(
        notes_key(&key(Named::F6), Modifiers::SHIFT, KeyMode::Tree),
        Some(Message::Rename)
    );
    assert_eq!(
        notes_key(&key(Named::F6), Modifiers::empty(), KeyMode::Tree),
        Some(Message::MoveTo)
    );
    assert_eq!(
        notes_key(&key(Named::F8), Modifiers::empty(), KeyMode::Tree),
        Some(Message::Delete)
    );
    assert_eq!(
        notes_key(&key(Named::Delete), Modifiers::empty(), KeyMode::Tree),
        Some(Message::Delete)
    );
    assert_eq!(
        notes_key(&key(Named::Delete), Modifiers::empty(), KeyMode::Editing),
        None
    );
    assert_eq!(
        notes_key(&key(Named::F7), Modifiers::empty(), KeyMode::Typing),
        None
    );
    assert_eq!(
        notes_key(&key(Named::Tab), Modifiers::empty(), KeyMode::Question),
        Some(Message::DialogToggleFocus)
    );
    assert_eq!(
        notes_key(&key(Named::F8), Modifiers::empty(), KeyMode::Question),
        None
    );
}

#[test]
fn the_menu_key_opens_the_menu_and_enter_picks_an_entry() {
    let mut setup = setup();
    on_note(&mut setup, "Travel.md");
    send(&mut setup.state, Message::OpenMenuKey);
    assert_eq!(setup.state.key_mode(), KeyMode::Menu);
    // Rename is the first entry of a note's menu.
    send(&mut setup.state, Message::Enter);
    assert!(matches!(setup.state.dialog, Some(Dialog::Rename(_))));
    assert_eq!(setup.state.key_mode(), KeyMode::Typing);
}

#[test]
fn a_right_press_moves_the_cursor_to_the_row() {
    let mut setup = setup();
    on_note(&mut setup, "Travel.md");
    let other = RowKey::Note(setup.root.path().join("Ideas.md"));
    send(&mut setup.state, Message::OpenMenu(other.clone()));
    assert_eq!(setup.state.cursor, Some(other));
    send(&mut setup.state, Message::Rename);
    assert!(matches!(
        &setup.state.dialog,
        Some(Dialog::Rename(ask)) if ask.draft == "Ideas"
    ));
    assert_eq!(setup.state.menu, None);
}

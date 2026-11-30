//! 1.6.0 acceptance, the notes (#296: sync, encryption, lock, recovery key). The
//! notes never touch the system keychain: their key lives in a store of the test.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ncrs_notes::tree::RowKey;
use ncrs_notes::vault::{MemoryKeyStore, Vault};
use ncrs_notes::Seal;
use ncrs_settings::message::{NotesEdit, SettingsMessage};
use ncrs_ui_kit::theme::size;
use ncrs_user_verify::{Check, Denied, Scripted};

use super::acceptance_v160::{shoot, Live, World};
use super::Session;

use crate::messages::{Message, SettingsFeature};

const SECRET_TEXT: &str = "Krause Haustechnik, Telefon 089 1234567";

fn write_notes(root: &Path) {
    let note = |path: &str, text: &str| super::write(&root.join(path), text);
    note(
        "Haus/Heizung Wartung.md",
        &format!(
            "# Heizung Wartung\n\nWartung jeden Oktober, {SECRET_TEXT}.\n\n## Offen\n\n- Termin 2026 buchen\n- Rechnung 2025 abgelegt\n"
        ),
    );
    for (folder, count) in [
        ("Haus", 8),
        ("Steuern", 9),
        ("Reisen", 9),
        ("Arbeit", 9),
        ("Garten", 9),
    ] {
        for n in 1..=count {
            note(
                &format!("{folder}/{folder} Notiz {n:02}.md"),
                &format!("# {folder} Notiz {n:02}\n\nGedanken zu {folder}, Punkt {n}.\n"),
            );
        }
    }
    for name in ["Ideen", "Reisen", "Telefonnummern", "Todo", "Wochenplan"] {
        note(
            &format!("{name}.md"),
            &format!("# {name}\n\nKurz notiert.\n"),
        );
    }
}

fn open_notes_page<P: Live>(session: &mut Session<P>) {
    session.send(Message::Settings(SettingsMessage::Toggle));
    session.send(Message::Settings(SettingsMessage::Select(
        SettingsFeature::Notes,
    )));
}

fn files_below(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir(folder) else {
        return found;
    };
    for entry in entries.map(|entry| entry.unwrap().path()) {
        if entry.is_dir() {
            found.extend(files_below(&entry));
        } else {
            found.push(entry);
        }
    }
    found.sort();
    found
}

fn press_note<P: Live>(session: &mut Session<P>, key: RowKey) {
    session.send(Message::Notes(ncrs_notes::Message::Pressed(key)));
}

#[test]
fn notes_sync_encryption_lock_and_recovery_key() {
    let world = World::new("notes160", "");
    write_notes(&world.notes);
    let sync = world.root.join("Sync-Ordner");
    let mut session = world.boot();
    let store = Arc::new(MemoryKeyStore::default());
    let mut vault = Vault::with_store(Arc::clone(&store) as Arc<dyn ncrs_notes::vault::KeyStore>)
        .with_verifier(Arc::new(Scripted::new(Check::TouchId)));
    vault.set_timeout_minutes(15);
    session.app.use_notes_vault_for_test(vault);

    // Settings > Notizen, a sync folder, one way, and "Jetzt synchronisieren".
    open_notes_page(&mut session);
    shoot(&session.app, "27-einstellungen-notizen");
    session.send(Message::Settings(SettingsMessage::Notes(
        NotesEdit::SyncFolderText(sync.to_string_lossy().into_owned()),
    )));
    session.send(Message::Settings(SettingsMessage::Notes(
        NotesEdit::SyncFolderSubmit,
    )));
    let config = std::fs::read_to_string(world.data.path().join("config.toml")).unwrap();
    assert!(config.contains("sync_folder"), "{config}");
    assert!(config.contains(sync.to_string_lossy().as_ref()), "{config}");
    let options = session.app.notes_for_test().options.clone();
    assert_eq!(options.sync_folder.as_deref(), Some(sync.as_path()));
    assert_eq!(
        options.direction,
        ncrs_core::notes_sync::NotesSyncDirection::OneWay
    );

    session.send(Message::Settings(SettingsMessage::Notes(
        NotesEdit::SyncNow,
    )));
    session.settle();
    let notes_on_disk: Vec<PathBuf> = files_below(&world.notes)
        .into_iter()
        .filter(|path| path.extension().is_some_and(|ext| ext == "md"))
        .collect();
    assert!(notes_on_disk.len() >= 50, "{} notes", notes_on_disk.len());
    for note in &notes_on_disk {
        let copy = sync.join(note.strip_prefix(&world.notes).unwrap());
        assert_eq!(
            std::fs::read(&copy).unwrap_or_default(),
            std::fs::read(note).unwrap(),
            "{} was copied",
            copy.display()
        );
    }
    assert!(session.app.notes_for_test().sync.last.is_some());
    shoot(&session.app, "28-notizen-sync-fertig");
    session.send(Message::Settings(SettingsMessage::Close));

    // Encrypt a note through its context menu.
    let plain = world.notes.join("Haus/Heizung Wartung.md");
    let sealed = world.notes.join("Haus/Heizung Wartung.md.enc");
    session.send(Message::OpenNotes);
    assert!(session.app.notes_are_shown_for_test());
    press_note(&mut session, RowKey::Folder(PathBuf::from("Haus")));
    press_note(&mut session, RowKey::Note(plain.clone()));
    let row = session
        .app
        .notes_for_test()
        .rows()
        .iter()
        .position(|row| row.key == RowKey::Note(plain.clone()))
        .expect("the note is a visible row");
    // The first row of the sidebar starts below the title bar, the search field and the buttons.
    session.app.set_pointer_for_test(iced::Point::new(
        120.0,
        size::TITLE_BAR + ncrs_notes::view::SIDEBAR_ROWS_TOP + (row as f32 + 0.5) * size::ROW,
    ));
    session.send(Message::Notes(ncrs_notes::Message::OpenMenu(RowKey::Note(
        plain.clone(),
    ))));
    assert!(
        session.app.notes_for_test().menu.is_some(),
        "the menu opens for a note that is in the expanded tree"
    );
    shoot(&session.app, "29-notizen-kontextmenue");
    session.send(Message::Notes(ncrs_notes::Message::Seal(
        Seal::Row(RowKey::Note(plain.clone())),
        true,
    )));
    session.settle();
    assert!(sealed.is_file(), "the .md.enc file exists");
    assert!(!plain.exists(), "the plain file is gone");
    let bytes = std::fs::read(&sealed).unwrap();
    assert!(
        !String::from_utf8_lossy(&bytes).contains("Krause")
            && !String::from_utf8_lossy(&bytes).contains("Heizung"),
        "no plain text in the encrypted file"
    );
    assert!(session.app.notes_for_test().vault.is_unlocked());
    press_note(&mut session, RowKey::Note(sealed.clone()));
    shoot(&session.app, "30-notizen-verschluesselt-schloss");

    // Lock: the note is a lock row, the page asks for the key.
    session.send(Message::Notes(ncrs_notes::Message::Lock));
    session.settle();
    assert!(!session.app.notes_for_test().vault.is_unlocked());
    press_note(&mut session, RowKey::Note(sealed.clone()));
    assert!(session.app.notes_for_test().shown_is_locked());
    shoot(&session.app, "31-notizen-entsperren-seite");
    session.send(Message::Notes(ncrs_notes::Message::UnlockDenied(
        Denied::Cancelled,
    )));
    shoot(&session.app, "31b-notizen-entsperren-abgebrochen");

    // Unlock through the injected store.
    session.send(Message::Notes(ncrs_notes::Message::Unlock));
    session.settle();
    assert!(session.app.notes_for_test().vault.is_unlocked());
    press_note(&mut session, RowKey::Note(sealed.clone()));
    assert!(
        session
            .app
            .notes_for_test()
            .shown()
            .is_some_and(|note| note.text.contains("Krause")),
        "the note reads again with the key"
    );

    // Auto-lock after the timeout, by the clock of the test.
    let now = Instant::now();
    session.send(Message::Notes(ncrs_notes::Message::Tick(
        now + Duration::from_secs(60),
    )));
    assert!(
        session.app.notes_for_test().vault.is_unlocked(),
        "one minute is inside the 15"
    );
    session.send(Message::Notes(ncrs_notes::Message::Tick(
        now + Duration::from_secs(60 * 17),
    )));
    session.settle();
    assert!(
        !session.app.notes_for_test().vault.is_unlocked(),
        "locked after the timeout"
    );
    assert!(!session
        .app
        .notes_for_test()
        .shown()
        .is_some_and(|note| note.text.contains("Krause")));

    // The recovery key from the settings.
    open_notes_page(&mut session);
    session.send(Message::Settings(SettingsMessage::Notes(
        NotesEdit::ShowRecovery,
    )));
    session.settle();
    let recovery = session
        .app
        .settings_for_test()
        .and_then(|page| page.notes.recovery.clone())
        .expect("the recovery key is shown");
    ncrs_notes::crypt::NoteKey::from_recovery_text(&recovery).unwrap();
    shoot(&session.app, "32-notizen-wiederherstellungsschluessel");
}

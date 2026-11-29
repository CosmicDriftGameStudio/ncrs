use super::*;
use std::path::Path;

#[test]
fn the_version_tooltip_names_a_newer_release_else_the_about_card() {
    assert_eq!(
        version_tooltip(Some("1.3.0"), Language::English),
        "Version 1.3.0 is available"
    );
    assert_eq!(
        version_tooltip(None, Language::English),
        Language::English.text(Msg::StatusVersionTooltip)
    );
}

fn cannot_read() -> ReadError {
    ReadError::CannotRead {
        kind: std::io::ErrorKind::Other,
        reason: "Permission denied".to_string(),
    }
}

/// German puts the path first, English leads with the verb. Both must keep
/// the path and the OS reason intact.
#[test]
fn error_is_rendered_per_language() {
    let path = Path::new("/etc/shadow");

    assert_eq!(
        format_error(&cannot_read(), path, Language::English, false),
        "Cannot read /etc/shadow: Permission denied"
    );
    assert_eq!(
        format_error(&cannot_read(), path, Language::German, false),
        "/etc/shadow nicht lesbar: Permission denied"
    );
}

#[test]
fn a_known_error_kind_is_told_in_the_language_not_in_the_system_text() {
    let err = ReadError::CannotRead {
        kind: std::io::ErrorKind::PermissionDenied,
        reason: "Permission denied (os error 13)".to_string(),
    };
    let shown = format_error(&err, Path::new("/x"), Language::German, false);

    assert!(shown.contains(Language::German.text(Msg::IoReasonPermissionDenied)));
    assert!(!shown.contains("os error"));
}

#[test]
fn blocked_access_names_the_settings_without_a_path() {
    let err = ReadError::AccessBlocked {
        reason: "Operation not permitted".to_string(),
    };
    let path = Path::new("/Volumes/Vault");
    assert_eq!(
        format_error(&err, path, Language::English, false),
        "macOS blocks access. Give ncrs, or the terminal that started it, Full Disk Access (click to open)"
    );
    assert_eq!(
        format_error(&err, path, Language::German, false),
        "macOS sperrt den Zugriff. ncrs oder dem Terminal, aus dem es gestartet wurde, Festplattenvollzugriff geben (Klick öffnet)"
    );
}

#[test]
fn blocked_access_in_the_sandbox_offers_to_allow_the_folder() {
    let err = ReadError::AccessBlocked {
        reason: "Operation not permitted".to_string(),
    };
    let path = Path::new("/Users");
    assert_eq!(
        format_error(&err, path, Language::English, true),
        "macOS blocks access to this folder. Click to allow ncrs to open it"
    );
    assert_eq!(
        format_error(&err, path, Language::German, true),
        "macOS sperrt den Zugriff auf diesen Ordner. Klick erlaubt ncrs, ihn zu öffnen"
    );
}

#[test]
fn task_failure_keeps_the_internal_reason() {
    let err = ReadError::TaskFailed {
        reason: "cancelled".to_string(),
    };
    assert_eq!(
        format_error(&err, Path::new("/tmp"), Language::English, false),
        "Directory read task failed: cancelled"
    );
}

#[test]
fn an_encrypted_archive_says_so_in_both_languages() {
    let err = ReadError::ArchiveEncrypted;
    assert_eq!(
        format_error(&err, Path::new("/tmp/a.7z"), Language::English, false),
        "This archive is encrypted; ncrs cannot open it yet"
    );
    assert_eq!(
        format_error(&err, Path::new("/tmp/a.7z"), Language::German, false),
        "Dieses Archiv ist verschlüsselt; ncrs kann es noch nicht öffnen"
    );
}

#[test]
fn an_archive_with_a_huge_dictionary_says_so_in_both_languages() {
    let err = ReadError::ArchiveDictionaryTooLarge;
    assert_eq!(
        format_error(&err, Path::new("/tmp/a.7z"), Language::English, false),
        "This 7z archive needs more than 256 MB of memory to unpack; ncrs does not open it"
    );
    assert_eq!(
        format_error(&err, Path::new("/tmp/a.7z"), Language::German, false),
        "Dieses 7z-Archiv braucht zum Entpacken mehr als 256 MB Speicher; ncrs öffnet es nicht"
    );
}

#[test]
fn left_out_archive_entries_are_counted_in_the_message() {
    let err = ReadError::EntriesLeftOut { count: 3 };
    assert_eq!(
        format_error(&err, Path::new("/tmp/a.zip"), Language::English, false),
        "3 entries left out: unsafe paths, links or special files"
    );
    assert_eq!(
        format_error(&err, Path::new("/tmp/a.zip"), Language::German, false),
        "3 Einträge ausgelassen: unsichere Pfade, Links oder Sonderdateien"
    );
}

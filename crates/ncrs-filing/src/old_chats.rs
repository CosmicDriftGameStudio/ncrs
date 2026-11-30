//! The Hermes chat is gone; what it kept on disk is removed once, at start.

use std::path::Path;

/// Deletes `<data dir>/hermes/chats/*.json` and `*.json.tmp` (the old store
/// wrote `<id>.json.tmp` and renamed it), then the folder `chats` when it
/// is empty. Safe to run on every start: nothing there is a no-op. A failure
/// is only reported, it never stops the start.
pub fn remove_old_chats(data_dir: &Path) {
    let hermes = data_dir.join("hermes");
    let chats = hermes.join("chats");
    // A link could lead anywhere: only real folders are cleaned.
    let is_real_folder = |path: &Path| {
        std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_dir())
    };
    if !is_real_folder(&hermes) || !is_real_folder(&chats) {
        return;
    }
    let entries = match std::fs::read_dir(&chats) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
        Err(error) => {
            eprintln!("ncrs: {}: {error}; old chats stay", chats.display());
            return;
        }
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        let file_name = entry.file_name();
        let name = file_name.to_string_lossy();
        let is_chat = (name.ends_with(".json") || name.ends_with(".json.tmp"))
            && entry.file_type().is_ok_and(|kind| !kind.is_dir());
        if is_chat {
            if let Err(error) = std::fs::remove_file(&path) {
                eprintln!("ncrs: {}: {error}; this old chat stays", path.display());
            }
        }
    }
    // Fails while other files are left in it, which is the wanted answer.
    drop(std::fs::remove_dir(&chats));
}

#[cfg(test)]
mod tests {
    use super::remove_old_chats;

    #[test]
    fn only_the_chat_files_go_and_everything_else_under_hermes_stays() {
        let data = tempfile::tempdir().unwrap();
        let hermes = data.path().join("hermes");
        let chats = hermes.join("chats");
        std::fs::create_dir_all(&chats).unwrap();
        std::fs::write(chats.join("one.json"), "{}").unwrap();
        std::fs::write(chats.join("two.json"), "{}").unwrap();
        std::fs::write(hermes.join("notes.txt"), "keep").unwrap();
        std::fs::write(hermes.join("other.json"), "{}").unwrap();

        remove_old_chats(data.path());
        remove_old_chats(data.path());

        assert!(!chats.exists());
        assert!(hermes.join("notes.txt").exists());
        assert!(hermes.join("other.json").exists());
    }

    #[test]
    fn a_folder_with_a_foreign_file_stays_with_that_file() {
        let data = tempfile::tempdir().unwrap();
        let chats = data.path().join("hermes").join("chats");
        std::fs::create_dir_all(&chats).unwrap();
        std::fs::write(chats.join("one.json"), "{}").unwrap();
        std::fs::write(chats.join("mine.txt"), "keep").unwrap();

        remove_old_chats(data.path());

        assert!(!chats.join("one.json").exists());
        assert!(chats.join("mine.txt").exists());
    }

    #[test]
    fn the_half_written_tmp_files_of_the_old_store_go_too() {
        let data = tempfile::tempdir().unwrap();
        let chats = data.path().join("hermes").join("chats");
        std::fs::create_dir_all(&chats).unwrap();
        std::fs::write(chats.join("one.json.tmp"), "{").unwrap();

        remove_old_chats(data.path());

        assert!(!chats.exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_in_place_of_hermes_or_chats_is_not_followed() {
        let foreign = tempfile::tempdir().unwrap();
        std::fs::write(foreign.path().join("mine.json"), "{}").unwrap();

        let linked_chats = tempfile::tempdir().unwrap();
        let hermes = linked_chats.path().join("hermes");
        std::fs::create_dir_all(&hermes).unwrap();
        std::os::unix::fs::symlink(foreign.path(), hermes.join("chats")).unwrap();
        remove_old_chats(linked_chats.path());

        let linked_hermes = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(foreign.path().join("chats")).unwrap();
        std::fs::write(foreign.path().join("chats").join("mine.json"), "{}").unwrap();
        std::os::unix::fs::symlink(foreign.path(), linked_hermes.path().join("hermes")).unwrap();
        remove_old_chats(linked_hermes.path());

        assert!(foreign.path().join("mine.json").exists());
        assert!(foreign.path().join("chats").join("mine.json").exists());
    }

    #[test]
    fn a_data_dir_without_hermes_is_left_alone() {
        let data = tempfile::tempdir().unwrap();
        remove_old_chats(data.path());
        assert_eq!(std::fs::read_dir(data.path()).unwrap().count(), 0);
    }
}

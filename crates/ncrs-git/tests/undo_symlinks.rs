//! A discarded symlink is kept as a link, never as a copy of what it points at.
#![cfg(unix)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod git_cli;

use git_cli::{repo, write};

fn files_under(folder: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap().flatten() {
        let path = entry.path();
        if entry.file_type().unwrap().is_dir() {
            found.extend(files_under(&path));
        } else {
            found.push(path);
        }
    }
    found
}

#[test]
fn discarding_an_untracked_symlink_neither_copies_its_target_nor_turns_it_into_a_file() {
    let outside = tempfile::tempdir().unwrap();
    let secret = outside.path().join("secret.txt");
    std::fs::write(&secret, "outside secret\n").unwrap();
    let repo = repo();
    write(repo.path(), "keep.txt", "x\n");
    std::os::unix::fs::symlink(&secret, repo.path().join("link")).unwrap();

    let record = repo.git.discard_all().unwrap();
    assert!(std::fs::symlink_metadata(repo.path().join("link")).is_err());
    for backup in files_under(&repo.path().join(".git/ncrs-undo")) {
        assert_ne!(
            std::fs::read_to_string(&backup).unwrap(),
            "outside secret\n",
            "the target of a link was copied into {}",
            backup.display()
        );
    }

    repo.git.undo(&record).unwrap();
    let restored = std::fs::symlink_metadata(repo.path().join("link")).unwrap();
    assert!(restored.file_type().is_symlink());
    assert_eq!(
        std::fs::read_link(repo.path().join("link")).unwrap(),
        secret
    );
}

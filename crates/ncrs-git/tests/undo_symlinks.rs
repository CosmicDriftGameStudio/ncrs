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

use git_cli::{read, repo, write};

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
    std::fs::symlink_metadata(repo.path().join("link")).unwrap_err();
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

#[test]
fn undoing_the_discard_of_a_tracked_file_replaced_by_a_link_puts_the_link_back() {
    let repo = repo();
    repo.commit_file("tracked.txt", "content\n", "add");
    std::fs::remove_file(repo.path().join("tracked.txt")).unwrap();
    std::os::unix::fs::symlink("elsewhere", repo.path().join("tracked.txt")).unwrap();

    let record = repo.git.discard_all().unwrap();
    assert_eq!(read(repo.path(), "tracked.txt"), "content\n");

    repo.git.undo(&record).unwrap();
    let restored = std::fs::symlink_metadata(repo.path().join("tracked.txt")).unwrap();
    assert!(restored.file_type().is_symlink());
    assert_eq!(
        std::fs::read_link(repo.path().join("tracked.txt")).unwrap(),
        std::path::Path::new("elsewhere")
    );
}

#[test]
fn undoing_the_discard_of_a_retargeted_tracked_link_restores_the_new_target() {
    let repo = repo();
    std::os::unix::fs::symlink("first", repo.path().join("link")).unwrap();
    repo.sh(&["add", "link"]);
    repo.sh(&["commit", "-m", "link"]);
    std::fs::remove_file(repo.path().join("link")).unwrap();
    std::os::unix::fs::symlink("second", repo.path().join("link")).unwrap();

    let record = repo.git.discard_all().unwrap();
    assert_eq!(
        std::fs::read_link(repo.path().join("link")).unwrap(),
        std::path::Path::new("first")
    );

    repo.git.undo(&record).unwrap();
    assert_eq!(
        std::fs::read_link(repo.path().join("link")).unwrap(),
        std::path::Path::new("second")
    );
}

#[test]
fn a_folder_replaced_by_a_link_is_discarded_and_the_link_comes_back() {
    let outside = tempfile::tempdir().unwrap();
    write(outside.path(), "x", "elsewhere\n");
    let repo = repo();
    repo.commit_file("d/x", "content\n", "folder");
    std::fs::remove_dir_all(repo.path().join("d")).unwrap();
    std::os::unix::fs::symlink(outside.path(), repo.path().join("d")).unwrap();

    let record = repo.git.discard_all().unwrap();
    assert!(!repo.path().join("d").is_symlink());
    assert_eq!(read(repo.path(), "d/x"), "content\n");

    repo.git.undo(&record).unwrap();
    assert_eq!(
        std::fs::read_link(repo.path().join("d")).unwrap(),
        outside.path()
    );
    assert_eq!(read(outside.path(), "x"), "elsewhere\n");
}

#[test]
fn a_failed_discard_puts_back_the_link_that_replaced_a_folder() {
    use std::os::unix::fs::PermissionsExt as _;

    let outside = tempfile::tempdir().unwrap();
    write(outside.path(), "x", "elsewhere\n");
    let repo = repo();
    repo.commit_file("d/x", "content\n", "folder");
    std::fs::remove_dir_all(repo.path().join("d")).unwrap();
    std::os::unix::fs::symlink(outside.path(), repo.path().join("d")).unwrap();
    write(repo.path(), "locked/new.txt", "new\n");
    let locked = repo.path().join("locked");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o500)).unwrap();

    let result = repo.git.discard_all();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).unwrap();

    assert!(
        matches!(result, Err(ncrs_git::ActionError::DiscardRolledBack { .. })),
        "{result:?}"
    );
    assert_eq!(
        std::fs::read_link(repo.path().join("d")).unwrap(),
        outside.path()
    );
    assert_eq!(read(outside.path(), "x"), "elsewhere\n");
}

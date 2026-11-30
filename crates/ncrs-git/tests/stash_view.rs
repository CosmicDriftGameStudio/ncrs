//! A stash shows its tracked changes and its untracked files.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod git_cli;

use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use git_cli::{repo, write, Repo};
use ncrs_git::{stash_diff, stash_files, ChangeKind};

fn go() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(false))
}

fn stash_with_all_kinds(include_untracked: bool) -> (Repo, String) {
    let repo = repo();
    write(repo.path(), "a.txt", "one\ntwo\nthree\nfour\n");
    write(repo.path(), "staged.txt", "staged\n");
    repo.sh(&["add", "staged.txt"]);
    write(repo.path(), "u.txt", "untracked line\n");
    let sha = repo
        .git
        .stash_push("t", include_untracked)
        .unwrap()
        .expect("stashed")
        .sha;
    (repo, sha)
}

#[test]
fn the_stash_lists_changed_staged_and_untracked_files() {
    let (repo, sha) = stash_with_all_kinds(true);
    let files = stash_files(repo.path(), &sha, &go()).unwrap();
    let summary: Vec<(&str, ChangeKind, bool)> = files
        .iter()
        .map(|file| (file.path.as_str(), file.kind, file.untracked))
        .collect();
    assert_eq!(
        summary,
        [
            ("a.txt", ChangeKind::Modified, false),
            ("staged.txt", ChangeKind::Added, false),
            ("u.txt", ChangeKind::Added, true),
        ]
    );
}

#[test]
fn the_diff_of_an_untracked_stash_file_shows_its_content() {
    let (repo, sha) = stash_with_all_kinds(true);
    let untracked = stash_diff(repo.path(), &sha, "u.txt", None, true, false, &go()).unwrap();
    assert!(format!("{untracked:?}").contains("untracked line"));
    let tracked = stash_diff(repo.path(), &sha, "a.txt", None, false, false, &go()).unwrap();
    assert!(format!("{tracked:?}").contains("four"));
}

#[test]
fn a_stash_without_untracked_files_has_no_third_parent() {
    let (repo, sha) = stash_with_all_kinds(false);
    let files = stash_files(repo.path(), &sha, &go()).unwrap();
    let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(paths, ["a.txt", "staged.txt"]);
}

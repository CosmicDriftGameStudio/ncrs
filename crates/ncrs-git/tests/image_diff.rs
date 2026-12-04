//! A binary image file carries both of its sides for the preview; other binary files do not.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]
#![allow(
    dead_code,
    reason = "the shared helpers serve several test files; this one needs only some of them"
)]

mod common;

use std::fs;

use common::{not_stopped, repository_with};
use ncrs_git::{compare_files, file_diff, DiffTarget, EMPTY_TREE};

const NEW_PNG: &[u8] = b"\x89PNG\r\n\x1a\n\x00new";

fn working(path: &str) -> DiffTarget {
    DiffTarget {
        commit: None,
        path: path.to_owned(),
        old_path: None,
    }
}

#[test]
fn an_added_png_carries_only_its_new_side_and_other_binaries_none() {
    let (dir, _repository, _) = repository_with(&[("a.txt", "a\n")]);
    fs::write(dir.path().join("pic.png"), NEW_PNG).unwrap();
    fs::write(dir.path().join("other.dat"), b"\x00\x01").unwrap();
    let diff = file_diff(dir.path(), &working("pic.png"), false, &not_stopped()).unwrap();
    let other = file_diff(dir.path(), &working("other.dat"), false, &not_stopped()).unwrap();
    assert!(diff.binary);
    let sides = diff.images.expect("an image has its sides");
    assert_eq!(sides.old, None);
    assert_eq!(sides.new.as_deref(), Some(NEW_PNG));
    assert!(other.binary);
    assert_eq!(other.images, None);
}

#[test]
fn a_committed_png_changed_on_disk_has_old_and_new() {
    let (dir, _repository, _) = repository_with(&[("pic.PNG", "\u{0}old")]);
    fs::write(dir.path().join("pic.PNG"), NEW_PNG).unwrap();
    let diff = file_diff(dir.path(), &working("pic.PNG"), false, &not_stopped()).unwrap();
    let sides = diff.images.expect("the ending counts in any case");
    assert_eq!(sides.old.as_deref(), Some(&b"\x00old"[..]));
    assert_eq!(sides.new.as_deref(), Some(NEW_PNG));
}

#[test]
fn an_empty_tree_stands_for_the_side_before_a_root_commit() {
    let (dir, _repository, first) = repository_with(&[("a.txt", "a\n"), ("b.txt", "b\n")]);
    let files = compare_files(
        dir.path(),
        EMPTY_TREE,
        Some(&first.to_string()),
        &not_stopped(),
    )
    .unwrap();
    let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(paths, ["a.txt", "b.txt"]);
}

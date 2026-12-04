//! A folder that is slow to walk cannot stall the measure: the walk ends at its time limit with
//! what it counted, marked as at least that much.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod common;

use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use common::{entry_for, write, Fake};
use ncrs_fs::WalkRules;
use ncrs_space::{check_before_delete, measure_within, CatalogId, UnknownUse};
use tempfile::TempDir;

/// A tree with many folders one below the other, as a `node_modules` has.
fn wide_tree(root: &Path, folders: usize) {
    write(&root.join("top.bin"), 100);
    for index in 0..folders {
        write(&root.join(format!("pkg{index}/deep/file.bin")), 10);
    }
}

#[test]
fn a_walk_over_its_limit_ends_at_once_with_what_it_counted_marked_as_at_least() {
    let tmp = TempDir::new().unwrap();
    wide_tree(tmp.path(), 300);
    let started = Instant::now();

    let tree = measure_within(
        tmp.path(),
        &AtomicBool::new(false),
        usize::MAX,
        Duration::ZERO,
        Duration::from_millis(100),
        &WalkRules::NONE,
        |_, _| {},
    )
    .unwrap();

    assert!(tree.total.partial);
    assert_eq!(tree.total.bytes, 100, "only the files of the folder itself");
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_walk_within_its_limit_counts_everything_and_is_not_partial() {
    let tmp = TempDir::new().unwrap();
    wide_tree(tmp.path(), 20);

    let tree = measure_within(
        tmp.path(),
        &AtomicBool::new(false),
        0,
        Duration::from_secs(600),
        Duration::from_millis(100),
        &WalkRules::NONE,
        |_, _| {},
    )
    .unwrap();

    assert!(!tree.total.partial);
    assert_eq!(tree.total.bytes, 100 + 20 * 10);
}

#[test]
fn a_running_walk_names_the_folder_it_is_in() {
    let tmp = TempDir::new().unwrap();
    wide_tree(tmp.path(), 5);
    let mut seen: Vec<Option<std::path::PathBuf>> = Vec::new();

    measure_within(
        tmp.path(),
        &AtomicBool::new(false),
        0,
        Duration::from_secs(600),
        Duration::from_millis(100),
        &WalkRules::NONE,
        |_, inside| seen.push(inside.map(Path::to_path_buf)),
    )
    .unwrap();

    // The report interval is 100 ms: a tiny tree may report nothing, never a wrong folder.
    for folder in seen.into_iter().flatten() {
        assert!(folder.starts_with(tmp.path()));
    }
}

#[test]
fn a_size_cut_short_by_the_limit_does_not_fail_the_check_before_the_delete() {
    let tmp = TempDir::new().unwrap();
    let cache = tmp.path().join(".bun/install/cache");
    write(&cache.join("a"), 300);
    let mut entry = entry_for(&cache, CatalogId::Bun);
    entry.size.bytes = 5;
    entry.size.partial = true;

    let checked = check_before_delete(&entry, &Fake::quiet(), UnknownUse::Skip);

    assert_eq!(checked, Ok(()));
}

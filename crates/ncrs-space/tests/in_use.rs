//! An entry a running tool holds is skipped, unless the user said "delete anyway".
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod common;

use std::sync::atomic::AtomicBool;

use common::{entry_for, write, Fake};
use ncrs_space::{delete_chosen, CatalogId, Group, InUsePolicy, Skip, UnknownUse};
use tempfile::TempDir;

fn held_bun_cache(home: &TempDir) -> ncrs_space::Entry {
    let cache = home.path().join(".bun/install/cache");
    write(&cache.join("a"), 300);
    let mut entry = entry_for(&cache, CatalogId::Bun);
    entry.group = Group::InUse;
    entry
}

#[test]
fn a_held_entry_is_skipped_when_the_user_did_not_say_delete_anyway() {
    let home = TempDir::new().unwrap();
    let entry = held_bun_cache(&home);

    let log = delete_chosen(
        std::slice::from_ref(&entry),
        &Fake::running("bun"),
        UnknownUse::Skip,
        InUsePolicy::Respect,
        &[],
        &AtomicBool::new(false),
        |_| {},
    );

    let Err(Skip::ToolRunning(holder)) = &log.rows[0].outcome else {
        panic!("the running tool holds it: {:?}", log.rows[0].outcome);
    };
    assert_eq!(holder.name, "bun");
    assert!(entry.path.exists());
}

#[test]
fn a_held_entry_goes_when_the_user_said_delete_anyway() {
    let home = TempDir::new().unwrap();
    let entry = held_bun_cache(&home);
    let mut reported = 0;

    let log = delete_chosen(
        std::slice::from_ref(&entry),
        &Fake::running("bun"),
        UnknownUse::Skip,
        InUsePolicy::Override,
        &[],
        &AtomicBool::new(false),
        |_| reported += 1,
    );

    assert_eq!(log.rows[0].outcome, Ok(300));
    assert!(!entry.path.exists());
    assert_eq!(reported, 1, "each row is handed over as it is done");
}

//! The merged Rust-build row of old worktrees: one row with the sum, folded on a crowded drive,
//! marked deleted when the run took every folder.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod common;

use std::sync::Arc;

use common::{catalog as catalog_entry, ctx, log_of, now, path, scan_of, send, tab, GB};
use ncrs_space::{CatalogId, LogRow};
use ncrs_space_view::{Finished, Message, RowKind};

const BUILDS: &str = "/Users/marc/.cargo-target";

fn old_builds_scan() -> Arc<ncrs_space::Scan> {
    scan_of(
        vec![
            catalog_entry(
                &format!("{BUILDS}/ncrs-a"),
                CatalogId::CargoTargetHome,
                2 * GB,
            ),
            catalog_entry(
                &format!("{BUILDS}/ncrs-b"),
                CatalogId::CargoTargetHome,
                3 * GB,
            ),
            catalog_entry(&format!("{BUILDS}/ncrs-c"), CatalogId::CargoTargetHome, GB),
        ],
        true,
    )
}

#[test]
fn the_rust_builds_of_old_worktrees_are_one_row_with_the_sum() {
    let ctx = ctx();
    let (state, _) = tab(old_builds_scan(), &ctx);
    let homes: Vec<_> = state
        .rows()
        .iter()
        .filter(|row| row.kind == RowKind::Catalog(CatalogId::CargoTargetHome))
        .collect();
    assert_eq!(homes.len(), 1);
    assert_eq!(homes[0].bytes, 6 * GB);
    assert_eq!(homes[0].members.len(), 3);
    assert_eq!(homes[0].path, path(&format!("{BUILDS}/ncrs-a")));
}

#[test]
fn the_crowded_drive_folds_the_old_builds_and_keeps_the_projects_own_build() {
    let ctx = ctx();
    let (state, _) = tab(common::crowded_scan(true), &ctx);
    let of = |id: CatalogId| -> Vec<_> {
        state
            .rows()
            .iter()
            .filter(|row| row.kind == RowKind::Catalog(id))
            .cloned()
            .collect()
    };
    let old = of(CatalogId::CargoTargetHome);
    assert_eq!(old.len(), 1, "one folded row for the old builds");
    assert_eq!(old[0].members.len(), 24);
    let expected: u64 = (0..24)
        .map(|place: u64| u64::div_euclid((place + 2) * GB, 3))
        .sum();
    assert_eq!(old[0].bytes, expected);
    assert_eq!(of(CatalogId::CargoTarget).len(), 1);
}

#[test]
fn a_run_that_deleted_every_folder_of_the_merged_row_marks_it_deleted() {
    let ctx = ctx();
    let (mut state, _) = tab(old_builds_scan(), &ctx);
    send(&mut state, Message::DeleteSafe, &ctx);
    send(&mut state, Message::ConfirmAccept, &ctx);
    let run = state.running().unwrap().run;
    let rows = ["ncrs-a", "ncrs-b", "ncrs-c"]
        .iter()
        .map(|name| LogRow {
            path: path(&format!("{BUILDS}/{name}")),
            size: GB,
            outcome: Ok(GB),
            last_used: None,
            use_checked: false,
            at: now(),
        })
        .collect();
    send(
        &mut state,
        Message::RunFinished(Finished {
            run,
            log: log_of(rows),
            free_after: None,
            log_error: None,
        }),
        &ctx,
    );
    let row = state.rows().first().cloned().unwrap();
    assert!(state.is_done(&row));
    assert_eq!(state.result().unwrap().outcome_of(&row), Some(Ok(3 * GB)));
}

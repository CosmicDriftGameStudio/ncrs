//! The run while it measures: folders show as soon as they are measured, and the rows of the
//! measure before stay until a new size replaces them.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod common;

use common::{ctx, entry, path, send, small_scan, GB};
use ncrs_space::{EntryKind, Group};
use ncrs_space_view::Message;

const CACHE_ROW: &str = "/Users/marc/.cargo-target";

fn row_of(state: &ncrs_space_view::State, wanted: &str) -> ncrs_space_view::DisplayRow {
    state
        .rows()
        .iter()
        .find(|row| row.path == path(wanted))
        .cloned()
        .unwrap()
}

#[test]
fn a_found_folder_is_listed_while_the_measure_runs_and_can_be_deleted() {
    let ctx = ctx();
    let (mut state, _task) = ncrs_space_view::open(&ctx);
    let run = state.scan_run();
    assert!(state.rows().is_empty());

    send(
        &mut state,
        Message::ScanFound {
            run,
            entry: Box::new(entry(
                "/Users/marc/.cargo-target",
                Group::Safe,
                EntryKind::Catalog(ncrs_space::CatalogId::CargoTarget),
                40 * GB,
            )),
        },
        &ctx,
    );

    assert!(state.is_measuring());
    assert_eq!(state.rows().len(), 1);
    assert_eq!(state.rows()[0].path, path(CACHE_ROW));
    send(&mut state, Message::DeleteSafe, &ctx);
    assert!(state.confirm().is_some());
    send(&mut state, Message::ConfirmCancel, &ctx);

    send(
        &mut state,
        Message::Scanned {
            run,
            scan: Some(small_scan()),
        },
        &ctx,
    );
    assert!(!state.is_measuring());
    assert_eq!(state.rows().len(), 6);
}

#[test]
fn the_rows_of_the_measure_before_stay_until_a_found_folder_replaces_them() {
    let mut ctx = ctx();
    ctx.last_scan = Some(small_scan());
    let (mut state, _task) = ncrs_space_view::open(&ctx);
    let run = state.scan_run();
    assert_eq!(state.rows().len(), 6);

    send(
        &mut state,
        Message::ScanFound {
            run,
            entry: Box::new(entry(
                "/Users/marc/.cargo-target",
                Group::Safe,
                EntryKind::Catalog(ncrs_space::CatalogId::CargoTarget),
                10 * GB,
            )),
        },
        &ctx,
    );

    assert_eq!(state.rows().len(), 6);
    assert_eq!(row_of(&state, CACHE_ROW).bytes, 10 * GB);
}

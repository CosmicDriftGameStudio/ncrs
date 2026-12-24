//! The small rows a group folds into one line, and the sum the head shows for the delete.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod common;

use std::sync::Arc;

use common::{catalog, ctx, press, scan_of, send, small_scan, tab, GB};
use ncrs_space::{CatalogId, Group, Scan};
use ncrs_space_view::{Message, SpaceStop, State, Ui};
use ncrs_ui_kit::page::list_page::PageMessage;

const MB: u64 = 1_000_000;

fn scan_with_small_caches(small: usize) -> Arc<Scan> {
    let mut entries = vec![
        catalog("/Users/marc/.cargo-target", CatalogId::CargoTarget, 40 * GB),
        catalog("/Users/marc/.yarn/cache", CatalogId::Yarn, 6 * GB),
    ];
    for (place, name) in ["go-build", "typescript", "node-gyp", "pypoetry"]
        .into_iter()
        .take(small)
        .enumerate()
    {
        entries.push(catalog(
            &format!("/Users/marc/Library/Caches/{name}"),
            CatalogId::AppCache(name),
            (place as u64 + 1) * 10 * MB,
        ));
    }
    scan_of(entries, true)
}

fn listed_rows(state: &State) -> usize {
    state.stops().iter().filter(|stop| stop.is_row()).count()
}

fn has_small_line(state: &State) -> bool {
    let line = SpaceStop::Small(Group::Safe);
    state.stops().iter().any(|stop| stop.key == line)
}

/// How many of the small rows are ticked, and how many there are.
fn small_ticks(state: &State) -> (usize, usize) {
    let small = state.group_parts(Group::Safe).small;
    let ticked = small.iter().filter(|row| state.is_ticked(row)).count();
    (ticked, small.len())
}

#[test]
fn three_small_rows_fold_into_one_line_and_two_do_not() {
    let app = ctx();
    let (state, _) = tab(scan_with_small_caches(3), &app);
    assert!(has_small_line(&state));
    assert_eq!(listed_rows(&state), 2);

    let (fewer, _) = tab(scan_with_small_caches(2), &app);
    assert!(!has_small_line(&fewer));
    assert_eq!(listed_rows(&fewer), 4);
}

#[test]
fn the_box_of_the_small_line_ticks_and_unticks_all_of_them() {
    let app = ctx();
    let (mut state, _) = tab(scan_with_small_caches(4), &app);
    let all = state.chosen_bytes();
    let small: u64 = state
        .group_parts(Group::Safe)
        .small
        .iter()
        .map(|row| row.bytes)
        .sum();
    assert_eq!(small, 100 * MB);
    assert_eq!(small_ticks(&state), (4, 4));

    send(
        &mut state,
        Message::Page(PageMessage::Ticked(SpaceStop::Small(Group::Safe))),
        &app,
    );
    assert_eq!(small_ticks(&state), (0, 4));
    assert_eq!(state.chosen_bytes(), all - small);

    send(
        &mut state,
        Message::Page(PageMessage::Ticked(SpaceStop::Small(Group::Safe))),
        &app,
    );
    assert_eq!(small_ticks(&state), (4, 4));
    assert_eq!(state.chosen_bytes(), all);
}

#[test]
fn space_on_the_small_line_ticks_them_and_enter_lists_them() {
    let app = ctx();
    let (mut state, _) = tab(scan_with_small_caches(4), &app);
    send(
        &mut state,
        Message::Page(PageMessage::Folded(SpaceStop::Small(Group::Safe))),
        &app,
    );
    assert_eq!(listed_rows(&state), 6, "opened: the four are listed");
    press(&mut state, "enter", &app);
    assert_eq!(listed_rows(&state), 2, "enter on the line folds it again");
    press(&mut state, "space", &app);
    assert_eq!(small_ticks(&state), (0, 4));
}

#[test]
fn the_head_sum_is_what_is_ticked() {
    let app = ctx();
    let (mut state, _) = tab(small_scan(), &app);
    let expected: u64 = state
        .rows()
        .iter()
        .filter(|row| row.is_deletable() && matches!(row.group, Group::Safe | Group::Worktrees))
        .map(|row| row.bytes)
        .sum();
    assert!(expected > 0);
    assert_eq!(state.chosen_bytes(), expected);
    let first = state.rows()[0].clone();
    send(
        &mut state,
        Message::Page(PageMessage::Ticked(SpaceStop::Row(first.path.clone()))),
        &app,
    );
    assert_eq!(state.chosen_bytes(), expected - first.bytes);
}

#[test]
fn a_new_measure_starts_with_an_empty_list_and_nothing_to_delete_until_it_finds_something() {
    let app = ctx();
    let (mut state, _) = tab(scan_with_small_caches(3), &app);
    assert!(state.chosen_count() > 0);
    send(&mut state, Message::Ui(Ui::Rescan), &app);
    assert!(state.is_measuring());
    assert!(state.rows().is_empty());
    assert_eq!(state.chosen_count(), 0);
    send(&mut state, Message::Ui(Ui::DeleteSafe), &app);
    assert!(state.confirm().is_none());
}

#[test]
fn the_free_space_after_the_cleanup_counts_what_the_delete_button_takes() {
    let app = ctx();
    let (mut state, _) = tab(common::board_scan(true), &app);
    let free = state.scan().unwrap().volume.available;
    let safe = state.ticked_bytes(Group::Safe);
    let worktrees = state.ticked_bytes(Group::Worktrees);
    assert!(safe > 0);
    assert!(worktrees > 0);
    assert_eq!(state.free_after_chosen(), Some(free + safe + worktrees));
    send(
        &mut state,
        Message::Page(PageMessage::Ticked(SpaceStop::Head(Group::Safe))),
        &app,
    );
    assert_eq!(state.free_after_chosen(), Some(free + worktrees));
}

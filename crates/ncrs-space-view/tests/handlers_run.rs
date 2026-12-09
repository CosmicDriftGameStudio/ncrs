//! What the tab does around a delete: in-use rows that can be ticked and the question about the
//! programs, a delete while the measure runs, the run that shows each row live, own files ticked
//! in a result, and rows that are gone staying gone.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod common;

use std::sync::atomic::Ordering;

use common::{ctx, entry, log_of, now, path, send, small_scan, tab, GB};
use ncrs_space::{CatalogId, EntryKind, Group, InUsePolicy, LogRow, Skip, VolumeSpace};
use ncrs_space_view::{Action, ConfirmKind, Finished, Message, RunStatus, State};

const CARGO: &str = "/Users/marc/.cargo-target";
const YARN: &str = "/Users/marc/.yarn/cache";
const GRADLE: &str = "/Users/marc/.gradle";
const MOVIES: &str = "/Users/marc/Movies";

fn row_of(state: &State, wanted: &str) -> ncrs_space_view::DisplayRow {
    state
        .rows()
        .iter()
        .find(|row| row.path == path(wanted))
        .cloned()
        .unwrap()
}

fn done(location: &str, bytes: u64) -> LogRow {
    LogRow {
        path: path(location),
        size: bytes,
        outcome: Ok(bytes),
        last_used: None,
        use_checked: false,
        at: now(),
    }
}

fn finish(state: &mut State, rows: Vec<LogRow>, free_after: u64) {
    let run = state.running().unwrap().run;
    send(
        state,
        Message::RunFinished(Finished {
            run,
            log: log_of(rows),
            free_after: Some(free_after),
            log_error: None,
        }),
        &ctx(),
    );
}

#[test]
fn a_row_in_use_starts_unticked_and_can_be_ticked_by_row_and_by_group() {
    let app = ctx();
    let (mut state, _) = tab(small_scan(), &app);
    assert!(!state.is_ticked(&row_of(&state, GRADLE)));

    send(&mut state, Message::RowPressed(path(GRADLE)), &app);
    send(&mut state, Message::Toggle, &app);
    assert!(state.is_ticked(&row_of(&state, GRADLE)));
    send(&mut state, Message::Toggle, &app);
    assert!(!state.is_ticked(&row_of(&state, GRADLE)));

    send(&mut state, Message::HeadTicked(Group::InUse), &app);
    assert!(state.is_ticked(&row_of(&state, GRADLE)));
}

#[test]
fn the_dialog_names_the_running_program_and_leaves_the_folder_out_until_answered() {
    let app = ctx();
    let (mut state, _) = tab(small_scan(), &app);
    send(&mut state, Message::HeadTicked(Group::InUse), &app);

    send(&mut state, Message::DeleteSafe, &app);
    let ask = state.confirm().unwrap();
    assert_eq!(ask.holders, ["gradle"]);
    assert!(ask.asks_about_in_use());
    assert!(!ask.with_in_use);
    assert_eq!(ask.plan().safe.len(), 2, "the two safe folders only");
    assert_eq!(ask.plan().in_use, InUsePolicy::Respect);

    send(&mut state, Message::ConfirmInUseToggled, &app);
    let plan = state.confirm().unwrap().plan();
    assert_eq!(plan.safe.len(), 3);
    assert_eq!(plan.in_use, InUsePolicy::Override);
    assert!(plan.safe.iter().any(|entry| entry.path == path(GRADLE)));
}

#[test]
fn without_the_answer_nothing_in_use_goes_into_the_run() {
    let app = ctx();
    let (mut state, _) = tab(small_scan(), &app);
    send(&mut state, Message::HeadTicked(Group::InUse), &app);
    send(&mut state, Message::DeleteSafe, &app);
    send(&mut state, Message::ConfirmAccept, &app);

    let running = state.running().unwrap();
    assert!(running
        .plan
        .safe
        .iter()
        .all(|entry| entry.group == Group::Safe));
    assert_eq!(running.plan.in_use, InUsePolicy::Respect);
}

#[test]
fn the_delete_works_while_the_measure_runs_and_the_measure_follows_the_run() {
    let app = ctx();
    let (mut state, _task) = ncrs_space_view::open(&app);
    let measure = state.scan_run();
    send(
        &mut state,
        Message::ScanFound {
            run: measure,
            entry: Box::new(entry(
                CARGO,
                Group::Safe,
                EntryKind::Catalog(CatalogId::CargoTarget),
                40 * GB,
            )),
        },
        &app,
    );
    assert!(state.is_measuring());
    let stop = std::sync::Arc::clone(&state.measuring().unwrap().stop);

    send(&mut state, Message::DeleteSafe, &app);
    assert!(state.confirm().is_some(), "found and ticked: it can go");
    send(&mut state, Message::ConfirmAccept, &app);
    assert!(state.running().is_some());
    assert!(stop.load(Ordering::Relaxed), "the old measure is stopped");

    finish(&mut state, vec![done(CARGO, 40 * GB)], 118 * GB);
    assert!(state.is_measuring(), "a new measure follows the run");
    assert_ne!(state.scan_run(), measure);
    let before = state.measuring().unwrap().before.clone().unwrap();
    assert!(before.entries.iter().all(|entry| entry.path != path(CARGO)));
}

#[test]
fn the_run_view_is_up_at_once_and_each_row_says_where_the_run_is() {
    let app = ctx();
    let (mut state, _) = tab(small_scan(), &app);
    send(&mut state, Message::DeleteSafe, &app);
    send(&mut state, Message::ConfirmAccept, &app);

    assert!(state.in_run_view());
    let running = state.running().unwrap();
    assert_eq!(
        running.status_of(&row_of(&state, CARGO)),
        RunStatus::Deleting
    );
    assert_eq!(running.status_of(&row_of(&state, YARN)), RunStatus::Waiting);
    assert_eq!(
        running.status_of(&row_of(&state, MOVIES)),
        RunStatus::NotInRun
    );
    assert_eq!(running.freed(), 0);

    let run = running.run;
    send(
        &mut state,
        Message::RunRow {
            run,
            row: Box::new(done(CARGO, 40 * GB)),
        },
        &app,
    );
    let after_one = state.running().unwrap();
    assert_eq!(
        after_one.status_of(&row_of(&state, CARGO)),
        RunStatus::Done(40 * GB)
    );
    assert_eq!(
        after_one.status_of(&row_of(&state, YARN)),
        RunStatus::Deleting
    );
    assert_eq!(after_one.freed(), 40 * GB, "the total grows with every row");
    assert_eq!(after_one.done, 1);

    send(
        &mut state,
        Message::RunRow {
            run,
            row: Box::new(LogRow {
                outcome: Err(Skip::Changed),
                ..done(YARN, 6 * GB)
            }),
        },
        &app,
    );
    assert_eq!(
        state.running().unwrap().status_of(&row_of(&state, YARN)),
        RunStatus::Skipped(&Skip::Changed)
    );
    assert_eq!(state.freed_in(Group::Safe), 40 * GB);

    send(
        &mut state,
        Message::RunRow {
            run: run + 9,
            row: Box::new(done(MOVIES, GB)),
        },
        &app,
    );
    assert_eq!(
        state.running().unwrap().rows.len(),
        2,
        "a stale run is ignored"
    );
}

#[test]
fn own_files_can_be_ticked_in_a_result_and_go_to_the_trash_after_the_question() {
    let app = ctx();
    let (mut state, _) = tab(small_scan(), &app);
    send(&mut state, Message::DeleteSafe, &app);
    send(&mut state, Message::ConfirmAccept, &app);
    finish(&mut state, vec![done(CARGO, 40 * GB)], 118 * GB);
    assert!(state.result().is_some());

    assert!(!state.is_ticked(&row_of(&state, MOVIES)));
    send(&mut state, Message::RowPressed(path(MOVIES)), &app);
    send(&mut state, Message::Toggle, &app);
    assert!(state.is_ticked(&row_of(&state, MOVIES)));

    send(&mut state, Message::DeleteOnlyThis, &app);
    let ask = state.confirm().unwrap();
    assert_eq!(ask.kind, ConfirmKind::One);
    assert!(ask.own_only());
    assert_eq!(ask.own_bytes(), 30 * GB);

    let actions = send(&mut state, Message::ConfirmAccept, &app);
    assert!(state.running().is_none(), "the trash is no run of the tab");
    let Some(Action::TrashOwn { root, items, .. }) = actions.first() else {
        panic!("the files go to the trash: {actions:?}");
    };
    assert_eq!(root, &path("/Users/marc"));
    assert_eq!(items.len(), 1);

    send(
        &mut state,
        Message::Decide(ncrs_space_view::DecideMessage::Trashed(vec![path(MOVIES)])),
        &app,
    );
    assert!(state.rows().iter().all(|row| row.path != path(MOVIES)));
}

#[test]
fn the_group_box_of_the_decide_group_in_a_result_ticks_all_its_folders() {
    let app = ctx();
    let (mut state, _) = tab(small_scan(), &app);
    send(&mut state, Message::DeleteSafe, &app);
    send(&mut state, Message::ConfirmAccept, &app);
    finish(&mut state, vec![done(CARGO, 40 * GB)], 118 * GB);

    send(&mut state, Message::HeadTicked(Group::Decide), &app);
    assert_eq!(state.open_ticked_count(Group::Decide), 2);
    send(&mut state, Message::DeleteSafe, &app);
    assert_eq!(
        state.confirm().unwrap().own.len(),
        3,
        "the two items of Downloads and Movies"
    );
    send(&mut state, Message::Escape, &app);
    send(&mut state, Message::HeadTicked(Group::Decide), &app);
    assert_eq!(state.open_ticked_count(Group::Decide), 0);
}

#[test]
fn a_result_row_opens_in_the_panel() {
    let app = ctx();
    let (mut state, _) = tab(small_scan(), &app);
    send(&mut state, Message::DeleteSafe, &app);
    send(&mut state, Message::ConfirmAccept, &app);
    finish(&mut state, vec![done(CARGO, 40 * GB)], 118 * GB);

    let actions = send(&mut state, Message::RowOpened(path(MOVIES)), &app);
    assert_eq!(actions, [Action::ShowInPanel(path(MOVIES))]);
}

#[test]
fn deleted_rows_are_gone_when_the_result_closes_and_the_free_space_is_the_disks() {
    let app = ctx();
    let (mut state, _) = tab(small_scan(), &app);
    send(&mut state, Message::DeleteSafe, &app);
    send(&mut state, Message::ConfirmAccept, &app);
    finish(&mut state, vec![done(CARGO, 40 * GB)], 118 * GB);

    send(&mut state, Message::CloseResult, &app);
    assert!(state.rows().iter().all(|row| row.path != path(CARGO)));
    assert!(state
        .scan()
        .unwrap()
        .entries
        .iter()
        .all(|entry| entry.path != path(CARGO)));
    assert_eq!(state.volume_now().unwrap().available, 118 * GB);
}

#[test]
fn a_new_measure_after_a_delete_starts_without_the_rows_of_the_old_result() {
    let app = ctx();
    let (mut state, _) = tab(small_scan(), &app);
    send(&mut state, Message::DeleteSafe, &app);
    send(&mut state, Message::ConfirmAccept, &app);
    finish(&mut state, vec![done(CARGO, 40 * GB)], 118 * GB);

    send(&mut state, Message::Rescan, &app);
    assert!(state.result().is_none());
    assert!(state.rows().is_empty(), "no row of the old result stays");
    assert!(state.scan().is_none());
    assert!(state.is_measuring());

    let run = state.scan_run();
    send(
        &mut state,
        Message::ScanProgress {
            run,
            progress: ncrs_space::MeasureProgress {
                volume: Some(VolumeSpace {
                    total: 926 * GB,
                    available: 121 * GB,
                }),
                ..ncrs_space::MeasureProgress::default()
            },
        },
        &app,
    );
    assert_eq!(
        state.volume_now().unwrap().available,
        121 * GB,
        "the drive is read fresh from the disk, not from the earlier measure"
    );

    send(
        &mut state,
        Message::ScanFound {
            run,
            entry: Box::new(entry(
                YARN,
                Group::Safe,
                EntryKind::Catalog(CatalogId::Yarn),
                6 * GB,
            )),
        },
        &app,
    );
    assert_eq!(state.rows().len(), 1, "only what the new measure found");
}

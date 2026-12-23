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

use common::{ctx, entry, log_of, now, path, scan_of, send, small_scan, tab, worktree, GB};
use ncrs_space::{CatalogId, EntryKind, Group, InUsePolicy, LogRow, Skip, VolumeSpace};
use ncrs_space_view::{Action, ConfirmKind, DecideMessage, Finished, Message, RunStatus, State};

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
        Message::Decide(ncrs_space_view::DecideMessage::Trashed {
            paths: vec![path(MOVIES)],
            emptied: false,
        }),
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

#[test]
fn a_run_that_left_a_safe_folder_does_not_say_all_safe_ones_went() {
    let app = ctx();
    let tree = "/Users/marc/code/ncrs/.wt/old-a";
    let only_worktrees = scan_of(vec![worktree(tree, "feat/old-a", 11 * GB)], true);
    for (scan, rows, all_gone) in [
        (small_scan(), vec![done(CARGO, 40 * GB)], false),
        (
            small_scan(),
            vec![done(CARGO, 40 * GB), done(YARN, 6 * GB)],
            true,
        ),
        (only_worktrees, vec![done(tree, 11 * GB)], false),
    ] {
        let (mut state, _) = tab(scan, &app);
        send(&mut state, Message::DeleteSafe, &app);
        send(&mut state, Message::ConfirmAccept, &app);
        finish(&mut state, rows, 118 * GB);
        assert_eq!(state.result().unwrap().all_safe_gone, all_gone);
    }
}

#[test]
fn an_undo_without_a_decide_pane_keeps_the_rows_while_it_measures_again() {
    let app = ctx();
    let (mut state, _) = tab(small_scan(), &app);
    let shown = state.rows().len();

    send(&mut state, Message::Decide(DecideMessage::Undone(1)), &app);
    let run = state.scan_run();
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

    assert!(state.is_measuring());
    assert_eq!(state.rows().len(), shown);
}

#[test]
fn a_delete_without_a_license_removes_nothing_and_asks_the_app_for_its_notice() {
    let mut app = ctx();
    app.changes_allowed = false;
    let (mut state, _) = tab(small_scan(), &app);
    send(&mut state, Message::DeleteSafe, &app);

    let actions = send(&mut state, Message::ConfirmAccept, &app);

    assert_eq!(actions, [Action::RefusedLocked]);
    assert!(state.running().is_none());
}

#[test]
fn the_undo_key_takes_the_trash_run_back_without_a_decide_pane() {
    let mut ctx = ctx();
    let (mut state, _) = tab(small_scan(), &ctx);
    assert!(send(&mut state, Message::Decide(DecideMessage::Undo), &ctx).is_empty());
    ctx.can_undo_trash = true;
    assert_eq!(
        send(&mut state, Message::Decide(DecideMessage::Undo), &ctx),
        [Action::UndoTrash]
    );
}

#[test]
fn free_now_is_the_free_space_after_the_run_while_the_measure_runs() {
    let app = ctx();
    let (mut state, _) = tab(small_scan(), &app);
    send(&mut state, Message::DeleteSafe, &app);
    send(&mut state, Message::ConfirmAccept, &app);
    finish(&mut state, vec![done(CARGO, 40 * GB)], 118 * GB);
    assert!(state.is_measuring());
    assert_eq!(state.volume_now().unwrap().available, 118 * GB);
}

fn measured_again(state: &mut State, scan: std::sync::Arc<ncrs_space::Scan>) {
    let run = state.scan_run();
    send(
        state,
        Message::Scanned {
            run,
            scan: Some(scan),
        },
        &ctx(),
    );
}

#[test]
fn an_undo_under_a_result_lists_the_restored_folder_beside_the_deleted_ones() {
    let app = ctx();
    let (mut state, _) = tab(small_scan(), &app);
    send(&mut state, Message::DeleteSafe, &app);
    send(&mut state, Message::ConfirmAccept, &app);
    finish(&mut state, vec![done(CARGO, 40 * GB)], 118 * GB);
    send(
        &mut state,
        Message::Decide(DecideMessage::Trashed {
            paths: vec![path(MOVIES)],
            emptied: false,
        }),
        &app,
    );

    send(&mut state, Message::Decide(DecideMessage::Undone(1)), &app);
    let mut measured = (*small_scan()).clone();
    measured.entries.retain(|entry| entry.path != path(CARGO));
    measured_again(&mut state, std::sync::Arc::new(measured));

    assert!(state.result().is_some());
    assert!(state.rows().iter().any(|row| row.path == path(MOVIES)));
    assert!(state.rows().iter().any(|row| row.path == path(CARGO)));
    send(&mut state, Message::CloseResult, &app);
    assert!(state.rows().iter().all(|row| row.path != path(CARGO)));
}

const SETUP: &str = "/Users/marc/Downloads/Setup.dmg";

fn open_downloads() -> State {
    let app = ctx();
    let (mut state, _) = tab(small_scan(), &app);
    send(
        &mut state,
        Message::OpenDecide(ncrs_space_view::DecideTarget::Downloads),
        &app,
    );
    assert!(state.decide().is_some(), "the pane is open");
    state
}

#[test]
fn what_the_pane_trashes_leaves_the_list_behind_it() {
    let app = ctx();
    let mut state = open_downloads();

    send(
        &mut state,
        Message::Decide(DecideMessage::Trashed {
            paths: vec![path(SETUP)],
            emptied: false,
        }),
        &app,
    );
    send(&mut state, Message::Escape, &app);

    let entries = &state.scan().unwrap().entries;
    assert!(entries.iter().all(|entry| entry.path != path(SETUP)));
}

#[test]
fn an_undo_in_the_pane_measures_the_list_behind_it_again() {
    let app = ctx();
    let mut state = open_downloads();

    send(&mut state, Message::Decide(DecideMessage::Undone(1)), &app);

    assert!(state.is_measuring());
}

#[test]
fn a_refused_trash_in_the_pane_leaves_the_button_usable() {
    let mut app = ctx();
    let mut state = open_downloads();
    let groups = ncrs_space::decide::DownloadGroups {
        rest: vec![ncrs_space::decide::DownloadItem {
            path: path(SETUP),
            size: 3 * GB,
            modified: None,
            touched: None,
            is_folder: false,
            last_opened: None,
            open_count: None,
        }],
        ..Default::default()
    };
    send(
        &mut state,
        Message::Decide(DecideMessage::Loaded {
            folder: path("/Users/marc/Downloads"),
            groups: Box::new(groups),
        }),
        &app,
    );
    send(
        &mut state,
        Message::Decide(DecideMessage::GroupToggled(
            ncrs_space_view::DecideGroupKind::Rest,
        )),
        &app,
    );
    app.changes_allowed = false;

    let actions = send(&mut state, Message::Decide(DecideMessage::Trash), &app);

    assert_eq!(actions, [Action::RefusedLocked]);
    assert!(!state.decide().unwrap().is_trashing());
}

#[test]
fn a_delete_that_stopped_the_measure_does_not_say_all_safe_ones_went() {
    let app = ctx();
    let (mut state, _) = tab(small_scan(), &app);
    send(&mut state, Message::Rescan, &app);
    let run = state.scan_run();
    for found in &small_scan().entries {
        send(
            &mut state,
            Message::ScanFound {
                run,
                entry: Box::new(found.clone()),
            },
            &app,
        );
    }

    send(&mut state, Message::DeleteSafe, &app);
    send(&mut state, Message::ConfirmAccept, &app);
    finish(
        &mut state,
        vec![done(CARGO, 40 * GB), done(YARN, 6 * GB)],
        118 * GB,
    );

    assert!(!state.result().unwrap().all_safe_gone);
}

//! The tab without a window: keys, the dialog, the run, the result and the decide pane,
//! driven by messages on a scan that was written down.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod common;

use std::sync::atomic::Ordering;
use std::sync::Arc;

use common::{
    board_scan, click, ctx, entry, item, load_downloads, log_of, now, path, press, row_of, scan_of,
    send, small_scan, tab, GB, HOME,
};
use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::Size;
use ncrs_space::decide::{DecideKind, DownloadGroups, Matched};
use ncrs_space::{EntryKind, Group, LogRow, Skip, UnknownUse};
use ncrs_space_view::{
    commands, message_of_command, space_key, Action, AppKey, ConfirmKind, Ctx, DecideNotice,
    DecideTarget, Done, Finished, Message, RowKind, SpaceKeys, SpaceStop, State, Ui,
};
use ncrs_ui_kit::confirm::ConfirmFocus;
use ncrs_ui_kit::page::keys::{KeyMode, PageKey, Step};
use ncrs_ui_kit::page::list_page::PageMessage;

const CACHE_ROW: &str = "/Users/marc/.cargo-target";

#[test]
fn a_new_tab_measures_and_the_answer_fills_the_groups() {
    let ctx = ctx();
    let (state, actions) = tab(small_scan(), &ctx);
    assert!(!state.is_measuring());
    assert!(matches!(actions.as_slice(), [Action::Measured(_)]));
    let groups: Vec<Group> = state.rows().iter().map(|row| row.group).collect();
    assert_eq!(
        groups,
        [
            Group::Safe,
            Group::Safe,
            Group::Worktrees,
            Group::Decide,
            Group::Decide,
            Group::InUse
        ]
    );
    let downloads = state
        .rows()
        .iter()
        .filter(|row| row.kind == RowKind::Downloads)
        .count();
    assert_eq!(downloads, 1, "the items of Downloads are one row");
}

#[test]
fn the_pane_offers_downloads_first_and_the_session_logs_second_and_no_backups() {
    let ctx = ctx();
    let decide_kind =
        |folder: &str, kind: DecideKind| entry(folder, Group::Decide, EntryKind::Decide(kind), GB);
    let scan = scan_of(
        vec![
            decide_kind("/Users/marc/Backups", DecideKind::Backups),
            decide_kind(
                "/Users/marc/.claude-cosmic/projects",
                DecideKind::SessionLogs,
            ),
            decide_kind("/Users/marc/Downloads/Setup.dmg", DecideKind::InstalledApp),
        ],
        true,
    );
    let (state, _) = tab(scan, &ctx);
    assert_eq!(
        state.offered_targets(),
        [DecideTarget::Downloads, DecideTarget::SessionLogs]
    );
}

#[test]
fn an_answer_of_an_older_measure_is_dropped() {
    let ctx = ctx();
    let (mut state, _) = tab(small_scan(), &ctx);
    send(&mut state, Message::Ui(Ui::Rescan), &ctx);
    let stale = state.scan_run() - 1;
    let actions = send(
        &mut state,
        Message::Done(Done::Scanned {
            run: stale,
            scan: Some(small_scan()),
        }),
        &ctx,
    );
    assert!(actions.is_empty());
    assert!(state.is_measuring());
}

/// The place of the cursor in the list, and how many stops there are.
fn cursor_at(state: &State) -> (usize, usize) {
    let stops = state.stops();
    (state.page.list().index(&stops), stops.len())
}

#[test]
fn the_cursor_walks_heads_and_rows_and_the_ends_are_reachable() {
    let ctx = ctx();
    let (mut state, _) = tab(small_scan(), &ctx);
    let (at, count) = cursor_at(&state);
    assert_eq!(at, 1, "the cursor starts on the first row");
    let list_size = Size::new(1200.0, 900.0);
    send(
        &mut state,
        Message::Page(PageMessage::Sized(list_size)),
        &ctx,
    );
    for (key, expected) in [
        ("up", 0),
        ("down", 1),
        ("home", 0),
        ("end", count - 1),
        ("home", 0),
        ("pagedown", count - 1),
        ("pageup", 0),
    ] {
        press(&mut state, key, &ctx);
        assert_eq!(cursor_at(&state), (expected, count), "{key}");
    }
}

#[test]
fn left_closes_a_group_and_right_opens_it() {
    let ctx = ctx();
    let (mut state, _) = tab(small_scan(), &ctx);
    let head = SpaceStop::Head(Group::Safe);
    let open_stops = state.stops().len();
    press(&mut state, "home left", &ctx);
    assert!(!state.is_open(&head));
    assert!(state.stops().len() < open_stops);
    press(&mut state, "right", &ctx);
    assert!(state.is_open(&head));
    press(&mut state, "down left", &ctx);
    assert_eq!(cursor_at(&state).0, 0, "from a row, left goes to the head");
}

#[test]
fn space_unticks_a_row_and_the_total_follows() {
    let ctx = ctx();
    let (mut state, _) = tab(small_scan(), &ctx);
    let before = state.ticked_bytes(Group::Safe);
    send(&mut state, click(CACHE_ROW), &ctx);
    press(&mut state, "space", &ctx);
    assert_eq!(state.ticked_bytes(Group::Safe), before - 40 * GB);
    press(&mut state, "space", &ctx);
    assert_eq!(state.ticked_bytes(Group::Safe), before);
}

#[test]
fn a_row_in_use_is_not_in_the_delete_until_it_is_ticked() {
    let ctx = ctx();
    let (mut state, _) = tab(small_scan(), &ctx);
    assert!(!state.is_ticked(&row_of(&state, "/Users/marc/.gradle")));
    send(&mut state, click("/Users/marc/.gradle"), &ctx);
    press(&mut state, "space", &ctx);
    assert!(state.is_ticked(&row_of(&state, "/Users/marc/.gradle")));
}

#[test]
fn the_dialog_opens_with_the_focus_on_cancel_and_escape_closes_it_without_deleting() {
    let ctx = ctx();
    let (mut state, _) = tab(small_scan(), &ctx);
    send(&mut state, Message::Ui(Ui::DeleteSafe), &ctx);
    let ask = state.confirm().unwrap();
    assert_eq!(ask.kind, ConfirmKind::Safe);
    assert_eq!(ask.focus.focus(), ConfirmFocus::Cancel);
    assert_eq!(ask.safe.len(), 2);
    let actions = press(&mut state, "esc", &ctx);
    assert!(state.confirm().is_none());
    assert!(state.running().is_none());
    assert!(actions.is_empty(), "the first Esc only closes the dialog");
}

#[test]
fn enter_on_cancel_closes_and_enter_on_the_delete_button_starts_the_run() {
    let ctx = ctx();
    let (mut state, _) = tab(small_scan(), &ctx);
    send(&mut state, Message::Ui(Ui::DeleteSafe), &ctx);
    press(&mut state, "enter", &ctx);
    assert!(state.confirm().is_none());
    assert!(state.running().is_none());
    send(&mut state, Message::Ui(Ui::DeleteSafe), &ctx);
    press(&mut state, "tab", &ctx);
    assert_eq!(
        state.confirm().unwrap().focus.focus(),
        ConfirmFocus::Confirm
    );
    let actions = press(&mut state, "enter", &ctx);
    let running = state.running().unwrap();
    assert_eq!(running.plan.safe.len(), 2);
    assert_eq!(running.plan.unknown, UnknownUse::Skip);
    assert!(matches!(actions.as_slice(), [Action::SetJobProgress(_)]));
}

#[test]
fn without_a_process_list_the_dialog_says_so_and_the_run_goes_on_after_the_confirm() {
    let mut ctx = ctx();
    ctx.processes_known = false;
    let (mut state, _) = tab(small_scan(), &ctx);
    send(&mut state, Message::Ui(Ui::DeleteSafe), &ctx);
    assert!(state.confirm().unwrap().unknown_use);
    send(&mut state, Message::Ui(Ui::Answered(true)), &ctx);
    assert_eq!(
        state.running().unwrap().plan.unknown,
        UnknownUse::AllowAfterConfirm
    );
}

#[test]
fn the_store_build_has_no_worktrees() {
    let mut ctx = ctx();
    ctx.store_build = true;
    let (mut state, _) = tab(small_scan(), &ctx);
    assert!(state.rows().iter().all(|row| row.group != Group::Worktrees));
    send(&mut state, Message::Ui(Ui::RemoveWorktrees), &ctx);
    assert!(state.confirm().is_none());
    send(&mut state, Message::Ui(Ui::DeleteSafe), &ctx);
    send(
        &mut state,
        Message::Ui(Ui::ConfirmWithWorktreesToggled),
        &ctx,
    );
    assert!(!state.confirm().unwrap().with_worktrees);
}

#[test]
fn the_checkbox_takes_the_merged_worktrees_along() {
    let ctx = ctx();
    let (mut state, _) = tab(small_scan(), &ctx);
    send(&mut state, Message::Ui(Ui::DeleteSafe), &ctx);
    assert!(
        state.confirm().unwrap().with_worktrees,
        "the box starts as the list ticks the worktree group"
    );
    assert_eq!(state.confirm().unwrap().plan().worktrees.len(), 1);
    send(
        &mut state,
        Message::Ui(Ui::ConfirmWithWorktreesToggled),
        &ctx,
    );
    assert!(state.confirm().unwrap().plan().worktrees.is_empty());
}

#[test]
fn the_worktree_button_asks_only_about_worktrees() {
    let ctx = ctx();
    let (mut state, _) = tab(small_scan(), &ctx);
    send(&mut state, Message::Ui(Ui::RemoveWorktrees), &ctx);
    let ask = state.confirm().unwrap();
    assert_eq!(ask.kind, ConfirmKind::Worktrees);
    assert!(ask.safe.is_empty());
    assert_eq!(ask.worktrees.len(), 1);
}

fn finished_run(state: &mut State, ctx: &Ctx) -> Vec<Action> {
    send(state, Message::Ui(Ui::DeleteSafe), ctx);
    send(state, Message::Ui(Ui::Answered(true)), ctx);
    let run = state.running().unwrap().run;
    let log = log_of(vec![
        LogRow {
            path: path(CACHE_ROW),
            size: 40 * GB,
            outcome: Ok(40 * GB),
            last_used: None,
            use_checked: false,
            at: now(),
        },
        LogRow {
            path: path("/Users/marc/.yarn/cache"),
            size: 6 * GB,
            outcome: Err(Skip::UseUnknown),
            last_used: None,
            use_checked: false,
            at: now(),
        },
    ]);
    send(
        state,
        Message::Done(Done::RunFinished(Finished {
            run,
            log,
            free_after: Some(118 * GB),
            log_error: None,
        })),
        ctx,
    )
}

#[test]
fn a_finished_run_shows_what_it_freed_and_what_it_skipped() {
    let ctx = ctx();
    let (mut state, _) = tab(small_scan(), &ctx);
    let actions = finished_run(&mut state, &ctx);
    assert_eq!(actions, [Action::ClearJobProgress]);
    let result = state.result().unwrap();
    assert_eq!(result.freed(), 40 * GB);
    assert_eq!(result.deleted(), 1);
    assert_eq!(result.skipped(), 1);
    assert_eq!(result.free_before, 78 * GB);
    assert_eq!(result.free_after, Some(118 * GB));
    assert!(state.running().is_none());
    assert!(
        state.is_measuring(),
        "the drive is measured again after a run"
    );
}

#[test]
fn a_run_of_an_older_number_is_not_taken_for_the_current_one() {
    let ctx = ctx();
    let (mut state, _) = tab(small_scan(), &ctx);
    send(&mut state, Message::Ui(Ui::DeleteSafe), &ctx);
    send(&mut state, Message::Ui(Ui::Answered(true)), &ctx);
    let run = state.running().unwrap().run;
    let actions = send(
        &mut state,
        Message::Done(Done::RunFinished(Finished {
            run: run + 7,
            log: log_of(Vec::new()),
            free_after: None,
            log_error: None,
        })),
        &ctx,
    );
    assert!(actions.is_empty());
    assert!(state.running().is_some());
    assert!(state.result().is_none());
}

#[test]
fn try_again_asks_once_more_about_the_skipped_rows_only() {
    let ctx = ctx();
    let (mut state, _) = tab(small_scan(), &ctx);
    finished_run(&mut state, &ctx);
    let run = state.scan_run();
    send(
        &mut state,
        Message::Done(Done::Scanned {
            run,
            scan: Some(small_scan()),
        }),
        &ctx,
    );
    send(&mut state, Message::Ui(Ui::Retry), &ctx);
    let ask = state.confirm().unwrap();
    assert_eq!(ask.focus.focus(), ConfirmFocus::Cancel);
    let paths: Vec<_> = ask.safe.iter().map(|entry| entry.path.clone()).collect();
    assert_eq!(paths, [path("/Users/marc/.yarn/cache")]);
}

#[test]
fn reading_the_log_fills_the_result_and_escape_closes_it() {
    let ctx = ctx();
    let (mut state, _) = tab(small_scan(), &ctx);
    finished_run(&mut state, &ctx);
    let text =
        "# run\tstarted=1790000000\tfinished=1790000005\tfreed=10\n1790000001\t/a\t10\tfreed\t10";
    send(
        &mut state,
        Message::Done(Done::LogRead(text.lines().map(str::to_owned).collect())),
        &ctx,
    );
    assert!(state.result().unwrap().log_run.is_some());
    press(&mut state, "esc", &ctx);
    assert!(state.result().is_none());
}

#[test]
fn escape_stops_a_measure_and_only_then_closes_the_tab() {
    let ctx = ctx();
    let (mut state, _) = tab(small_scan(), &ctx);
    send(&mut state, Message::Ui(Ui::Rescan), &ctx);
    let stop = Arc::clone(&state.measuring().unwrap().stop);
    assert!(!stop.load(Ordering::Relaxed));
    let actions = press(&mut state, "esc", &ctx);
    assert!(stop.load(Ordering::Relaxed));
    assert!(actions.is_empty());
    let run = state.scan_run();
    send(
        &mut state,
        Message::Done(Done::Scanned { run, scan: None }),
        &ctx,
    );
    assert!(state.failure().is_none(), "a stopped measure is no failure");
    let closing = press(&mut state, "esc", &ctx);
    assert_eq!(closing, [Action::Closed]);
}

#[test]
fn after_a_run_the_banner_the_drive_and_the_status_bar_share_the_new_measure() {
    let ctx = ctx();
    let (mut state, _) = tab(small_scan(), &ctx);
    let before = state.volume_now().unwrap().available;
    send(&mut state, Message::Ui(Ui::DeleteSafe), &ctx);
    send(&mut state, Message::Ui(Ui::Answered(true)), &ctx);
    let run = state.running().unwrap().run;
    let after = before + 5 * GB;
    send(
        &mut state,
        Message::Done(Done::RunFinished(Finished {
            run,
            log: log_of(Vec::new()),
            free_after: Some(before),
            log_error: None,
        })),
        &ctx,
    );
    let mut again = (*small_scan()).clone();
    again.volume.available = after;
    let again_run = state.scan_run();
    send(
        &mut state,
        Message::Done(Done::Scanned {
            run: again_run,
            scan: Some(Arc::new(again)),
        }),
        &ctx,
    );
    assert_eq!(state.volume_now().unwrap().available, after);
}

#[test]
fn a_measure_that_ends_without_a_result_shows_a_failure() {
    let ctx = ctx();
    let (mut state, _) = tab(small_scan(), &ctx);
    send(&mut state, Message::Ui(Ui::Rescan), &ctx);
    let run = state.scan_run();
    send(
        &mut state,
        Message::Done(Done::Scanned { run, scan: None }),
        &ctx,
    );
    assert!(state
        .failure()
        .is_some_and(|text| text.contains("gemessen")));
}

#[test]
fn the_merged_worktrees_fold_after_the_first_ones_until_expanded() {
    let ctx = ctx();
    let (mut state, _) = tab(board_scan(true), &ctx);
    let parts = state.group_parts(Group::Worktrees);
    let folded = parts.more.len();
    assert_eq!(parts.shown.len(), 4);
    assert!(folded > 0);
    let more = SpaceStop::More(Group::Worktrees);
    send(&mut state, Message::Page(PageMessage::Folded(more)), &ctx);
    let unfolded = state.group_parts(Group::Worktrees);
    assert_eq!((unfolded.shown.len(), unfolded.more.len()), (4 + folded, 0));
    assert!(state.group_parts(Group::Safe).more.is_empty());
}

#[test]
fn the_filter_narrows_the_rows_and_escape_clears_it() {
    let ctx = ctx();
    let (mut state, _) = tab(small_scan(), &ctx);
    press(&mut state, "/", &ctx);
    assert_eq!(state.key_mode(), KeyMode::Field);
    let typed = PageMessage::Typed("yarn".to_owned());
    send(&mut state, Message::Page(typed), &ctx);
    let stops = state.stops();
    assert_eq!(stops.iter().filter(|stop| stop.is_row()).count(), 1);
    press(&mut state, "enter esc", &ctx);
    assert_eq!(state.filter(), "");
}

#[test]
fn the_row_menu_opens_from_the_keyboard_and_delete_only_this_asks_about_that_row() {
    let ctx = ctx();
    let (mut state, _) = tab(small_scan(), &ctx);
    send(&mut state, click(CACHE_ROW), &ctx);
    press(&mut state, "menu", &ctx);
    assert_eq!(state.key_mode(), KeyMode::Menu);
    press(&mut state, "down enter", &ctx);
    assert_eq!(state.key_mode(), KeyMode::Question);
    let ask = state.confirm().unwrap();
    assert_eq!(ask.kind, ConfirmKind::One);
    assert_eq!(ask.safe.len(), 1);
    assert_eq!(ask.safe[0].path, path(CACHE_ROW));
}

#[test]
fn show_in_panel_shows_the_folder_under_the_cursor() {
    let ctx = ctx();
    let (mut state, _) = tab(small_scan(), &ctx);
    send(&mut state, click(CACHE_ROW), &ctx);
    let shown = [Action::ShowInPanel(path(CACHE_ROW))];
    assert_eq!(press(&mut state, "cmd+alt+f", &ctx), shown);
    assert_eq!(press(&mut state, "menu enter", &ctx), shown);
}

fn open_downloads(state: &mut State, ctx: &Ctx) {
    send(state, click(&format!("{HOME}/Downloads")), ctx);
    press(state, "enter", ctx);
}

fn downloads() -> DownloadGroups {
    DownloadGroups {
        installed: vec![Matched {
            item: item("Setup.dmg", 3 * GB),
            with: path("/Applications/Setup.app"),
            installed: None,
        }],
        untouched_year: vec![item("notes.pdf", GB)],
        ..DownloadGroups::default()
    }
}

#[test]
fn enter_on_downloads_opens_the_pane_and_only_what_exists_elsewhere_is_chosen() {
    let ctx = ctx();
    let (mut state, _) = tab(small_scan(), &ctx);
    open_downloads(&mut state, &ctx);
    assert!(state.decide().unwrap().is_downloads());
    load_downloads(&mut state, downloads(), &ctx);
    let pane = state.decide().unwrap();
    assert_eq!(pane.chosen_count(), 1);
    let chosen: Vec<_> = pane.chosen_items().into_iter().map(|i| i.path).collect();
    assert_eq!(chosen, [path(&format!("{HOME}/Downloads/Setup.dmg"))]);
}

#[test]
fn the_list_keys_drive_the_pane_while_it_is_open_and_escape_goes_back() {
    let ctx = ctx();
    let (mut state, _) = tab(small_scan(), &ctx);
    open_downloads(&mut state, &ctx);
    load_downloads(&mut state, downloads(), &ctx);
    press(&mut state, "down down", &ctx);
    assert_eq!(
        state
            .decide()
            .unwrap()
            .cursor_item()
            .map(|entry| entry.item.path.clone()),
        Some(path(&format!("{HOME}/Downloads/notes.pdf")))
    );
    press(&mut state, "space", &ctx);
    assert_eq!(state.decide().unwrap().chosen_count(), 2);
    send(&mut state, Message::Ui(Ui::DeleteSafe), &ctx);
    assert!(state.confirm().is_none(), "no delete from the pane");
    press(&mut state, "esc", &ctx);
    assert!(state.decide().is_none());
}

#[test]
fn the_trash_gets_the_chosen_files_and_undo_asks_the_app_to_put_them_back() {
    let mut ctx = ctx();
    let (mut state, _) = tab(small_scan(), &ctx);
    open_downloads(&mut state, &ctx);
    load_downloads(&mut state, downloads(), &ctx);
    let actions = send(&mut state, Message::Ui(Ui::Trash), &ctx);
    let [Action::TrashOwn {
        root,
        items,
        empty_after,
    }] = actions.as_slice()
    else {
        panic!("one TrashOwn action, got {actions:?}");
    };
    assert_eq!(root, &path(&format!("{HOME}/Downloads")));
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].size, 3 * GB);
    assert!(!empty_after);
    assert!(send(&mut state, Message::Ui(Ui::UndoTrash), &ctx).is_empty());
    send(
        &mut state,
        Message::Done(Done::Trashed {
            paths: vec![items[0].path.clone()],
            emptied: false,
        }),
        &ctx,
    );
    let pane = state.decide().unwrap();
    assert_eq!(pane.chosen_count(), 0);
    ctx.can_undo_trash = true;
    assert_eq!(
        send(&mut state, Message::Ui(Ui::UndoTrash), &ctx),
        [Action::UndoTrash]
    );
}

#[test]
fn emptying_the_trash_afterwards_is_only_offered_where_the_trash_can_do_it() {
    let mut ctx = ctx();
    let (mut state, _) = tab(small_scan(), &ctx);
    open_downloads(&mut state, &ctx);
    load_downloads(&mut state, downloads(), &ctx);
    send(&mut state, Message::Ui(Ui::ToggleEmptyTrash), &ctx);
    assert!(!state.decide().unwrap().empty_after());
    ctx.trash_can_purge = true;
    send(&mut state, Message::Ui(Ui::ToggleEmptyTrash), &ctx);
    assert!(state.decide().unwrap().empty_after());
    let actions = send(&mut state, Message::Ui(Ui::Trash), &ctx);
    assert!(matches!(
        actions.as_slice(),
        [Action::TrashOwn {
            empty_after: true,
            ..
        }]
    ));
}

fn message_of(mode: KeyMode, key: &Key, held: Modifiers) -> Option<Message> {
    let is_menu = *key == Key::Named(Named::ContextMenu);
    let app_key = is_menu.then_some(AppKey::ContextMenu);
    space_key(&SpaceKeys::defaults_for(true), mode, key, held, app_key)
}

#[test]
fn every_key_of_the_tab_does_what_the_plan_says() {
    let command = Modifiers::LOGO;
    let shift = Modifiers::SHIFT;
    let none = Modifiers::empty();
    let letter = |text: &str| Key::Character(text.into());
    let in_list = |key: Key, held| message_of(KeyMode::List, &key, held);
    for (key, held, expected) in [
        (Key::Named(Named::Enter), command, Ui::DeleteSafe),
        (
            Key::Named(Named::Enter),
            command | shift,
            Ui::RemoveWorktrees,
        ),
        (letter("r"), command, Ui::Rescan),
        (letter("r"), command | shift, Ui::Retry),
        (
            letter("f"),
            command | Modifiers::ALT,
            Ui::ShowInPanelAtCursor,
        ),
        (Key::Named(Named::F8), none, Ui::DeleteOnlyAtCursor),
    ] {
        assert_eq!(in_list(key, held), Some(Message::Ui(expected)));
    }
    assert_eq!(in_list(Key::Named(Named::F2), none), None);
    let side = |right| PageKey::Side {
        right,
        coarse: false,
    };
    let named = Key::Named;
    for (key, held, expected) in [
        (letter("/"), none, PageKey::Find),
        (letter("f"), Modifiers::COMMAND, PageKey::Find),
        (letter("a"), Modifiers::COMMAND, PageKey::MarkAll),
        (named(Named::ContextMenu), none, PageKey::Menu),
        (named(Named::Space), none, PageKey::Space),
        (named(Named::Enter), none, PageKey::Enter),
        (named(Named::ArrowLeft), none, side(false)),
        (named(Named::ArrowRight), none, side(true)),
        (named(Named::ArrowUp), none, PageKey::Move(Step::Up)),
        (named(Named::ArrowDown), none, PageKey::Move(Step::Down)),
        (named(Named::ArrowDown), shift, PageKey::Extend(Step::Down)),
        (named(Named::PageUp), none, PageKey::Move(Step::PageUp)),
        (named(Named::PageDown), none, PageKey::Move(Step::PageDown)),
        (named(Named::Home), none, PageKey::Move(Step::First)),
        (named(Named::End), none, PageKey::Move(Step::Last)),
    ] {
        let sent = Some(Message::Page(PageMessage::Key(expected)));
        assert_eq!(in_list(key.clone(), held), sent, "{key:?}");
    }
}

#[test]
fn a_question_takes_the_keys_and_the_keys_of_a_delete_answer_it() {
    let asked = |key: &Key, held| message_of(KeyMode::Question, key, held);
    let tab = PageMessage::Key(PageKey::NextStop { back: false });
    let none = Modifiers::empty();
    assert_eq!(
        asked(&Key::Named(Named::Tab), none),
        Some(Message::Page(tab))
    );
    let confirmed = Some(Message::Ui(Ui::Answered(true)));
    let enter = Key::Named(Named::Enter);
    assert_eq!(asked(&enter, Modifiers::LOGO), confirmed);
    assert_eq!(asked(&enter, Modifiers::LOGO | Modifiers::SHIFT), confirmed);
    assert_eq!(asked(&Key::Character("r".into()), Modifiers::LOGO), None);
}

#[test]
fn the_command_list_has_every_action_and_each_answers_with_its_message() {
    let keys = SpaceKeys::defaults_for(true);
    let listed = commands(ncrs_i18n::Language::English, &keys);
    assert!(listed.len() >= 8);
    assert!(listed.iter().all(|(label, _)| !label.is_empty()));
    assert_eq!(message_of_command(0), Some(Message::Ui(Ui::DeleteSafe)));
    assert_eq!(message_of_command(listed.len()), None);
}

#[test]
fn the_simulators_row_cannot_go_to_the_trash_but_the_backups_row_can() {
    let simulators = format!("{HOME}/Library/Developer/CoreSimulator");
    let backups = format!("{HOME}/Backups");
    let place =
        |folder: &str, kind: DecideKind| entry(folder, Group::Decide, EntryKind::Decide(kind), GB);
    let scan = scan_of(
        vec![
            place(&simulators, DecideKind::Simulators),
            place(&backups, DecideKind::Backups),
        ],
        true,
    );
    let app = ctx();
    let (mut state, _) = tab(scan, &app);
    assert!(!row_of(&state, &simulators).can_trash());
    assert!(row_of(&state, &backups).can_trash());

    send(&mut state, click(&simulators), &app);
    press(&mut state, "enter", &app);
    assert!(state.decide().is_none());

    send(&mut state, click(&backups), &app);
    press(&mut state, "enter", &app);
    assert!(state.decide().is_some());
}

#[test]
fn the_side_overview_does_not_open_the_simulators_either() {
    let simulators = format!("{HOME}/Library/Developer/CoreSimulator");
    let backups = format!("{HOME}/Backups");
    let place =
        |folder: &str, kind: DecideKind| entry(folder, Group::Decide, EntryKind::Decide(kind), GB);
    let scan = scan_of(
        vec![
            place(&simulators, DecideKind::Simulators),
            place(&backups, DecideKind::Backups),
        ],
        true,
    );
    let app = ctx();
    let (mut state, _) = tab(scan, &app);
    send(&mut state, click(&backups), &app);
    press(&mut state, "enter", &app);
    send(
        &mut state,
        Message::Side(PageMessage::Pressed(path(&simulators))),
        &app,
    );
    assert_eq!(state.decide().unwrap().folder(), path(&backups));
}

#[test]
fn a_second_trash_press_waits_for_the_answer_of_the_first() {
    let ctx = ctx();
    let (mut state, _) = tab(small_scan(), &ctx);
    open_downloads(&mut state, &ctx);
    load_downloads(&mut state, downloads(), &ctx);
    let first = send(&mut state, Message::Ui(Ui::Trash), &ctx);
    assert_eq!(first.len(), 1);
    assert!(send(&mut state, Message::Ui(Ui::Trash), &ctx).is_empty());
    send(
        &mut state,
        Message::Done(Done::Trashed {
            paths: Vec::new(),
            emptied: false,
        }),
        &ctx,
    );
    assert!(!state.decide().unwrap().is_trashing());
}

#[test]
fn a_second_run_records_the_free_space_of_the_newer_measure_as_before() {
    let ctx = ctx();
    let (mut state, _) = tab(small_scan(), &ctx);
    finished_run(&mut state, &ctx);
    let newer = scan_with_free(118 * GB);
    let run = state.scan_run();
    send(
        &mut state,
        Message::Done(Done::Scanned {
            run,
            scan: Some(newer),
        }),
        &ctx,
    );
    send(&mut state, Message::Ui(Ui::Retry), &ctx);
    send(&mut state, Message::Ui(Ui::Answered(true)), &ctx);
    assert_eq!(state.running().unwrap().free_before, 118 * GB);
}

fn scan_with_free(free: u64) -> Arc<ncrs_space::Scan> {
    let mut scan = (*small_scan()).clone();
    scan.volume.available = free;
    Arc::new(scan)
}

#[test]
fn open_decide_waits_for_the_measure_and_then_opens_the_downloads() {
    let ctx = ctx();
    let (mut state, _task) = ncrs_space_view::open(&ctx);
    send(
        &mut state,
        Message::Ui(Ui::OpenDecide(DecideTarget::Downloads)),
        &ctx,
    );
    assert!(state.decide().is_none());
    let run = state.scan_run();
    send(
        &mut state,
        Message::Done(Done::Scanned {
            run,
            scan: Some(small_scan()),
        }),
        &ctx,
    );
    assert_eq!(
        state.decide().unwrap().folder(),
        path(&format!("{HOME}/Downloads"))
    );
}

#[test]
fn open_decide_settles_the_result_banner_and_opens_the_pane() {
    let ctx = ctx();
    let (mut state, _) = tab(small_scan(), &ctx);
    finished_run(&mut state, &ctx);
    let run = state.scan_run();
    send(
        &mut state,
        Message::Done(Done::Scanned {
            run,
            scan: Some(small_scan()),
        }),
        &ctx,
    );
    assert!(state.result().is_some());
    send(
        &mut state,
        Message::Ui(Ui::OpenDecide(DecideTarget::Downloads)),
        &ctx,
    );
    assert!(state.result().is_none());
    assert!(state.decide().is_some());
}

#[test]
fn undo_follows_what_the_app_can_bring_back_not_the_pane() {
    let mut ctx = ctx();
    let (mut state, _) = tab(small_scan(), &ctx);
    open_downloads(&mut state, &ctx);
    load_downloads(&mut state, downloads(), &ctx);
    assert!(send(&mut state, Message::Ui(Ui::UndoTrash), &ctx).is_empty());
    ctx.can_undo_trash = true;
    assert_eq!(
        send(&mut state, Message::Ui(Ui::UndoTrash), &ctx),
        [Action::UndoTrash]
    );
    press(&mut state, "esc", &ctx);
    open_downloads(&mut state, &ctx);
    assert_eq!(
        send(&mut state, Message::Ui(Ui::UndoTrash), &ctx),
        [Action::UndoTrash],
        "a reopened pane still offers the undo"
    );
}

#[test]
fn the_decide_footer_counts_the_groups_that_have_something_chosen() {
    let ctx = ctx();
    let (mut state, _) = tab(small_scan(), &ctx);
    open_downloads(&mut state, &ctx);
    load_downloads(&mut state, downloads(), &ctx);
    let pane = state.decide().unwrap();
    assert!(pane.groups().len() >= 2);
    assert_eq!(pane.groups_chosen(), 1);
}

#[test]
fn files_the_trash_still_holds_are_not_reported_as_freed() {
    let mut ctx = ctx();
    ctx.trash_can_purge = true;
    let (mut state, _) = tab(small_scan(), &ctx);
    open_downloads(&mut state, &ctx);
    load_downloads(&mut state, downloads(), &ctx);
    send(&mut state, Message::Ui(Ui::ToggleEmptyTrash), &ctx);
    send(&mut state, Message::Ui(Ui::Trash), &ctx);

    send(
        &mut state,
        Message::Done(Done::Trashed {
            paths: Vec::new(),
            emptied: false,
        }),
        &ctx,
    );

    assert!(matches!(
        state.decide().unwrap().notice(),
        Some(DecideNotice::Trashed { emptied: false, .. })
    ));
}

//! The Platz tab with the keyboard only: real key presses, one after the other.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod common;

use iced::Size;
use ncrs_space::decide::DownloadGroups;
use ncrs_space::Group;
use ncrs_space_view::{
    tab_stops, Action, Ctx, DecideArea, DecideGroupKind, DecideKey, DecideTarget, Done, Message,
    SpaceStop, Split, State, Ui,
};
use ncrs_ui_kit::confirm::ConfirmFocus;
use ncrs_ui_kit::page::keys::KeyMode;
use ncrs_ui_kit::page::list_page::PageMessage;

use common::{
    board_scan, click, ctx, done, finish, item, load_downloads, path, press, row, row_of, send,
    small_scan, tab, CARGO, GB, GRADLE, HOME, MOVIES, YARN,
};

fn small_tab(app: &Ctx) -> State {
    tab(small_scan(), app).0
}

fn is_ticked(state: &State, folder: &str) -> bool {
    state.is_ticked(&row_of(state, folder))
}

/// The stop under the cursor.
fn cursor(state: &State) -> SpaceStop {
    let stops = state.stops();
    let stop = state.page.list().cursor(&stops).unwrap();
    stop.key.clone()
}

/// The items `a`, `b` and `c`, none of them chosen from the start.
fn three_downloads() -> DownloadGroups {
    DownloadGroups {
        untouched_year: ["a.pdf", "b.pdf", "c.pdf"]
            .map(|name| item(name, GB))
            .to_vec(),
        ..DownloadGroups::default()
    }
}

/// The decide pane on the downloads, its list with the keys.
fn decide_tab(app: &Ctx) -> State {
    let mut state = small_tab(app);
    send(&mut state, click(&format!("{HOME}/Downloads")), app);
    press(&mut state, "enter", app);
    load_downloads(&mut state, three_downloads(), app);
    state
}

fn pane_cursor(state: &State) -> DecideKey {
    state.decide().unwrap().cursor().unwrap()
}

fn pane_item(name: &str) -> DecideKey {
    DecideKey::Item(item(name, GB).path)
}

/// A run over the two safe folders that deleted the first one.
fn result_of_one_deleted(app: &Ctx) -> State {
    let mut state = small_tab(app);
    send(&mut state, click(GRADLE), app);
    press(&mut state, "cmd+enter cmd+enter", app);
    finish(&mut state, vec![done(CARGO, 40 * GB)], 80 * GB);
    assert!(state.result().is_some(), "the run shows no result");
    state
}

#[test]
fn shift_and_an_arrow_tick_rows_and_pass_the_one_in_use() {
    let app = ctx();
    let mut state = small_tab(&app);
    send(&mut state, click(CARGO), &app);
    press(&mut state, "space down space up", &app);
    assert!(!is_ticked(&state, CARGO) && !is_ticked(&state, YARN));
    press(&mut state, "shift+down", &app);
    assert!(is_ticked(&state, CARGO) && is_ticked(&state, YARN));
    press(&mut state, "shift+end", &app);
    assert_eq!(cursor(&state), row(GRADLE));
    assert!(!is_ticked(&state, GRADLE));
}

#[test]
fn mark_all_leaves_what_a_program_holds_and_the_users_own_files() {
    let app = ctx();
    let mut state = small_tab(&app);
    send(&mut state, click(CARGO), &app);
    press(&mut state, "space cmd+a", &app);
    assert!(is_ticked(&state, CARGO));
    assert!(!is_ticked(&state, GRADLE));

    let mut after_run = result_of_one_deleted(&app);
    press(&mut after_run, "cmd+a", &app);
    assert!(after_run.can_tick(&row_of(&after_run, MOVIES)));
    assert!(!is_ticked(&after_run, MOVIES) && !is_ticked(&after_run, GRADLE));
}

#[test]
fn an_unticked_row_is_still_unticked_after_a_new_measure() {
    let app = ctx();
    let mut state = small_tab(&app);
    send(&mut state, click(YARN), &app);
    press(&mut state, "space cmd+r", &app);
    let run = state.scan_run();
    let scan = small_scan();
    // The other rows come first: the row is away for a while.
    for entry in scan.entries.iter().filter(|e| e.path != path(YARN)) {
        send(
            &mut state,
            Message::Done(Done::ScanFound {
                run,
                entry: Box::new(entry.clone()),
            }),
            &app,
        );
    }
    assert!(state.row_by_path(&path(YARN)).is_none());
    send(
        &mut state,
        Message::Done(Done::Scanned {
            run,
            scan: Some(scan),
        }),
        &app,
    );
    assert!(!is_ticked(&state, YARN));
    assert!(is_ticked(&state, CARGO));
}

#[test]
fn the_cursor_keeps_its_place_after_a_trash_a_reload_and_a_closed_result() {
    let app = ctx();
    let mut state = decide_tab(&app);
    press(&mut state, "end", &app);
    let trashed = Done::Trashed {
        paths: vec![item("a.pdf", GB).path],
        emptied: false,
    };
    send(&mut state, Message::Done(trashed), &app);
    assert_eq!(pane_cursor(&state), pane_item("c.pdf"));
    load_downloads(&mut state, three_downloads(), &app);
    assert_eq!(pane_cursor(&state), pane_item("c.pdf"));

    let mut after_run = result_of_one_deleted(&app);
    assert_eq!(cursor(&after_run), row(GRADLE));
    press(&mut after_run, "esc", &app);
    assert!(after_run.result().is_none());
    assert_eq!(cursor(&after_run), row(GRADLE));
}

#[test]
fn the_filter_opens_by_key_the_list_moves_under_it_and_enter_only_goes_back() {
    let app = ctx();
    for key in ["/", "cmd+f"] {
        let mut state = small_tab(&app);
        let size = Size::new(1200.0, 900.0);
        send(&mut state, Message::Page(PageMessage::Sized(size)), &app);
        press(&mut state, key, &app);
        assert_eq!(state.key_mode(), KeyMode::Field, "{key}");
        press(&mut state, "pagedown", &app);
        assert_eq!(cursor(&state), row(GRADLE));
        assert_eq!(state.key_mode(), KeyMode::Field);

        let typed = PageMessage::Typed("downloads".to_owned());
        send(&mut state, Message::Page(typed), &app);
        assert_eq!(press(&mut state, "enter", &app), []);
        assert_eq!(state.key_mode(), KeyMode::List);
        assert!(state.decide().is_none(), "Enter opened the row");
    }
}

#[test]
fn the_menu_key_opens_and_closes_the_menu_and_home_and_end_work_in_it() {
    let app = ctx();
    let mut state = small_tab(&app);
    send(&mut state, click(YARN), &app);
    press(&mut state, "menu", &app);
    assert_eq!(state.key_mode(), KeyMode::Menu);
    press(&mut state, "menu", &app);
    assert_eq!(state.key_mode(), KeyMode::List);

    let shown = press(&mut state, "menu end home enter", &app);
    assert_eq!(shown, [Action::ShowInPanel(path(YARN))]);
    press(&mut state, "menu end enter", &app);
    let ask = state.confirm().unwrap();
    assert_eq!(ask.safe[0].path, path(YARN));
}

#[test]
fn an_entry_of_a_menu_whose_row_is_gone_does_nothing() {
    let app = ctx();
    let mut state = small_tab(&app);
    send(&mut state, click(YARN), &app);
    press(&mut state, "menu", &app);
    // A new measure is on its way: the list is empty, the menu still up.
    send(&mut state, Message::Ui(Ui::Rescan), &app);
    assert_eq!(state.key_mode(), KeyMode::Menu);
    assert_eq!(press(&mut state, "enter", &app), []);
    assert!(state.confirm().is_none());
}

#[test]
fn behind_the_rules_no_key_changes_the_list() {
    let app = ctx();
    let mut state = small_tab(&app);
    send(&mut state, click(CARGO), &app);
    press(&mut state, "space", &app);
    send(&mut state, Message::Ui(Ui::ShowRules), &app);
    let ticked = state.chosen_count();
    let actions = press(&mut state, "space cmd+a cmd+enter f8", &app);
    assert_eq!(actions, []);
    assert_eq!(state.chosen_count(), ticked);
    assert!(state.confirm().is_none());
    assert_eq!(cursor(&state), row(CARGO));
}

#[test]
fn the_decide_pane_never_asks_about_a_final_delete() {
    let app = ctx();
    let mut state = decide_tab(&app);
    press(&mut state, "cmd+enter", &app);
    assert!(state.confirm().is_none());
    press(&mut state, "cmd+shift+enter", &app);
    assert!(state.confirm().is_none());
    assert!(state.running().is_none());
}

#[test]
fn the_decide_pane_has_no_filter_and_its_own_menu_and_folds_by_arrow() {
    let app = ctx();
    let mut state = decide_tab(&app);
    press(&mut state, "/", &app);
    assert_eq!(state.key_mode(), KeyMode::List);
    press(&mut state, "home down down", &app);
    assert_eq!(pane_cursor(&state), pane_item("b.pdf"));

    press(&mut state, "menu", &app);
    assert_eq!(state.key_mode(), KeyMode::Menu);
    let shown = press(&mut state, "enter", &app);
    assert_eq!(shown, [Action::ShowInPanel(item("b.pdf", GB).path)]);

    let head = DecideKey::Head(DecideGroupKind::UntouchedYear);
    press(&mut state, "home left", &app);
    assert!(!state.decide().unwrap().is_open(&head));
    press(&mut state, "right", &app);
    assert!(state.decide().unwrap().is_open(&head));
}

#[test]
fn a_press_and_a_double_click_tick_an_item_once() {
    let app = ctx();
    let mut state = decide_tab(&app);
    let item = pane_item("b.pdf");
    let pressed = PageMessage::Pressed(item.clone());
    send(&mut state, Message::Pane(pressed.clone()), &app);
    send(&mut state, Message::Pane(pressed), &app);
    send(&mut state, Message::Pane(PageMessage::Opened(item)), &app);
    assert_eq!(state.decide().unwrap().chosen_count(), 1);
}

#[test]
fn the_merged_worktrees_are_one_stop_beside_the_decide_pane() {
    let app = ctx();
    let (mut state, _) = tab(board_scan(true), &app);
    send(&mut state, click(&format!("{HOME}/Downloads")), &app);
    press(&mut state, "enter tab tab home", &app);
    let worktrees: Vec<_> = state.group_rows(Group::Worktrees).cloned().collect();
    assert!(worktrees.len() > 1);
    let mut passed = Vec::new();
    for _ in 0..state.rows().len() {
        let at = state.decide().unwrap().side.list().key().cloned();
        if worktrees.iter().any(|row| Some(&row.path) == at.as_ref()) && !passed.contains(&at) {
            passed.push(at);
        }
        press(&mut state, "down", &app);
    }
    assert_eq!(passed.len(), 1);
}

#[test]
fn tab_and_shift_tab_run_through_every_stop_of_a_result_both_ways() {
    let app = ctx();
    let mut state = result_of_one_deleted(&app);
    let here = |shown: &State| {
        let stops = tab_stops(shown);
        let bar = shown.focus.bar(&stops).map(|(split, ..)| split);
        (shown.focus.has_keys(DecideArea::List, &stops), bar)
    };
    let list = (true, None);
    let detail = (false, Some(Split::Detail));
    let log = (false, Some(Split::Log));
    assert_eq!(here(&state), list);
    for (key, expected) in [
        ("tab", detail),
        ("tab", log),
        ("tab", list),
        ("shift+tab", log),
        ("shift+tab", detail),
        ("shift+tab", list),
    ] {
        press(&mut state, key, &app);
        assert_eq!(here(&state), expected, "{key}");
    }
}

#[test]
fn a_question_starts_on_cancel_and_is_answered_by_key() {
    let app = ctx();
    let mut state = small_tab(&app);
    let focus = |shown: &State| shown.confirm().unwrap().focus.focus();
    press(&mut state, "cmd+enter", &app);
    assert_eq!(focus(&state), ConfirmFocus::Cancel);
    press(&mut state, "enter", &app);
    assert!(state.confirm().is_none() && state.running().is_none());

    press(&mut state, "cmd+enter shift+tab", &app);
    assert_eq!(focus(&state), ConfirmFocus::Confirm);
    press(&mut state, "shift+tab", &app);
    assert_eq!(focus(&state), ConfirmFocus::Cancel);
    let with_worktrees = state.confirm().unwrap().with_worktrees;
    press(&mut state, "space", &app);
    assert_eq!(state.confirm().unwrap().with_worktrees, !with_worktrees);
    press(&mut state, "cmd+enter", &app);
    assert!(state.confirm().is_none() && state.running().is_some());
}

#[test]
fn beside_the_worktrees_space_leaves_delete_anyway_off_and_a_click_sets_only_its_own_box() {
    let app = ctx();
    let mut state = small_tab(&app);
    send(
        &mut state,
        Message::Page(PageMessage::Ticked(SpaceStop::Head(Group::InUse))),
        &app,
    );
    press(&mut state, "cmd+enter", &app);
    let boxes = |shown: &State| {
        let ask = shown.confirm().unwrap();
        (ask.with_worktrees, ask.with_in_use)
    };
    let (worktrees_before, _) = boxes(&state);
    press(&mut state, "space", &app);
    assert_eq!(boxes(&state), (!worktrees_before, false));
    press(&mut state, "space", &app);
    assert_eq!(boxes(&state), (worktrees_before, false));

    let (worktrees, in_use) = boxes(&state);
    for expected in [!worktrees, worktrees] {
        send(
            &mut state,
            Message::Ui(Ui::ConfirmWithWorktreesToggled),
            &app,
        );
        assert_eq!(boxes(&state), (expected, in_use));
    }
}

#[test]
fn alone_in_the_question_delete_anyway_is_set_by_space() {
    let mut app = ctx();
    app.store_build = true;
    let mut state = small_tab(&app);
    let head = SpaceStop::Head(Group::InUse);
    send(&mut state, Message::Page(PageMessage::Ticked(head)), &app);
    press(&mut state, "cmd+enter", &app);
    assert!(!state.confirm().unwrap().with_in_use);
    press(&mut state, "space", &app);
    assert!(state.confirm().unwrap().with_in_use);
}

#[test]
fn during_a_run_no_key_ticks_anything() {
    let app = ctx();
    let mut state = small_tab(&app);
    send(&mut state, click(CARGO), &app);
    press(&mut state, "space cmd+enter cmd+enter", &app);
    assert!(state.running().is_some());
    press(&mut state, "space cmd+a shift+down", &app);
    assert!(!is_ticked(&state, CARGO));
    send(&mut state, click(GRADLE), &app);
    press(&mut state, "space", &app);
    assert!(!is_ticked(&state, GRADLE));
}

#[test]
fn the_more_line_opens_by_key_and_the_cursor_goes_to_the_first_new_row() {
    let app = ctx();
    for key in ["right", "enter", "space"] {
        let (mut state, _) = tab(board_scan(true), &app);
        let first_new = state.group_parts(Group::Worktrees).more[0].path.clone();
        let more = SpaceStop::More(Group::Worktrees);
        press(&mut state, "home", &app);
        for _ in 0..state.stops().len() {
            if cursor(&state) == more {
                break;
            }
            press(&mut state, "down", &app);
        }
        assert_eq!(cursor(&state), more);
        press(&mut state, key, &app);
        assert_eq!(cursor(&state), SpaceStop::Row(first_new), "{key}");
    }
}

#[test]
fn a_folder_asked_for_during_the_measure_does_not_open_over_what_the_user_does_now() {
    let app = ctx();
    let begun: [(&str, KeyMode); 3] = [
        ("cmd+enter", KeyMode::Question),
        ("/", KeyMode::Field),
        ("menu", KeyMode::Menu),
    ];
    for (key, mode) in begun {
        let measured = Ctx {
            last_scan: Some(small_scan()),
            ..app.clone()
        };
        let (mut state, _task) = ncrs_space_view::open(&measured);
        let downloads = Ui::OpenDecide(DecideTarget::Downloads);
        send(&mut state, Message::Ui(downloads), &measured);
        send(&mut state, click(CARGO), &measured);
        press(&mut state, key, &measured);
        assert_eq!(state.key_mode(), mode, "{key}");
        let run = state.scan_run();
        let scan = Some(small_scan());
        send(
            &mut state,
            Message::Done(Done::Scanned { run, scan }),
            &measured,
        );
        assert!(state.decide().is_none(), "{key}");
        assert_eq!(state.key_mode(), mode, "{key}");
    }
}

#[test]
fn what_a_run_deleted_is_not_offered_again() {
    let app = ctx();
    let mut state = result_of_one_deleted(&app);
    send(&mut state, click(CARGO), &app);
    press(&mut state, "f8", &app);
    assert!(state.confirm().is_none());
    // The entry to delete rests, so End stays on the other one.
    let shown = press(&mut state, "menu end enter", &app);
    assert_eq!(shown, [Action::ShowInPanel(path(CARGO))]);
}

#[test]
fn space_ticks_no_worktree_a_result_only_reports() {
    let app = ctx();
    let mut state = result_of_one_deleted(&app);
    let ticked = state.ticked_count(Group::Worktrees);
    let head = PageMessage::Ticked(SpaceStop::Head(Group::Worktrees));
    send(&mut state, Message::Page(head), &app);
    assert_eq!(state.ticked_count(Group::Worktrees), ticked);
}

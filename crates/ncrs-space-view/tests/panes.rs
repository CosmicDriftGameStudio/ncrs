//! The bars of the Platz tab: how far they go, the reset, the saved size in a small window and
//! the keys.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod common;

use iced::{Point, Size};
use ncrs_space_view::{
    pane_size, tab_stops, Action, Ctx, DecideArea, Message, SavedPanes, Split, State, Ui,
};
use ncrs_ui_kit::splitter::{Resized, SplitMessage};
use ncrs_ui_kit::theme::size;

use common::{board_scan, click, ctx, press, result_tab, send, tab, HOME};

const WIDE: Size = Size::new(1740.0, 1130.0);

fn decide_tab(app: &Ctx) -> State {
    let (mut state, _) = tab(board_scan(true), app);
    send(&mut state, click(&format!("{HOME}/Downloads")), app);
    press(&mut state, "enter", app);
    assert!(state.decide().is_some(), "Enter opens the decide pane");
    state
}

fn bar_in_focus(state: &State) -> Option<Split> {
    let bar = state.focus.bar(&tab_stops(state));
    bar.map(|(split, ..)| split)
}

/// Whether one of the two lists of the decide pane has the keys.
fn a_list_has_the_keys(state: &State) -> bool {
    let stops = tab_stops(state);
    [DecideArea::Side, DecideArea::List]
        .into_iter()
        .any(|area| state.focus.has_keys(area, &stops))
}

fn drag_to(state: &mut State, split: Split, from: Point, to: Point, app: &Ctx) -> Vec<Action> {
    send(state, Message::Split(SplitMessage::Pressed(split)), app);
    send(state, Message::Split(SplitMessage::Moved(from)), app);
    send(state, Message::Split(SplitMessage::Moved(to)), app);
    send(state, Message::Split(SplitMessage::Released), app)
}

fn resized(split: Split, pixels: Option<u16>) -> Action {
    Action::PaneResized(Resized {
        id: split,
        size: pixels,
    })
}

fn shown(state: &State, app: &Ctx, split: Split) -> f32 {
    pane_size(state, app.window, app.panes, split)
}

#[test]
fn the_hermes_pane_of_a_result_is_dragged_to_where_the_list_keeps_its_minimum() {
    let app = ctx();
    let mut state = result_tab(&app);
    assert_eq!(shown(&state, &app, Split::Detail), size::DETAIL_PANE);
    let actions = drag_to(
        &mut state,
        Split::Detail,
        Point::new(1200.0, 400.0),
        Point::new(-4000.0, 400.0),
        &app,
    );
    let widest = (WIDE.width - size::SPLITTER - size::MIDDLE_MIN_COLUMNS).round() as u16;
    assert_eq!(actions, vec![resized(Split::Detail, Some(widest))]);
}

#[test]
fn the_log_is_dragged_taller_than_192_and_down_to_96() {
    let mut app = ctx();
    let mut state = result_tab(&app);
    assert_eq!(shown(&state, &app, Split::Log), size::LOG_PANEL_HEIGHT);
    let taller = drag_to(
        &mut state,
        Split::Log,
        Point::new(600.0, 800.0),
        Point::new(600.0, 300.0),
        &app,
    );
    let Some(Action::PaneResized(Resized {
        size: Some(pixels), ..
    })) = taller.first().cloned()
    else {
        panic!("the log did not change its size: {taller:?}");
    };
    assert!(f32::from(pixels) > size::LOG_PANEL_HEIGHT);
    // What the list keeps above it: never less than its minimum height.
    app.panes.log = Some(pixels);
    let list_left = WIDE.height - shown(&state, &app, Split::Log) - 250.0;
    assert!(list_left >= size::MIDDLE_MIN_ROWS);
    let smaller = drag_to(
        &mut state,
        Split::Log,
        Point::new(600.0, 300.0),
        Point::new(600.0, 5000.0),
        &app,
    );
    assert_eq!(smaller, vec![resized(Split::Log, Some(96))]);
}

#[test]
fn both_side_panes_dragged_wide_leave_the_list_its_minimum() {
    let mut app = ctx();
    let state = decide_tab(&app);
    app.panes = SavedPanes {
        side: Some(1500),
        detail: Some(1500),
        log: None,
    };
    let side = shown(&state, &app, Split::Side);
    let detail = shown(&state, &app, Split::Detail);
    assert!(side >= 200.0 && detail >= 280.0);
    assert!(side + detail + 2.0 * size::SPLITTER + size::MIDDLE_MIN_COLUMNS <= WIDE.width);
}

#[test]
fn a_double_click_sets_a_dragged_bar_back_and_a_bar_at_standard_has_nothing_to_save() {
    let mut app = ctx();
    let mut state = decide_tab(&app);
    assert!(send(
        &mut state,
        Message::Split(SplitMessage::Reset(Split::Side)),
        &app
    )
    .is_empty());
    app.panes.side = Some(420);
    assert_eq!(
        send(
            &mut state,
            Message::Split(SplitMessage::Reset(Split::Side)),
            &app
        ),
        vec![resized(Split::Side, None)]
    );
}

#[test]
fn a_small_window_clamps_the_shown_size_and_keeps_the_saved_one() {
    let mut app = ctx();
    let state = decide_tab(&app);
    app.panes.detail = Some(600);
    assert_eq!(shown(&state, &app, Split::Detail), 600.0);
    let wide_saved = app.panes;
    app.window = Size::new(900.0, 700.0);
    let clamped = shown(&state, &app, Split::Detail);
    assert!((280.0..600.0).contains(&clamped), "{clamped}");
    assert_eq!(app.panes, wide_saved);
    app.window = WIDE;
    assert_eq!(shown(&state, &app, Split::Detail), 600.0);
}

#[test]
fn a_small_window_clamps_the_shown_log_and_keeps_the_saved_one() {
    let mut app = ctx();
    let state = result_tab(&app);
    app.panes.log = Some(700);
    assert_eq!(shown(&state, &app, Split::Log), 700.0);
    let tall_saved = app.panes;
    app.window = Size::new(WIDE.width, 560.0);
    let clamped = shown(&state, &app, Split::Log);
    assert!((96.0..700.0).contains(&clamped), "{clamped}");
    assert_eq!(app.panes, tall_saved);
    app.window = WIDE;
    assert_eq!(shown(&state, &app, Split::Log), 700.0);
}

#[test]
fn tab_walks_the_areas_of_the_decide_pane_and_the_bars_between_them() {
    let app = ctx();
    let mut state = decide_tab(&app);
    // The pane opens in its list; the stops lie on the page from left to right.
    let here = |shown: &State| {
        let stops = tab_stops(shown);
        let area = [DecideArea::Side, DecideArea::List]
            .into_iter()
            .find(|area| shown.focus.has_keys(*area, &stops));
        (area, bar_in_focus(shown))
    };
    let list = (Some(DecideArea::List), None);
    let side = (Some(DecideArea::Side), None);
    let detail_bar = (None, Some(Split::Detail));
    let side_bar = (None, Some(Split::Side));
    assert_eq!(here(&state), list);
    for (key, expected) in [
        ("tab", detail_bar),
        ("tab", side),
        ("tab", side_bar),
        ("tab", list),
        ("shift+tab", side_bar),
        ("shift+tab", side),
        ("shift+tab", detail_bar),
        ("shift+tab", list),
    ] {
        press(&mut state, key, &app);
        assert_eq!(here(&state), expected, "{key}");
    }
}

#[test]
fn while_a_bar_has_the_keys_no_list_has_them() {
    let app = ctx();
    let mut state = decide_tab(&app);
    assert!(a_list_has_the_keys(&state));
    press(&mut state, "tab", &app);
    assert_eq!(bar_in_focus(&state), Some(Split::Detail));
    assert!(!a_list_has_the_keys(&state));
    press(&mut state, "shift+tab", &app);
    assert_eq!(bar_in_focus(&state), None);
    assert!(a_list_has_the_keys(&state));
}

#[test]
fn arrows_move_a_bar_that_has_the_keys_home_resets_it_and_escape_leaves_it() {
    let mut app = ctx();
    let mut state = result_tab(&app);
    press(&mut state, "tab", &app);
    assert_eq!(bar_in_focus(&state), Some(Split::Detail));
    // The detail pane lies behind its bar: the arrow away from it, to the left, makes it larger.
    assert_eq!(
        press(&mut state, "left", &app),
        vec![resized(Split::Detail, Some(466))]
    );
    app.panes.detail = Some(466);
    assert_eq!(
        press(&mut state, "shift+right", &app),
        vec![resized(Split::Detail, Some(402))]
    );
    assert_eq!(
        press(&mut state, "home", &app),
        vec![resized(Split::Detail, None)]
    );
    // A key of the list does nothing to the hidden cursor while a bar has the keys.
    let cursor = state.page.list().key().cloned();
    press(&mut state, "down", &app);
    assert_eq!(state.page.list().key().cloned(), cursor);
    press(&mut state, "esc", &app);
    assert_eq!(bar_in_focus(&state), None);
}

#[test]
fn the_log_bar_is_moved_with_the_up_and_down_arrows() {
    let app = ctx();
    let mut state = result_tab(&app);
    press(&mut state, "tab", &app);
    press(&mut state, "tab", &app);
    assert_eq!(bar_in_focus(&state), Some(Split::Log));
    assert_eq!(
        press(&mut state, "up", &app),
        vec![resized(Split::Log, Some(208))]
    );
    // A folded log has no bar: it is no stop any more.
    send(&mut state, Message::Ui(Ui::LogToggled), &app);
    assert_eq!(bar_in_focus(&state), None);
}

#[test]
fn a_click_on_a_button_of_the_page_takes_the_keys_from_the_bar() {
    let app = ctx();
    let mut state = decide_tab(&app);
    press(&mut state, "shift+tab", &app);
    assert_eq!(bar_in_focus(&state), Some(Split::Side));
    send(&mut state, Message::Ui(Ui::ToggleEmptyTrash), &app);
    assert_eq!(bar_in_focus(&state), None);
    assert_eq!(press(&mut state, "right", &app), vec![]);
}

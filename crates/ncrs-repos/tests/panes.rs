//! The bars left of the clean-up pane and above the log: drag, reset, keys.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod common;

use common::{fixture, read, summary, Fixture};
use iced::Point;
use ncrs_git::askpass::{AskRequest, PromptKind};
use ncrs_repos::{Action, BulkAction, CleanupMessage, Message, Split};
use ncrs_ui_kit::splitter::{Resized, SplitMessage};

const NAMES: [&str; 3] = ["alpha", "bravo", "charlie"];

fn with_cleanup() -> Fixture {
    let mut fixture = fixture(&NAMES, 2);
    fixture.send(Message::Cleanup(CleanupMessage::Open));
    fixture
}

fn with_run() -> Fixture {
    let mut fixture = fixture(&NAMES, 2);
    for name in NAMES {
        fixture.reading(name, read(summary(2, 0, 0)));
    }
    fixture.send(Message::Bulk(BulkAction::Fetch));
    fixture
}

fn drag(fixture: &mut Fixture, split: Split, from: Point, to: Point) -> Vec<Action> {
    fixture.send(Message::PaneSplit(SplitMessage::Pressed(split)));
    fixture.send(Message::PaneSplit(SplitMessage::Moved(from)));
    fixture.send(Message::PaneSplit(SplitMessage::Moved(to)));
    fixture.send(Message::PaneSplit(SplitMessage::Released))
}

fn resized(actions: Vec<Action>) -> Resized<Split> {
    match actions.into_iter().next() {
        Some(Action::PaneResized(resized)) => resized,
        other => panic!("no size reported: {other:?}"),
    }
}

#[test]
fn the_cleanup_pane_widens_until_the_list_keeps_its_least_width() {
    let mut fixture = with_cleanup();
    let reported = resized(drag(
        &mut fixture,
        Split::Cleanup,
        Point::new(1000.0, 400.0),
        Point::new(-5000.0, 400.0),
    ));
    // 1740 wide window, the bar, and the 642 the list keeps: 48 margins, tick, star and buttons
    // (214), then name 150, branch 140 and standing 90.
    assert_eq!(reported.size, Some(1740 - 9 - 642));
}

#[test]
fn the_cleanup_pane_does_not_get_narrower_than_its_least_width() {
    let mut fixture = with_cleanup();
    let reported = resized(drag(
        &mut fixture,
        Split::Cleanup,
        Point::new(1000.0, 400.0),
        Point::new(9000.0, 400.0),
    ));
    assert_eq!(reported.size, Some(360));
}

#[test]
fn a_double_click_on_the_cleanup_bar_forgets_the_size() {
    let mut fixture = with_cleanup();
    fixture.ctx.panes.cleanup = Some(700);
    let reported = resized(fixture.send(Message::PaneSplit(SplitMessage::Reset(Split::Cleanup))));
    assert_eq!(reported.size, None);
}

#[test]
fn a_saved_size_stays_when_the_window_is_too_small_and_nothing_was_dragged() {
    let mut fixture = with_cleanup();
    fixture.ctx.panes.cleanup = Some(1200);
    fixture.ctx.window_width = 900.0;
    fixture.send(Message::PaneSplit(SplitMessage::Pressed(Split::Cleanup)));
    let released = fixture.send(Message::PaneSplit(SplitMessage::Released));
    assert!(released.is_empty());
    assert_eq!(fixture.ctx.panes.cleanup, Some(1200));
}

#[test]
fn the_log_grows_upwards_and_leaves_the_list_its_height() {
    let mut fixture = with_run();
    let reported = resized(drag(
        &mut fixture,
        Split::Log,
        Point::new(400.0, 1000.0),
        Point::new(400.0, -5000.0),
    ));
    let size = reported.size.unwrap();
    assert!(size > 32 && size < 1130 - 120, "the list keeps 120: {size}");
}

#[test]
fn the_log_is_never_lower_than_its_line() {
    let mut fixture = with_run();
    let actions = drag(
        &mut fixture,
        Split::Log,
        Point::new(400.0, 1000.0),
        Point::new(400.0, 9000.0),
    );
    assert!(actions.is_empty(), "already at its least: {actions:?}");
}

#[test]
fn tab_reaches_the_bar_and_the_arrows_move_it() {
    let mut fixture = with_cleanup();
    fixture.send(Message::SwitchFocus);
    fixture.send(Message::SwitchFocus);
    assert_eq!(fixture.state.bar, Some(Split::Cleanup));
    let reported = resized(fixture.send(Message::Left));
    assert_eq!(reported.size, Some(576));
    fixture.ctx.panes.cleanup = reported.size;
    let reset = resized(fixture.send(Message::First));
    assert_eq!(reset.size, None);
    fixture.send(Message::Escape);
    assert_eq!(fixture.state.bar, None);
}

#[test]
fn shift_left_on_the_bar_takes_the_coarse_step() {
    let mut fixture = with_cleanup();
    fixture.send(Message::SwitchFocus);
    fixture.send(Message::SwitchFocus);
    let reported = resized(fixture.send(Message::ExtendLeft));
    assert_eq!(reported.size, Some(624));
}

fn ask_login(fixture: &mut Fixture) {
    fixture.send(Message::CredentialAsked(AskRequest {
        id: 1,
        job: fixture.state.job,
        prompt: "Username for 'https://example.invalid': ".to_owned(),
        kind: PromptKind::Text,
    }));
}

#[test]
fn escape_closes_the_login_dialog_before_a_bar_with_the_keys_reacts() {
    let mut fixture = with_run();
    fixture.state.bar = Some(Split::Log);
    ask_login(&mut fixture);
    fixture.send(Message::Escape);
    assert!(fixture.state.credential.is_none());
}

#[test]
fn tab_behind_the_login_dialog_gives_no_bar_the_keys() {
    let mut fixture = with_run();
    ask_login(&mut fixture);
    fixture.send(Message::SwitchFocus);
    assert_eq!(fixture.state.bar, None);
}

#[test]
fn a_click_on_a_row_takes_the_keys_from_the_bar() {
    let mut fixture = with_run();
    fixture.state.bar = Some(Split::Log);
    fixture.send(Message::RowPressed(common::repo("alpha")));
    assert_eq!(fixture.state.bar, None);
    let before = fixture.state.cursor();
    let actions = fixture.send(Message::Down);
    assert_ne!(fixture.state.cursor(), before);
    assert!(actions.is_empty(), "the bar did not move: {actions:?}");
}

#[test]
fn a_button_of_the_action_bar_takes_the_keys_and_a_finished_step_does_not() {
    let mut fixture = with_run();
    fixture.state.bar = Some(Split::Log);
    fixture.send(Message::Tick);
    assert_eq!(fixture.state.bar, Some(Split::Log));
    fixture.send(Message::Bulk(BulkAction::Fetch));
    assert_eq!(fixture.state.bar, None);
}

#[test]
fn list_keys_do_nothing_while_a_bar_has_the_keys() {
    let mut fixture = with_run();
    fixture.state.bar = Some(Split::Log);
    let cursor = fixture.state.cursor();
    for key in [
        Message::Enter,
        Message::Mark,
        Message::PageDown,
        Message::Last,
    ] {
        let actions = fixture.send(key);
        assert!(actions.is_empty(), "{actions:?}");
    }
    assert_eq!(fixture.state.cursor(), cursor);
    assert_eq!(fixture.state.bar, Some(Split::Log));
}

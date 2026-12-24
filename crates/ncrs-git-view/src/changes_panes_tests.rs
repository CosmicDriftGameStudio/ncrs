//! The two bars of the changes pane: between the lists and above the commit box.

use iced::Point;
use ncrs_i18n::Language;
use ncrs_ui_kit::page::keys::{KeyMode, PageKey, Step as Rows};
use ncrs_ui_kit::page::status_keys::keys_over_the_list;
use ncrs_ui_kit::page::tab_stops::BarKey;
use ncrs_ui_kit::splitter::{Direction, Resized, SplitMessage, Step};

use crate::actions::{ChangeSide, LocalChanges, WipFocus};
use crate::panes::{Layout, SavedPanes, Split};
use crate::state::{Area, State};
use crate::tests::{area, bar, changed, on_commit, opened, press};
use crate::{tab_stops, update, Action, Ctx, Message};

fn with_files(unstaged: usize, staged: usize) -> State {
    let mut state = opened(&["aaaaaaa"], unstaged + staged);
    state.actions.local = Some(LocalChanges {
        unstaged: (0..unstaged)
            .map(|n| changed(&format!("u{n}.rs")))
            .collect(),
        staged: (0..staged).map(|n| changed(&format!("s{n}.rs"))).collect(),
        ..LocalChanges::default()
    });
    on_commit(&mut state, 0);
    state.focus.go_to(Area::Wip(WipFocus::Unstaged));
    state
}

fn layout(state: &State, ctx: &Ctx) -> Layout {
    Layout::of(state, (ctx.window_width, ctx.window_height), ctx.panes)
}

fn drag_down(state: &mut State, ctx: &Ctx, split: Split, by: f32) -> Option<Action> {
    let mut step = |message| update(state, Message::Split(message), ctx).1;
    step(SplitMessage::Pressed(split));
    step(SplitMessage::Moved(Point::new(0.0, 300.0)));
    step(SplitMessage::Moved(Point::new(0.0, 300.0 + by)));
    step(SplitMessage::Released)
}

fn resized(id: Split, size: Option<u16>) -> Option<Action> {
    Some(Action::PaneResized(Resized { id, size }))
}

#[test]
fn the_unstaged_list_grows_down_to_the_stop_that_leaves_the_staged_list_its_120() {
    let mut state = with_files(3, 2);
    let ctx = Ctx::new(Language::English);
    let pane = layout(&state, &ctx).pane(Split::Unstaged);
    let released = drag_down(&mut state, &ctx, Split::Unstaged, 5_000.0);
    assert_eq!(released, resized(Split::Unstaged, Some(pane.max() as u16)));
    assert_eq!(pane.max(), pane.room - pane.taken - 120.0);
}

#[test]
fn the_commit_box_grows_up_to_the_stop_and_never_below_its_least() {
    let mut state = with_files(3, 2);
    let ctx = Ctx::new(Language::English);
    let pane = layout(&state, &ctx).pane(Split::CommitBox);
    let released = drag_down(&mut state, &ctx, Split::CommitBox, -5_000.0);
    assert_eq!(released, resized(Split::CommitBox, Some(pane.max() as u16)));
    // Smaller than it is: nothing to report.
    let mut small = with_files(3, 2);
    assert_eq!(drag_down(&mut small, &ctx, Split::CommitBox, 500.0), None);
}

#[test]
fn a_double_click_resets_a_saved_size_and_the_keys_nudge_it() {
    let mut state = with_files(3, 2);
    let mut ctx = Ctx::new(Language::English);
    ctx.panes = SavedPanes {
        unstaged: Some(300),
        commit_box: Some(300),
        ..SavedPanes::NONE
    };
    for split in [Split::Unstaged, Split::CommitBox] {
        assert_eq!(
            update(&mut state, Message::Split(SplitMessage::Reset(split)), &ctx).1,
            resized(split, None)
        );
    }
    press(&mut state, "tab");
    let stops = tab_stops(&state);
    assert_eq!(
        state.focus.key(PageKey::Move(Rows::Down), &stops),
        BarKey::Split(SplitMessage::Nudge(
            Split::Unstaged,
            Step::Fine,
            Direction::Wider
        ))
    );
}

#[test]
fn a_saved_size_stays_on_a_small_window() {
    let state = with_files(3, 2);
    let mut ctx = Ctx::new(Language::English);
    ctx.panes.unstaged = Some(700);
    ctx.window_height = 600.0;
    let pane = layout(&state, &ctx).pane(Split::Unstaged);
    assert_eq!(pane.saved, Some(700));
    assert!(pane.size() < 700.0, "only the display is clamped");
}

#[test]
fn tab_goes_through_the_bars_of_the_pane() {
    let mut state = with_files(3, 2);
    press(&mut state, "tab");
    assert_eq!(bar(&state), Some(Split::Unstaged));
    press(&mut state, "tab");
    assert_eq!(bar(&state), None);
    press(&mut state, "tab");
    assert_eq!(bar(&state), Some(Split::CommitBox));
    press(&mut state, "shift+tab");
    assert_eq!(bar(&state), None);
    assert_eq!(area(&state), Area::Wip(WipFocus::Staged));
    press(&mut state, "tab tab");
    assert_eq!(bar(&state), None);
    assert_eq!(area(&state), Area::Wip(WipFocus::Title));
}

#[test]
fn a_folded_list_has_no_bar_between_the_lists() {
    let mut state = with_files(3, 2);
    state
        .actions
        .local
        .as_mut()
        .unwrap()
        .folded
        .insert(ChangeSide::Staged);
    press(&mut state, "tab");
    assert_eq!(bar(&state), None);
    assert_eq!(area(&state), Area::Wip(WipFocus::Staged));
    assert!(!layout(&state, &Ctx::new(Language::English)).has_list_bar());
}

#[test]
fn escape_leaves_a_bar_for_the_pane() {
    let mut state = with_files(3, 2);
    press(&mut state, "tab tab tab");
    assert_eq!(bar(&state), Some(Split::CommitBox));
    press(&mut state, "esc");
    assert_eq!(bar(&state), None);
    assert_eq!(area(&state), Area::Wip(WipFocus::Staged));
}

#[test]
fn the_hint_of_a_bar_names_only_the_arrows_that_move_it() {
    let text = |split: Split| {
        let hints = keys_over_the_list(KeyMode::List, Some(split.axis()), Language::English);
        let hints = hints.expect("a bar has its own hints");
        hints.into_iter().map(|(keys, _)| keys).collect::<String>()
    };
    for split in [Split::Unstaged, Split::CommitBox] {
        assert!(text(split).contains('\u{2191}'), "{split:?}");
        assert!(!text(split).contains('\u{2190}'), "{split:?}");
    }
    for split in [Split::Sidebar, Split::Detail] {
        assert!(text(split).contains('\u{2190}'), "{split:?}");
        assert!(!text(split).contains('\u{2191}'), "{split:?}");
    }
}

#[test]
fn a_click_on_a_button_of_the_page_takes_the_keys_from_the_bar_and_a_drag_of_it_keeps_them() {
    let mut state = with_files(3, 2);
    let ctx = Ctx::new(Language::English);
    press(&mut state, "tab");
    let _ = update(
        &mut state,
        Message::Split(SplitMessage::Moved(Point::new(0.0, 300.0))),
        &ctx,
    );
    assert_eq!(bar(&state), Some(Split::Unstaged));
    let _ = update(&mut state, Message::SetTreeMode(true), &ctx);
    assert_eq!(bar(&state), None);
    assert_eq!(area(&state), Area::Wip(WipFocus::Unstaged));
    state.focus.go_to(Area::Commits);
    press(&mut state, "tab");
    assert_eq!(bar(&state), Some(Split::Detail));
    let _ = update(&mut state, Message::SetTreeMode(false), &ctx);
    assert_eq!(bar(&state), None);
    assert_eq!(area(&state), Area::Commits);
}

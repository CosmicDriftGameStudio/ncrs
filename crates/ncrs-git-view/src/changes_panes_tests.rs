//! The two bars of the changes pane: between the lists and above the commit box.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::Point;
use ncrs_i18n::Language;
use ncrs_ui_kit::splitter::{Direction, Resized, SplitMessage, Step};

use crate::actions::{ChangeSide, LocalChanges};
use crate::keys::KeyContext;
use crate::panes::{Layout, SavedPanes, Split};
use crate::state::{Area, State};
use crate::tests::{changed, opened, pressed, send};
use crate::{update, Action, Ctx, Message};

fn with_files(unstaged: usize, staged: usize) -> State {
    let mut state = opened(&["aaaaaaa"], unstaged + staged);
    state.actions.local = Some(LocalChanges {
        unstaged: (0..unstaged)
            .map(|n| changed(&format!("u{n}.rs")))
            .collect(),
        staged: (0..staged).map(|n| changed(&format!("s{n}.rs"))).collect(),
        ..LocalChanges::default()
    });
    state.commit_cursor = 0;
    state.area = Area::Detail;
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
    state.area = Area::UnstagedSplit;
    let nudge = |direction| {
        pressed(
            Key::Named(Named::ArrowDown),
            Modifiers::empty(),
            KeyContext {
                area: Area::UnstagedSplit,
                ..KeyContext::default()
            },
        )
        .filter(|message| {
            *message == Message::Split(SplitMessage::Nudge(Split::Unstaged, Step::Fine, direction))
        })
    };
    assert!(nudge(Direction::Wider).is_some());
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
    send(&mut state, Message::NextArea);
    assert_eq!(state.area, Area::UnstagedSplit);
    send(&mut state, Message::NextArea);
    assert_eq!(state.area, Area::Detail);
    send(&mut state, Message::NextArea);
    assert_eq!(state.area, Area::CommitBoxSplit);
    send(&mut state, Message::PreviousArea);
    assert_eq!(state.area, Area::Detail);
    send(&mut state, Message::NextArea);
    send(&mut state, Message::NextArea);
    assert_eq!(state.area, Area::Detail);
    assert_eq!(
        state.actions.local.as_ref().map(|local| local.focus),
        Some(crate::actions::WipFocus::Title)
    );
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
    send(&mut state, Message::NextArea);
    assert_eq!(state.area, Area::Detail);
    assert!(!layout(&state, &Ctx::new(Language::English)).has_list_bar());
}

#[test]
fn escape_leaves_a_bar_for_the_pane() {
    let mut state = with_files(3, 2);
    state.area = Area::CommitBoxSplit;
    send(&mut state, Message::Escape);
    assert_eq!(state.area, Area::Detail);
}

#[test]
fn the_hint_of_a_bar_names_only_the_arrows_that_move_it() {
    let text = |split: Split| Language::English.text(split.status_text());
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
    state.area = Area::UnstagedSplit;
    let _ = update(
        &mut state,
        Message::Split(SplitMessage::Moved(Point::new(0.0, 300.0))),
        &ctx,
    );
    assert_eq!(state.area, Area::UnstagedSplit);
    let _ = update(&mut state, Message::SetTreeMode(true), &ctx);
    assert_eq!(state.area, Area::Detail);
    state.area = Area::DetailSplit;
    let _ = update(&mut state, Message::SetTreeMode(false), &ctx);
    assert_eq!(state.area, Area::Commits);
}

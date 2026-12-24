//! Dragging and resetting the bars between the areas.

use iced::Point;
use ncrs_i18n::Language;
use ncrs_ui_kit::splitter::{Direction, Resized, SplitMessage, Step};
use ncrs_ui_kit::theme::size;

use super::{opened, CTX};
use crate::panes::{Layout, SavedPanes, Split};
use crate::{update, Action, Ctx, Message, State};

fn split(state: &mut State, ctx: &Ctx, message: SplitMessage<Split>) -> Option<Action> {
    update(state, Message::Split(message), ctx).1
}

fn drag(state: &mut State, ctx: &Ctx, split_id: Split, from: f32, to: f32) -> Option<Action> {
    split(state, ctx, SplitMessage::Pressed(split_id));
    split(state, ctx, SplitMessage::Moved(Point::new(from, 0.0)));
    assert_eq!(
        split(state, ctx, SplitMessage::Moved(Point::new(to, 0.0))),
        None,
        "moving reports nothing"
    );
    split(state, ctx, SplitMessage::Released)
}

fn resized(size: Option<u16>, id: Split) -> Option<Action> {
    Some(Action::PaneResized(Resized { id, size }))
}

#[test]
fn a_dragged_splitter_stays_in_bounds_and_reports_once_on_release() {
    let mut state = opened(&["aaaaaaa"], 0);
    let ctx = Ctx::new(Language::English);
    let bound = Layout::of(&state, (ctx.window_width, ctx.window_height), ctx.panes)
        .pane(Split::Sidebar)
        .max();
    let released = drag(&mut state, &ctx, Split::Sidebar, 100.0, 5_000.0);
    assert_eq!(
        released,
        resized(Some(bound.round() as u16), Split::Sidebar)
    );
    assert_eq!(split(&mut state, &ctx, SplitMessage::Released), None);
}

#[test]
fn the_detail_pane_can_be_dragged_past_720_up_to_the_minimum_of_the_middle() {
    let mut state = opened(&["aaaaaaa"], 0);
    let ctx = Ctx::new(Language::English);
    assert_eq!(ctx.window_width, 1740.0);
    let released = drag(&mut state, &ctx, Split::Detail, 1000.0, -500.0);
    let wide = 1740.0 - 2.0 * size::SPLITTER - 300.0 - crate::panes::COMMIT_LIST_MIN;
    assert_eq!(released, resized(Some(wide as u16), Split::Detail));
    assert!(wide > 720.0);
}

#[test]
fn the_sidebar_leaves_the_detail_pane_its_minimum() {
    let state = opened(&["aaaaaaa"], 0);
    let ctx = Ctx::new(Language::English);
    let plain = Layout::of(&state, (ctx.window_width, ctx.window_height), ctx.panes);
    let widest = plain.pane(Split::Sidebar).max();
    assert_eq!(
        widest,
        1740.0 - 2.0 * size::SPLITTER - 280.0 - crate::panes::COMMIT_LIST_MIN
    );
    let with_widest_sidebar = Ctx {
        panes: SavedPanes {
            sidebar: Some(widest as u16),
            detail: Some(900),
            ..SavedPanes::NONE
        },
        ..ctx
    };
    let layout = Layout::of(
        &state,
        (
            with_widest_sidebar.window_width,
            with_widest_sidebar.window_height,
        ),
        with_widest_sidebar.panes,
    );
    assert_eq!(layout.pane(Split::Detail).size(), 280.0);
}

#[test]
fn a_narrow_window_makes_the_detail_pane_start_narrow_but_not_a_dragged_one() {
    let state = opened(&["aaaaaaa"], 0);
    let narrow = Layout::of(&state, (1300.0, 1130.0), SavedPanes::NONE);
    assert_eq!(narrow.pane(Split::Detail).size(), 300.0);
    let dragged = Layout::of(
        &state,
        (1300.0, 1130.0),
        SavedPanes {
            sidebar: None,
            detail: Some(400),
            ..SavedPanes::NONE
        },
    );
    assert_eq!(dragged.pane(Split::Detail).size(), 400.0);
}

#[test]
fn a_double_click_resets_a_splitter_and_the_keys_nudge_it() {
    let mut state = opened(&["aaaaaaa"], 0);
    let wide = Ctx {
        panes: SavedPanes {
            sidebar: Some(400),
            detail: None,
            ..SavedPanes::NONE
        },
        ..Ctx::new(Language::English)
    };
    assert_eq!(
        split(&mut state, &wide, SplitMessage::Reset(Split::Sidebar)),
        resized(None, Split::Sidebar)
    );
    assert_eq!(
        split(&mut state, &CTX, SplitMessage::Reset(Split::Sidebar)),
        None,
        "nothing saved, nothing to reset"
    );
    let nudged = split(
        &mut state,
        &CTX,
        SplitMessage::Nudge(Split::Detail, Step::Fine, Direction::Wider),
    );
    assert_eq!(nudged, resized(Some(466), Split::Detail));
}

#[test]
fn pressing_a_bar_leaves_the_keys_where_they_are() {
    let mut state = opened(&["aaaaaaa"], 0);
    let before = state.focus;
    split(&mut state, &CTX, SplitMessage::Pressed(Split::Detail));
    assert_eq!(state.focus, before);
}

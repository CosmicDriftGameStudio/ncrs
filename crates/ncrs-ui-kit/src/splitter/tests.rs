use iced::Point;

use super::*;
use crate::palette::ThemePreset;

fn pane(side: PaneSide, room: f32, taken: f32, saved: Option<u16>) -> Pane {
    Pane {
        axis: Axis::Columns,
        side,
        min: 200.0,
        default: 300.0,
        room,
        taken,
        middle_min: size::MIDDLE_MIN_COLUMNS,
        saved,
    }
}

fn dragged(pane: Pane, points: &[Point]) -> (SplitState<u8>, Option<Resized<u8>>) {
    let mut state = SplitState::default();
    state.update(SplitMessage::Pressed(1), |_| pane);
    for point in points {
        state.update(SplitMessage::Moved(*point), |_| pane);
    }
    let resized = state.update(SplitMessage::Released, |_| pane);
    (state, resized)
}

#[test]
fn the_upper_bound_grows_with_the_window() {
    let small = pane(PaneSide::Start, 1000.0, 400.0, None);
    let large = pane(PaneSide::Start, 1740.0, 400.0, None);
    assert_eq!(small.max(), 1000.0 - 400.0 - size::MIDDLE_MIN_COLUMNS);
    assert!(large.max() > small.max());
}

#[test]
fn two_panes_at_their_maximum_leave_the_middle_its_minimum() {
    let room = 1740.0;
    let bar = 2.0 * size::SPLITTER;
    let left = pane(PaneSide::Start, room, bar + 280.0, Some(u16::MAX));
    let right = pane(PaneSide::End, room, bar + left.size(), Some(u16::MAX));
    let middle = room - bar - left.size() - right.size();
    assert!(middle >= size::MIDDLE_MIN_COLUMNS);
    assert_eq!(right.size(), 280.0);
}

#[test]
fn a_tiny_window_gives_the_minimum_and_does_not_panic() {
    for room in [0.0, 50.0, 300.0, f32::MIN_POSITIVE] {
        let tiny = pane(PaneSide::Start, room, 500.0, Some(900));
        assert_eq!(tiny.max(), 200.0);
        assert_eq!(tiny.size(), 200.0);
    }
}

#[test]
fn a_pane_behind_its_bar_shrinks_when_the_pointer_goes_on() {
    let start = pane(PaneSide::Start, 1740.0, 400.0, None);
    let end = pane(PaneSide::End, 1740.0, 400.0, None);
    let points = [Point::new(100.0, 0.0), Point::new(140.0, 0.0)];
    assert_eq!(dragged(start, &points).1.unwrap().size, Some(340));
    assert_eq!(dragged(end, &points).1.unwrap().size, Some(260));
}

#[test]
fn rows_follow_the_y_of_the_pointer() {
    let rows = Pane {
        axis: Axis::Rows,
        ..pane(PaneSide::Start, 900.0, 100.0, None)
    };
    let points = [Point::new(10.0, 100.0), Point::new(500.0, 150.0)];
    assert_eq!(dragged(rows, &points).1.unwrap().size, Some(350));
}

#[test]
fn the_drag_reports_once_on_release_and_stops_at_the_bound() {
    let pane = pane(PaneSide::Start, 1740.0, 400.0, None);
    let mut state = SplitState::default();
    state.update(SplitMessage::Pressed(1), |_| pane);
    let first = state.update(SplitMessage::Moved(Point::new(0.0, 0.0)), |_| pane);
    let second = state.update(SplitMessage::Moved(Point::new(5000.0, 0.0)), |_| pane);
    assert_eq!((first, second), (None, None));
    assert_eq!(state.size_of(1, pane), pane.max());
    let released = state.update(SplitMessage::Released, |_| pane);
    assert_eq!(
        released,
        Some(Resized {
            id: 1,
            size: Some(pane.max().round() as u16)
        })
    );
    assert_eq!(state.update(SplitMessage::Released, |_| pane), None);
}

#[test]
fn a_press_without_a_move_or_a_move_back_changes_nothing() {
    let pane = pane(PaneSide::Start, 1740.0, 400.0, None);
    assert_eq!(dragged(pane, &[]).1, None);
    let there_and_back = [
        Point::new(10.0, 0.0),
        Point::new(80.0, 0.0),
        Point::new(10.0, 0.0),
    ];
    assert_eq!(dragged(pane, &there_and_back).1, None);
}

#[test]
fn a_clamped_pane_starts_a_drag_where_it_is_shown() {
    let small_window = pane(PaneSide::Start, 1000.0, 400.0, Some(600));
    assert_eq!(small_window.size(), 280.0);
    let points = [Point::new(20.0, 0.0), Point::new(0.0, 0.0)];
    assert_eq!(dragged(small_window, &points).1.unwrap().size, Some(260));
}

#[test]
fn a_smaller_window_clamps_the_display_and_leaves_the_saved_size() {
    let saved = pane(PaneSide::Start, 1740.0, 400.0, Some(600));
    assert_eq!(saved.size(), 600.0);
    let smaller = Pane {
        room: 1000.0,
        ..saved
    };
    assert_eq!(smaller.size(), 280.0);
    assert_eq!(smaller.saved, Some(600));
    let mut state = SplitState::<u8>::default();
    assert_eq!(state.update(SplitMessage::Hover(1), |_| smaller), None);
    assert_eq!(state.update(SplitMessage::Leave, |_| smaller), None);
}

#[test]
fn a_reset_reports_the_default_only_where_a_size_was_saved() {
    let mut state = SplitState::default();
    let saved = pane(PaneSide::Start, 1740.0, 400.0, Some(500));
    assert_eq!(
        state.update(SplitMessage::Reset(1), |_| saved),
        Some(Resized { id: 1, size: None })
    );
    let standard = pane(PaneSide::Start, 1740.0, 400.0, None);
    assert_eq!(state.update(SplitMessage::Reset(1), |_| standard), None);
}

#[test]
fn an_arrow_moves_16_and_shift_arrow_64_and_stops_at_the_edge() {
    let mut state = SplitState::default();
    let at = |saved| pane(PaneSide::Start, 1740.0, 400.0, Some(saved));
    let nudge = |bars: &mut SplitState<u8>, saved, step, direction| {
        bars.update(SplitMessage::Nudge(1, step, direction), |_| at(saved))
            .map(|resized| resized.size)
    };
    assert_eq!(
        nudge(&mut state, 400, Step::Fine, Direction::Wider),
        Some(Some(416))
    );
    assert_eq!(
        nudge(&mut state, 400, Step::Coarse, Direction::Narrower),
        Some(Some(336))
    );
    let widest = at(1500).max() as u16;
    assert_eq!(
        nudge(&mut state, widest - 5, Step::Coarse, Direction::Wider),
        Some(Some(widest))
    );
    assert_eq!(
        nudge(&mut state, widest, Step::Fine, Direction::Wider),
        None
    );
}

#[test]
fn a_bar_under_the_pointer_and_a_dragged_one_look_different() {
    let pane = pane(PaneSide::Start, 1740.0, 400.0, None);
    let mut state = SplitState::default();
    assert_eq!(look_of(&state, ONE), SplitterLook::Idle);
    state.update(SplitMessage::Hover(1), |_| pane);
    assert_eq!(look_of(&state, 1), SplitterLook::Hovered);
    state.update(SplitMessage::Pressed(1), |_| pane);
    assert_eq!(look_of(&state, 1), SplitterLook::Dragged);
    assert_eq!(look_of(&state, 2), SplitterLook::Idle);
}

#[test]
fn the_size_label_stays_in_the_window() {
    let window = Size::new(1740.0, 1130.0);
    for axis in [Axis::Columns, Axis::Rows] {
        for at in [
            Point::ORIGIN,
            Point::new(1740.0, 1130.0),
            Point::new(2000.0, -50.0),
        ] {
            let place = label_place(axis, at, window);
            assert!(place.left >= 0.0 && place.left + LABEL_ROOM.width <= window.width);
            assert!(place.top >= 0.0 && place.top + LABEL_ROOM.height <= window.height);
        }
    }
    let free = label_place(Axis::Columns, Point::new(600.0, 400.0), window);
    assert_eq!(
        (free.left, free.top),
        (600.0 + spacing::L, 400.0 + spacing::L)
    );
}

const ONE: u8 = 1;

#[test]
fn the_left_half_defaults_to_half_of_what_the_bar_leaves() {
    for width in [900.0, 1203.0, 1740.0, 2560.0] {
        let left = Pane::left_half(width, None).size();
        let right = width - size::SPLITTER - left;
        assert!((left - right).abs() <= 1.0, "{width}: {left} vs {right}");
    }
}

#[test]
fn both_halves_keep_their_minimum_at_either_end_of_a_drag() {
    let wide = 1740.0;
    let pane = Pane::left_half(wide, None);
    let start = pane.size() + size::SPLITTER / 2.0;
    let drag_to = |to: f32| {
        dragged(pane, &[Point::new(start, 0.0), Point::new(to, 0.0)])
            .1?
            .size
    };
    let far_right = drag_to(wide * 2.0).unwrap();
    assert_eq!(
        f32::from(far_right),
        wide - size::SPLITTER - size::MIDDLE_MIN_COLUMNS
    );
    assert_eq!(drag_to(-500.0), Some(size::MIDDLE_MIN_COLUMNS as u16));
}

#[test]
fn a_saved_half_survives_a_window_that_is_too_small_for_it() {
    let small = Pane::left_half(800.0, Some(1000));
    assert!(small.size() < 1000.0);
    assert!(800.0 - size::SPLITTER - small.size() >= size::MIDDLE_MIN_COLUMNS - 1.0);
    assert_eq!(Pane::left_half(1740.0, Some(1000)).size(), 1000.0);
}

#[test]
fn escape_gives_a_drag_up_and_does_not_reach_the_page() {
    let pane = pane(PaneSide::Start, 1740.0, 400.0, Some(320));
    let mut state: SplitState<u8> = SplitState::default();
    state.update(SplitMessage::Pressed(1), |_| pane);
    state.update(SplitMessage::Moved(Point::new(100.0, 0.0)), |_| pane);
    state.update(SplitMessage::Moved(Point::new(180.0, 0.0)), |_| pane);
    let escape = |shown: &SplitState<u8>| {
        let mut window = iced_test::simulator(with_split_layer(
            Space::new(),
            shown,
            |message| message,
            None,
            Language::English,
            &ThemePreset::Cosmic.palette(),
        ));
        let status = window.tap_key(iced::keyboard::key::Named::Escape);
        (status, window.into_messages().collect::<Vec<_>>())
    };
    let (status, sent) = escape(&state);
    assert_eq!(status, iced::event::Status::Captured);
    assert_eq!(sent, [SplitMessage::Cancelled]);
    assert_eq!(state.update(SplitMessage::Cancelled, |_| pane), None);
    assert!(!state.is_dragging());
    assert_eq!(state.size_of(1, pane), 320.0);
    assert_eq!(escape(&state), (iced::event::Status::Ignored, Vec::new()));
}

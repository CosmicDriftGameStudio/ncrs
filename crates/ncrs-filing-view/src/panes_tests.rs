use iced::Point;
use ncrs_ui_kit::splitter::{Resized, SplitMessage, SplitState};
use ncrs_ui_kit::theme::size;

use super::*;

const WIDE: f32 = 1740.0;

fn send(
    split: &mut SplitState<Bar>,
    width: f32,
    saved: Option<u16>,
    message: SplitMessage<Bar>,
) -> Option<Resized<Bar>> {
    split.update(message, |_| left_pane(width, saved))
}

fn drag_to(
    split: &mut SplitState<Bar>,
    width: f32,
    saved: Option<u16>,
    to: f32,
) -> Option<Resized<Bar>> {
    let start = left_width(split, width, saved) + size::SPLITTER / 2.0;
    send(split, width, saved, SplitMessage::Pressed(Bar::Between));
    send(
        split,
        width,
        saved,
        SplitMessage::Moved(Point::new(start, 5.0)),
    );
    send(
        split,
        width,
        saved,
        SplitMessage::Moved(Point::new(to, 5.0)),
    );
    send(split, width, saved, SplitMessage::Released)
}

#[test]
fn without_a_saved_width_each_half_has_half_of_what_the_bar_leaves() {
    let split = SplitState::<Bar>::default();
    let left = left_width(&split, WIDE, None);
    let right = right_width(&split, WIDE, None);
    assert!((left - right).abs() <= 1.0);
    assert_eq!(left + right + size::SPLITTER, WIDE);
}

#[test]
fn dragging_to_the_right_end_leaves_the_right_half_its_minimum() {
    let mut split = SplitState::<Bar>::default();
    let saved = drag_to(&mut split, WIDE, None, WIDE * 2.0).and_then(|resized| resized.size);
    assert_eq!(right_width(&split, WIDE, saved), HALF_MIN);
}

#[test]
fn dragging_to_the_left_end_leaves_the_left_half_its_minimum() {
    let mut split = SplitState::<Bar>::default();
    let saved = drag_to(&mut split, WIDE, None, -500.0).and_then(|resized| resized.size);
    assert_eq!(left_width(&split, WIDE, saved), HALF_MIN);
}

#[test]
fn a_double_click_asks_to_forget_the_saved_width() {
    let mut split = SplitState::<Bar>::default();
    let resized = send(
        &mut split,
        WIDE,
        Some(1000),
        SplitMessage::Reset(Bar::Between),
    );
    assert_eq!(
        resized,
        Some(Resized {
            id: Bar::Between,
            size: None
        })
    );
}

#[test]
fn a_saved_width_survives_a_window_that_is_too_small_for_it() {
    let split = SplitState::<Bar>::default();
    let small = 800.0;
    assert!(left_width(&split, small, Some(1000)) < 1000.0);
    assert!(right_width(&split, small, Some(1000)) >= HALF_MIN - 1.0);
    assert_eq!(left_width(&split, WIDE, Some(1000)), 1000.0);
}

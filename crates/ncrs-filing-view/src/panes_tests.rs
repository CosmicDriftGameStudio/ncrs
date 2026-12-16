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

#[test]
fn without_a_saved_width_each_half_has_half_of_what_the_bar_leaves() {
    let split = SplitState::<Bar>::default();
    let left = left_width(&split, WIDE, None);
    let right = right_width(&split, WIDE, None);
    assert!((left - right).abs() <= 1.0);
    assert_eq!(left + right + size::SPLITTER, WIDE);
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

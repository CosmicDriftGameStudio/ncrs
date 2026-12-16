//! The bar between the two halves of the tab and how wide each half is.

use ncrs_ui_kit::splitter::{Axis, Pane, PaneSide, SplitState};
use ncrs_ui_kit::theme::size;

/// The tab has one bar, between the halves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Bar {
    Between,
}

/// What each half keeps at least.
pub const HALF_MIN: f32 = size::MIDDLE_MIN_COLUMNS;

/// The left half as the window allows: half of what the bar leaves unless the
/// user dragged it to another width.
pub fn left_pane(window_width: f32, saved: Option<u16>) -> Pane {
    Pane {
        axis: Axis::Columns,
        side: PaneSide::Start,
        min: HALF_MIN,
        default: ((window_width - size::SPLITTER) / 2.0).floor(),
        room: window_width,
        taken: size::SPLITTER,
        middle_min: HALF_MIN,
        saved,
    }
}

/// The width of the left half as shown now, also while the bar is dragged.
pub fn left_width(split: &SplitState<Bar>, window_width: f32, saved: Option<u16>) -> f32 {
    split.size_of(Bar::Between, left_pane(window_width, saved))
}

/// The width of the right half: what the left one and the bar leave.
pub fn right_width(split: &SplitState<Bar>, window_width: f32, saved: Option<u16>) -> f32 {
    (window_width - size::SPLITTER - left_width(split, window_width, saved)).max(0.0)
}

#[cfg(test)]
#[path = "panes_tests.rs"]
mod tests;

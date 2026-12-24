//! The bar between the two halves of the tab and how wide each half is.

use ncrs_ui_kit::page::tab_stops::TabStop;
use ncrs_ui_kit::splitter::{Axis, Pane, PaneSide, SplitState};
use ncrs_ui_kit::theme::size;

/// The tab has one bar, between the halves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Bar {
    Between,
}

/// The part of the tab that takes the keys while the bar has none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Area {
    List,
}

/// The way of the Tab key.
pub const STOPS: [TabStop<Area, Bar>; 2] = [
    TabStop::Area(Area::List),
    TabStop::Bar(Bar::Between, Axis::Columns, PaneSide::Start),
];

/// The left half as the window allows.
pub fn left_pane(window_width: f32, saved: Option<u16>) -> Pane {
    Pane::left_half(window_width, saved)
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

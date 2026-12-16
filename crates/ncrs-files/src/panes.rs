//! The bar between the two panels: how wide each panel is, the one place
//! every width of a panel is taken from.

use ncrs_core::PanelSide;
use ncrs_ui_kit::splitter::{Axis, Pane, PaneSide, SplitState};
use ncrs_ui_kit::theme::size;

/// The bars of the file view; the panels have one, between them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Bar {
    Between,
}

/// What each panel keeps at least.
pub const PANEL_MIN: f32 = size::MIDDLE_MIN_COLUMNS;

/// The left panel as the window allows: half of what the bar leaves unless
/// the user dragged it to another width.
pub fn left_pane(window_width: f32, saved: Option<u16>) -> Pane {
    Pane {
        axis: Axis::Columns,
        side: PaneSide::Start,
        min: PANEL_MIN,
        default: ((window_width - size::SPLITTER) / 2.0).floor(),
        room: window_width,
        taken: size::SPLITTER,
        middle_min: PANEL_MIN,
        saved,
    }
}

/// The width of the left panel as shown now, also while the bar is dragged.
pub fn left_width(split: &SplitState<Bar>, window_width: f32, saved: Option<u16>) -> f32 {
    split.size_of(Bar::Between, left_pane(window_width, saved))
}

/// The width of the panel on `side`: what the other panel and the bar leave.
pub fn panel_width(
    split: &SplitState<Bar>,
    side: PanelSide,
    window_width: f32,
    saved: Option<u16>,
) -> f32 {
    let left = left_width(split, window_width, saved);
    match side {
        PanelSide::Left => left,
        PanelSide::Right => (window_width - size::SPLITTER - left).max(0.0),
    }
}

/// Where the panel on `side` starts, counted from the left edge of the window.
pub fn panel_left(
    split: &SplitState<Bar>,
    side: PanelSide,
    window_width: f32,
    saved: Option<u16>,
) -> f32 {
    match side {
        PanelSide::Left => 0.0,
        PanelSide::Right => left_width(split, window_width, saved) + size::SPLITTER,
    }
}

#[cfg(test)]
#[path = "panes_tests.rs"]
mod tests;

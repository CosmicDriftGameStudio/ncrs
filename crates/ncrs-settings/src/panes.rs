//! The bar between the list of pages and the page.

use ncrs_ui_kit::layout::SETTINGS_NAV_WIDTH;
use ncrs_ui_kit::splitter::{Axis, Pane, PaneSide};
use ncrs_ui_kit::theme::size;

/// The one bar of the tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Split {
    Nav,
}

pub const NAV_MIN: f32 = 180.0;
/// What the page keeps however wide the list is dragged.
pub const PAGE_MIN: f32 = 480.0;

/// The list of pages for a window `window_width` wide whose saved width is `saved`.
pub fn nav_pane(window_width: f32, saved: Option<u16>) -> Pane {
    Pane {
        axis: Axis::Columns,
        side: PaneSide::Start,
        min: NAV_MIN,
        default: SETTINGS_NAV_WIDTH,
        room: window_width,
        taken: size::SPLITTER,
        middle_min: PAGE_MIN,
        saved,
    }
}

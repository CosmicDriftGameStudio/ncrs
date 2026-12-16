//! The heights on the System page that the row count and the menu position
//! are worked out from. The view gives these regions exactly these heights.

use ncrs_ui_kit::layout::ROW_HEIGHT;
use ncrs_ui_kit::meter::{meter_height, DEFAULT_BAR_HEIGHT};
use ncrs_ui_kit::theme::{font_size, size, spacing};

/// iced's relative line height, the one the host line is set in.
const LINE_HEIGHT_FACTOR: f32 = 1.3;
const HOST_LINE: f32 = font_size::TITLE * LINE_HEIGHT_FACTOR;
/// Between the host line and the meters.
pub const TOP_GAP: f32 = spacing::XL;
const TOP_PADDING: f32 = 2.0 * spacing::PAGE_INSET;

/// The top band before it is dragged: the host line, the meters with the usual
/// bar and the padding, rounded up to whole pixels.
pub const TOP_BAND_HEIGHT: f32 =
    (TOP_PADDING + HOST_LINE + TOP_GAP + meter_height(DEFAULT_BAR_HEIGHT, true)).ceil();
/// The least a top band can be: the meters' titles and bars and the padding.
pub const TOP_BAND_MIN: f32 = (TOP_PADDING + meter_height(DEFAULT_BAR_HEIGHT, false)).ceil();

/// What a top band of a given height shows: the host line and the detail line
/// go first when it is lower than their lines need, and what is left over makes
/// the bars taller, so nothing is cut off and no gap opens.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TopBandContent {
    pub host_line: bool,
    pub detail_line: bool,
    pub bar_height: f32,
}

pub fn top_band_content(band: f32) -> TopBandContent {
    let inner = band - TOP_PADDING;
    let meters = |detail_line| meter_height(DEFAULT_BAR_HEIGHT, detail_line);
    let (host_line, detail_line, used) = if inner >= HOST_LINE + TOP_GAP + meters(true) {
        (true, true, HOST_LINE + TOP_GAP + meters(true))
    } else if inner >= meters(true) {
        (false, true, meters(true))
    } else {
        (false, false, meters(false))
    };
    TopBandContent {
        host_line,
        detail_line,
        bar_height: DEFAULT_BAR_HEIGHT + (inner - used).max(0.0),
    }
}
/// The line with the heading, the counts and the filter above the table.
pub const TASKS_HEAD_HEIGHT: f32 = 28.0;
pub const TASKS_HEAD_GAP: f32 = spacing::HEAD_GAP;
pub const PAGE_PADDING: f32 = spacing::PAGE_INSET;

/// From the top of the window to the first task row: the title bar of the
/// window, the top band as shown and its handle, the head of the tasks and the
/// table's column header.
pub fn rows_top(top_band: f32) -> f32 {
    size::TITLE_BAR
        + top_band
        + size::SPLITTER
        + PAGE_PADDING
        + TASKS_HEAD_HEIGHT
        + TASKS_HEAD_GAP
        + ROW_HEIGHT
}

/// Under the last row: the padding and the status bar.
pub const ROWS_BOTTOM: f32 = PAGE_PADDING + size::STATUS_BAR;

/// How many whole task rows fit under a top band of `top_band` pixels; a row
/// that would be cut off is left out.
pub fn visible_rows(window_height: f32, top_band: f32) -> usize {
    (((window_height - rows_top(top_band) - ROWS_BOTTOM) / ROW_HEIGHT)
        .floor()
        .max(1.0)) as usize
}

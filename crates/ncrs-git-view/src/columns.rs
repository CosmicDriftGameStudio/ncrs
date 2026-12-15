//! The widths of the commit columns: what the list draws and how far a drag may go.

use ncrs_i18n::{Language, Msg};
use ncrs_ui_kit::commit_graph::LANE_WIDTH;
use ncrs_ui_kit::format;
use ncrs_ui_kit::git_columns::commit_column_max;
use ncrs_ui_kit::git_rows::{CommitColumn, CommitColumns, ShownColumns};
use ncrs_ui_kit::splitter::{Pane, PaneSide};
use ncrs_ui_kit::theme::{font_size, size};

use crate::panes::{Layout, Split, NARROW_WIDTH};
use crate::state::State;

/// The width of the graph cells: the lanes the log needs, and at least the title.
pub fn graph_width(state: &State, lang: Language) -> f32 {
    let title_lanes =
        (format::estimated_width(lang.text(Msg::GitViewColumnGraph), font_size::COLUMN_HEADER)
            / LANE_WIDTH)
            .ceil() as usize;
    let lanes = state
        .log
        .as_ref()
        .map_or(1, |log| log.lane_count)
        .max(title_lanes)
        .max(1);
    LANE_WIDTH * lanes as f32
}

/// How wide the commit list is: what the sidebar, the detail pane and the bars between leave.
pub fn commits_pane_width(state: &State, window_width: f32, layout: Layout) -> f32 {
    let sidebar = state
        .split
        .size_of(Split::Sidebar, layout.pane(Split::Sidebar));
    let detail = state
        .split
        .size_of(Split::Detail, layout.pane(Split::Detail));
    window_width - sidebar - detail - 2.0 * size::SPLITTER
}

/// The bounds of a column in a list `pane_width` wide. The columns after the
/// message sit at fixed widths, so the bar is at the left edge of each.
pub fn column_pane(
    remembered: CommitColumns,
    pane_width: f32,
    graph_width: f32,
    window_width: f32,
    column: CommitColumn,
) -> Pane {
    let shown = ShownColumns::fitting(
        pane_width,
        graph_width,
        remembered,
        window_width >= NARROW_WIDTH,
    );
    Pane::column(
        PaneSide::End,
        f32::from(CommitColumns::STANDARD.of(column)),
        Some(remembered.of(column)),
        commit_column_max(pane_width, graph_width, remembered, shown, column),
    )
}

//! The widths of the list columns: what is remembered, and what a column may be dragged to.

use ncrs_config::repos::{ReposColumnWidths, ReposSettings};
use ncrs_ui_kit::repo_row::{RepoColumn, RepoColumns};
use ncrs_ui_kit::splitter::{Pane, PaneSide, Resized};
use ncrs_ui_kit::theme::{size, spacing};

/// The chips of "3 behind origin/main" and "11 local changes" and the time
/// "yesterday 17:01" need more than [`RepoColumns::STANDARD`] gives them.
const STANDING_WIDTH: f32 = 250.0;
const CHANGES_WIDTH: f32 = 160.0;
const FETCHED_WIDTH: f32 = 122.0;
/// What the location keeps while a column beside it is dragged wider.
const LOCATION_MIN: f32 = 160.0;

/// The widths the list has when nothing special (clean-up pane, run) changes
/// them: what the user dragged, the standard for the rest.
pub fn remembered(settings: &ReposSettings) -> RepoColumns {
    let widths = settings.columns;
    let or = |wanted: Option<u16>, standard: f32| wanted.map_or(standard, f32::from);
    RepoColumns {
        name: or(widths.name, RepoColumns::STANDARD.name),
        branch: or(widths.branch, RepoColumns::STANDARD.branch),
        standing: or(widths.standing, STANDING_WIDTH),
        changes: or(widths.changes, CHANGES_WIDTH),
        fetched: or(widths.fetched, FETCHED_WIDTH),
        ..RepoColumns::STANDARD
    }
}

fn saved_of(column: RepoColumn, widths: ReposColumnWidths) -> Option<u16> {
    match column {
        RepoColumn::Name => widths.name,
        RepoColumn::Branch => widths.branch,
        RepoColumn::Standing => widths.standing,
        RepoColumn::Changes => widths.changes,
        RepoColumn::Fetched => widths.fetched,
    }
}

/// What a column may be: the name grows with its right edge, the columns after
/// the location with their left edge. The room is what the window leaves
/// besides the other columns and the location at its minimum, less the clean-up
/// pane while it is open.
pub fn pane_of(
    column: RepoColumn,
    settings: &ReposSettings,
    window_width: f32,
    cleanup_open: bool,
) -> Pane {
    let standard = remembered(&ReposSettings::default());
    let others = RepoColumns {
        changes: if cleanup_open {
            0.0
        } else {
            remembered(settings).changes
        },
        fetched: if cleanup_open {
            0.0
        } else {
            remembered(settings).fetched
        },
        ..remembered(settings)
    };
    let beside = [
        RepoColumn::Name,
        RepoColumn::Branch,
        RepoColumn::Standing,
        RepoColumn::Changes,
        RepoColumn::Fetched,
    ]
    .into_iter()
    .filter(|other| *other != column)
    .map(|other| others.of(other))
    .sum::<f32>();
    let cleanup = if cleanup_open {
        crate::view::cleanup_room()
    } else {
        0.0
    };
    // The location is not shown beside the clean-up pane, so it keeps nothing.
    let location_room = if cleanup_open { 0.0 } else { LOCATION_MIN };
    let max = window_width
        - 2.0 * spacing::XXL
        - cleanup
        - RepoColumns::STANDARD.checkbox
        - RepoColumns::STANDARD.star
        - RepoColumns::STANDARD.actions
        - beside
        - location_room;
    let side = if column == RepoColumn::Name {
        PaneSide::Start
    } else {
        PaneSide::End
    };
    Pane::column(
        side,
        standard.of(column),
        saved_of(column, settings.columns),
        max.max(size::COLUMN_MIN),
    )
}

/// `remembered` with the one column of `resized` set to its dragged width, or
/// forgotten.
pub fn widths_after(
    resized: Resized<RepoColumn>,
    remembered: ReposColumnWidths,
) -> ReposColumnWidths {
    let pixels = resized.size;
    match resized.id {
        RepoColumn::Name => ReposColumnWidths {
            name: pixels,
            ..remembered
        },
        RepoColumn::Branch => ReposColumnWidths {
            branch: pixels,
            ..remembered
        },
        RepoColumn::Standing => ReposColumnWidths {
            standing: pixels,
            ..remembered
        },
        RepoColumn::Changes => ReposColumnWidths {
            changes: pixels,
            ..remembered
        },
        RepoColumn::Fetched => ReposColumnWidths {
            fetched: pixels,
            ..remembered
        },
    }
}

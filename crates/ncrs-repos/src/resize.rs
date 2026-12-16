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

/// The widths the list shows at rest: the remembered ones, narrowed together to the
/// room there is. Beside the clean-up pane (`cleanup_room`, with its bar) the changes,
/// the fetched time and the location are gone; without it the location goes once the
/// others leave it less than its least.
pub fn shown_widths(
    settings: &ReposSettings,
    window_width: f32,
    cleanup_room: Option<f32>,
) -> RepoColumns {
    let wanted = remembered(settings);
    if let Some(room) = cleanup_room {
        let kept = RepoColumns {
            location: false,
            changes: 0.0,
            fetched: 0.0,
            standing: wanted.standing.min(STANDING_CONTENT),
            ..wanted
        };
        return fitted(kept, window_width - room);
    }
    let shown = fitted(wanted, window_width);
    RepoColumns {
        location: window_width - taken(shown) >= LOCATION_MIN,
        ..shown
    }
}

/// What the columns and the margins of the list take, without the location.
fn taken(columns: RepoColumns) -> f32 {
    2.0 * spacing::PAGE_INSET
        + columns.checkbox
        + columns.star
        + columns.name
        + columns.branch
        + columns.standing
        + columns.changes
        + columns.fetched
        + columns.actions
}

/// What a column may be: the name grows with its right edge, the columns after
/// the location with their left edge. The room is what the window leaves
/// besides the other columns as they are shown and the location at its least
/// while it is shown. The one pressed starts from its shown width, so that a
/// press moves nothing and a small window never changes what was saved.
pub fn pane_of(
    column: RepoColumn,
    settings: &ReposSettings,
    window_width: f32,
    cleanup_room: Option<f32>,
) -> Pane {
    let shown = shown_widths(settings, window_width, cleanup_room);
    let location_room = if shown.location { LOCATION_MIN } else { 0.0 };
    let free = window_width - cleanup_room.unwrap_or(0.0) - taken(shown) + shown.of(column)
        - location_room;
    // Beside the clean-up pane the standing is never shown wider than its content.
    let max = if cleanup_room.is_some() && column == RepoColumn::Standing {
        free.min(STANDING_CONTENT)
    } else {
        free
    };
    let side = if column == RepoColumn::Name {
        PaneSide::Start
    } else {
        PaneSide::End
    };
    Pane::column(
        side,
        shown.of(column),
        saved_of(column, settings.columns).map(|_| shown.of(column).round() as u16),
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

/// What the chips of the standing column need for their longest text.
const STANDING_CONTENT: f32 = 210.0;
/// The least the standing, the name and the branch keep in a narrow list.
const STANDING_MIN: f32 = 90.0;
const NAME_MIN: f32 = 150.0;
const BRANCH_MIN: f32 = 140.0;
/// The order a narrow list takes room: first what the chips do not need, then the
/// generous branch, then the name, then the chips (still a count and a few words), and
/// only then the names down to their least.
const SHRINK_STEPS: [(RepoColumn, f32); 7] = [
    (RepoColumn::Standing, STANDING_CONTENT),
    (RepoColumn::Branch, 200.0),
    (RepoColumn::Name, 180.0),
    (RepoColumn::Standing, 130.0),
    (RepoColumn::Name, NAME_MIN),
    (RepoColumn::Branch, BRANCH_MIN),
    (RepoColumn::Standing, STANDING_MIN),
];

/// What the list needs at the least while the clean-up pane is open: the columns
/// that stay (tick, star, buttons) and the name, the branch and the standing at their least.
pub fn list_min() -> f32 {
    let standard = RepoColumns::STANDARD;
    2.0 * spacing::PAGE_INSET
        + standard.checkbox
        + standard.star
        + standard.actions
        + NAME_MIN
        + BRANCH_MIN
        + STANDING_MIN
}

/// `columns` made narrower where a list `list_width` wide does not hold them: they give
/// room one after the other, in the order of [`SHRINK_STEPS`].
fn fitted(columns: RepoColumns, list_width: f32) -> RepoColumns {
    let mut shown = columns;
    let mut excess = taken(columns) - list_width;
    // Each step takes from one column down to its least before the next is touched.
    for (column, least) in SHRINK_STEPS {
        let width = shown.of(column);
        let cut = excess.clamp(0.0, (width - least).max(0.0));
        if cut > 0.0 {
            excess -= cut;
            shown = shown.with(column, width - cut);
        }
    }
    shown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_narrow_list_cuts_the_standing_first_and_keeps_the_branch_readable() {
        let columns = RepoColumns {
            changes: 0.0,
            fetched: 0.0,
            ..remembered(&ReposSettings::default())
        };
        let roomy = fitted(columns, 2_000.0);
        assert_eq!(roomy, columns);
        assert_eq!(roomy.name, columns.name);
        let tight = fitted(columns, list_min());
        assert_eq!(
            (tight.name, tight.branch, tight.standing),
            (NAME_MIN, BRANCH_MIN, STANDING_MIN)
        );
        let in_between = fitted(columns, list_min() + 100.0);
        assert!(in_between.branch >= BRANCH_MIN);
        assert!(in_between.standing < STANDING_CONTENT || in_between.name < columns.name);
    }

    #[test]
    fn pressing_a_column_beside_the_cleanup_pane_moves_none_of_the_columns() {
        use ncrs_ui_kit::splitter::{SplitMessage, SplitState};

        let mut settings = ReposSettings::default();
        settings.columns.name = Some(400);
        settings.columns.branch = Some(400);
        settings.columns.standing = Some(300);
        let window = 1_400.0;
        let room = Some(560.0 + size::SPLITTER);
        let shown = shown_widths(&settings, window, room);
        let columns = [RepoColumn::Name, RepoColumn::Branch, RepoColumn::Standing];
        let pane = |column| pane_of(column, &settings, window, room);
        for pressed in columns {
            let mut state = SplitState::default();
            state.update(SplitMessage::Pressed(pressed), pane);
            for column in columns {
                let moved = (state.size_of(column, pane(column)) - shown.of(column)).abs();
                // The saved size is whole pixels, the shown one may be cut to a fraction.
                assert!(
                    moved <= 0.5,
                    "{column:?} moved by {moved} while {pressed:?} is pressed"
                );
            }
        }
        assert!(
            shown.name < 400.0 || shown.branch < 400.0,
            "the window is too small for the saved widths"
        );
    }

    #[test]
    fn the_standing_beside_the_cleanup_pane_is_dragged_no_wider_than_it_is_shown() {
        let window = 1_740.0;
        let room = Some(560.0 + size::SPLITTER);
        let pane = pane_of(
            RepoColumn::Standing,
            &ReposSettings::default(),
            window,
            room,
        );
        let mut settings = ReposSettings::default();
        settings.columns.standing = Some(pane.max().round() as u16);

        let shown = shown_widths(&settings, window, room);

        assert_eq!(shown.standing, pane.max());
    }

    #[test]
    fn the_columns_share_the_room_a_laptop_window_lacks() {
        let settings = ReposSettings::default();
        for window in [1_100.0, 1_280.0, 1_440.0, 1_512.0, 1_740.0] {
            let shown = shown_widths(&settings, window, None);
            assert!(taken(shown) <= window, "{window}: {shown:?}");
            assert!(shown.name >= NAME_MIN && shown.branch >= BRANCH_MIN);
            assert_eq!(shown.changes, CHANGES_WIDTH, "{window}");
            assert_eq!(
                shown.location,
                window >= taken(remembered(&settings)) + LOCATION_MIN,
                "{window}"
            );
            for column in RepoColumn::ALL {
                let pane = pane_of(column, &settings, window, None);
                assert_eq!(pane.size(), shown.of(column), "{window}: {column:?}");
            }
        }
        let wide = shown_widths(&settings, 1_740.0, None);
        assert_eq!(wide, remembered(&settings));
    }
}

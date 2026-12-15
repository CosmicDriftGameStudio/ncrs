//! Which columns after the message a commit list shows, decided by the width
//! of the list.

use crate::git_rows::{CommitColumn, CommitColumns};
use crate::theme::{size, spacing};

/// Room the scroll bar of the list takes from the message.
const SCROLL_BAR_ROOM: f32 = 12.0;
/// The message gets at least this much before a column is dropped for it.
pub const COMMIT_MESSAGE_MIN: f32 = 200.0;

/// The narrowest list that still shows the date next to the message: the
/// graph, [`COMMIT_MESSAGE_MIN`] for the message and the date at its standard
/// width, with the padding, the gaps and the room of the scroll bar.
pub const fn commit_list_min(graph_width: f32) -> f32 {
    COMMIT_MESSAGE_MIN
        + 2.0 * (spacing::XXL + spacing::CELL_PADDING_X)
        + graph_width
        + size::COLUMN_GAP
        + CommitColumns::STANDARD.date as f32
        + size::COLUMN_GAP
        + SCROLL_BAR_ROOM
}

/// The columns after the message that fit. The message is what identifies a
/// commit, so SHA, then author, then date give way to it, in that order; the
/// date stays longest because it tells commits of one message apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShownColumns {
    pub author: bool,
    pub date: bool,
    pub sha: bool,
}

impl ShownColumns {
    pub const ALL: Self = Self {
        author: true,
        date: true,
        sha: true,
    };

    /// The most columns, in the order of dropping, that leave the message
    /// [`COMMIT_MESSAGE_MIN`] in a list `pane_width` wide. `sha_allowed` is
    /// false where the window is too small for the SHA anyway. With nothing
    /// that fits only the graph and the message remain.
    pub fn fitting(
        pane_width: f32,
        graph_width: f32,
        columns: CommitColumns,
        sha_allowed: bool,
    ) -> Self {
        let steps = [
            Self {
                sha: sha_allowed,
                ..Self::ALL
            },
            Self {
                sha: false,
                ..Self::ALL
            },
            Self {
                author: false,
                date: true,
                sha: false,
            },
            Self {
                author: false,
                date: false,
                sha: false,
            },
        ];
        steps
            .into_iter()
            .find(|shown| {
                commit_message_width(pane_width, graph_width, columns, *shown) >= COMMIT_MESSAGE_MIN
            })
            .unwrap_or(steps[3])
    }

    /// What the shown columns and the gap in front of each take.
    fn taken(self, columns: CommitColumns) -> f32 {
        [
            (self.author, columns.author),
            (self.date, columns.date),
            (self.sha, columns.sha),
        ]
        .into_iter()
        .filter(|(shown, _)| *shown)
        .map(|(_, width)| f32::from(width) + size::COLUMN_GAP)
        .sum()
    }
}

/// How wide the message cell of a commit row is in a list `pane_width` wide.
pub fn commit_message_width(
    pane_width: f32,
    graph_width: f32,
    columns: CommitColumns,
    shown: ShownColumns,
) -> f32 {
    (pane_width
        - 2.0 * (spacing::XXL + spacing::CELL_PADDING_X)
        - graph_width
        - size::COLUMN_GAP
        - shown.taken(columns)
        - SCROLL_BAR_ROOM)
        .max(0.0)
}

/// How wide `column` may get in a list `pane_width` wide: what the others
/// and the message, at its minimum, leave. Not below the narrowest column.
pub fn commit_column_max(
    pane_width: f32,
    graph_width: f32,
    columns: CommitColumns,
    shown: ShownColumns,
    column: CommitColumn,
) -> f32 {
    let without = match column {
        CommitColumn::Author => CommitColumns {
            author: 0,
            ..columns
        },
        CommitColumn::Date => CommitColumns { date: 0, ..columns },
        CommitColumn::Sha => CommitColumns { sha: 0, ..columns },
    };
    (commit_message_width(pane_width, graph_width, without, shown) - COMMIT_MESSAGE_MIN)
        .max(size::COLUMN_MIN)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GRAPH: f32 = 60.0;
    const STANDARD: CommitColumns = CommitColumns::STANDARD;

    #[test]
    fn a_wide_list_shows_everything() {
        let shown = ShownColumns::fitting(1200.0, GRAPH, STANDARD, true);
        assert_eq!(shown, ShownColumns::ALL);
    }

    #[test]
    fn a_column_may_grow_until_the_message_has_its_minimum() {
        let max = commit_column_max(
            1200.0,
            GRAPH,
            STANDARD,
            ShownColumns::ALL,
            CommitColumn::Author,
        );
        let wider = CommitColumns {
            author: max as u16,
            ..STANDARD
        };
        let message = commit_message_width(1200.0, GRAPH, wider, ShownColumns::ALL);
        assert!((message - COMMIT_MESSAGE_MIN).abs() < 1.0);
        assert_eq!(
            commit_column_max(100.0, GRAPH, STANDARD, ShownColumns::ALL, CommitColumn::Sha),
            size::COLUMN_MIN
        );
    }

    #[test]
    fn a_small_window_never_shows_the_sha() {
        let shown = ShownColumns::fitting(1200.0, GRAPH, STANDARD, false);
        assert_eq!(
            shown,
            ShownColumns {
                sha: false,
                ..ShownColumns::ALL
            }
        );
    }

    #[test]
    fn sha_goes_first_then_author_then_date() {
        let mut previous = ShownColumns::ALL;
        let mut seen = Vec::new();
        for width in (300..1200).rev() {
            let shown = ShownColumns::fitting(width as f32, GRAPH, STANDARD, true);
            if shown != previous {
                seen.push(shown);
                previous = shown;
            }
        }
        let expected = [
            (true, true, false),
            (false, true, false),
            (false, false, false),
        ];
        let got: Vec<_> = seen.iter().map(|s| (s.author, s.date, s.sha)).collect();
        assert_eq!(got, expected);
    }

    #[test]
    fn the_message_keeps_its_room_when_the_list_is_narrow() {
        let shown = ShownColumns::fitting(320.0, GRAPH, STANDARD, true);
        assert!(!shown.author && !shown.date && !shown.sha);
        assert!(commit_message_width(320.0, GRAPH, STANDARD, shown) >= 100.0);
    }

    #[test]
    fn a_shown_column_never_takes_the_message_below_its_minimum() {
        for width in 300..1600 {
            let pane = width as f32;
            let shown = ShownColumns::fitting(pane, GRAPH, STANDARD, true);
            let message = commit_message_width(pane, GRAPH, STANDARD, shown);
            let any = shown.author || shown.date || shown.sha;
            assert!(!any || message >= COMMIT_MESSAGE_MIN, "{pane}: {message}");
        }
    }

    #[test]
    fn the_narrowest_list_still_shows_the_date() {
        let min = commit_list_min(GRAPH);
        let shown = ShownColumns::fitting(min, GRAPH, STANDARD, true);
        assert!(shown.date && !shown.author && !shown.sha, "{min}");
        let message = commit_message_width(min, GRAPH, STANDARD, shown);
        assert!((message - COMMIT_MESSAGE_MIN).abs() < 1.0, "{message}");
    }
}

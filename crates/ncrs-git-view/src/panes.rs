//! The two bars of the tab, left and right of the commit list, and what the
//! panes at their sides may be.

use ncrs_ui_kit::git_columns::commit_list_min;
use ncrs_ui_kit::splitter::{Axis, Pane, PaneSide};
use ncrs_ui_kit::theme::size;

use crate::state::State;

/// The two bars: left of the commit list and right of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Split {
    Sidebar,
    Detail,
}

impl Split {
    /// Moving the pointer to the right makes the sidebar wider and the detail pane narrower.
    pub const fn grows_rightwards(self) -> bool {
        matches!(self, Self::Sidebar)
    }
}

/// The sizes the user dragged to, as the app remembers them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SavedPanes {
    pub sidebar: Option<u16>,
    pub detail: Option<u16>,
}

impl SavedPanes {
    pub const NONE: Self = Self {
        sidebar: None,
        detail: None,
    };
}

/// The width of the pane of the local changes and of a file's history: the
/// buttons of a file and the lines of a diff need the room.
pub const WIP_PANE: f32 = 520.0;

/// Below this window width the detail pane starts as wide as the sidebar
/// and the commit list drops its SHA column, so the message keeps its room.
pub const NARROW_WIDTH: f32 = 1400.0;

/// The commit list keeps this much while a side pane is dragged wider: enough to
/// tell commits apart by their message and their date, with a graph of three lanes.
pub const COMMIT_LIST_MIN: f32 = commit_list_min(ncrs_ui_kit::commit_graph::LANE_WIDTH * 3.0);
const SIDEBAR_MIN: f32 = 200.0;
const DETAIL_MIN: f32 = 280.0;

/// What the right side shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RightPane {
    Commit,
    /// The files of a diff that is not about the commit under the cursor.
    Files,
    /// What the chosen commit changed in the file of the history.
    History,
    Changes,
    Merge,
}

pub fn right_pane_of(state: &State) -> RightPane {
    if state.diff.is_some() {
        return if state.diff_has_own_list() {
            RightPane::Files
        } else {
            RightPane::Commit
        };
    }
    if state.history.is_some() {
        return RightPane::History;
    }
    if state.actions.merge.is_some() {
        return RightPane::Merge;
    }
    if state.changes_shown() {
        return RightPane::Changes;
    }
    RightPane::Commit
}

/// Everything the bounds of the two panes depend on.
#[derive(Debug, Clone, Copy)]
pub struct Layout {
    window_width: f32,
    saved: SavedPanes,
    right: RightPane,
    /// The sidebar as shown, the room the detail pane gets to share.
    sidebar_shown: f32,
}

impl Layout {
    pub fn of(state: &State, window_width: f32, saved: SavedPanes) -> Self {
        let mut layout = Self {
            window_width,
            saved,
            right: right_pane_of(state),
            sidebar_shown: 0.0,
        };
        layout.sidebar_shown = state
            .split
            .size_of(Split::Sidebar, layout.pane(Split::Sidebar));
        layout
    }

    fn detail_min(self) -> f32 {
        match self.right {
            RightPane::Changes | RightPane::History => WIP_PANE,
            RightPane::Commit | RightPane::Files | RightPane::Merge => DETAIL_MIN,
        }
    }

    pub fn pane(self, split: Split) -> Pane {
        let bars = 2.0 * size::SPLITTER;
        match split {
            Split::Sidebar => Pane {
                axis: Axis::Columns,
                side: PaneSide::Start,
                min: SIDEBAR_MIN,
                default: size::SIDE_PANE,
                room: self.window_width,
                // The sidebar leaves the detail pane its minimum, whatever it is
                // now: the detail pane in turn gives way to the sidebar.
                taken: bars + self.detail_min(),
                middle_min: COMMIT_LIST_MIN,
                saved: self.saved.sidebar,
            },
            Split::Detail => {
                let narrow = self.window_width < NARROW_WIDTH;
                let default = match self.right {
                    RightPane::Commit | RightPane::Files if narrow => size::SIDE_PANE,
                    _ => size::DETAIL_PANE,
                };
                Pane {
                    axis: Axis::Columns,
                    side: PaneSide::End,
                    min: self.detail_min(),
                    default,
                    room: self.window_width,
                    taken: bars + self.sidebar_shown,
                    middle_min: COMMIT_LIST_MIN,
                    saved: self.saved.detail,
                }
            }
        }
    }
}

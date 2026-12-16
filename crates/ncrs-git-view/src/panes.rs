//! The two bars of the tab, left and right of the commit list, and what the
//! panes at their sides may be.

use ncrs_ui_kit::action_rows::BANNER_HEIGHT;
use ncrs_ui_kit::git_columns::commit_list_min;
use ncrs_ui_kit::splitter::{Axis, Pane, PaneSide};
use ncrs_ui_kit::theme::{size, spacing};

use ncrs_i18n::Msg;

use crate::actions::ChangeSide;
use crate::message::Message;
use crate::state::State;

/// The bars: left of the commit list, right of it, and the two in the
/// changes pane (between the lists, above the commit box).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Split {
    Sidebar,
    Detail,
    Unstaged,
    CommitBox,
}

impl Split {
    /// The hint of the status bar while the bar has the keys: only the arrows that move it.
    pub const fn status_text(self) -> Msg {
        match self.axis() {
            Axis::Columns => Msg::SplitterStatus,
            Axis::Rows => Msg::SplitterStatusRows,
        }
    }

    pub const fn axis(self) -> Axis {
        match self {
            Self::Sidebar | Self::Detail => Axis::Columns,
            Self::Unstaged | Self::CommitBox => Axis::Rows,
        }
    }

    /// The side of the bar the pane it sizes lies on: the sidebar and the
    /// unstaged list lie before it, the others after it.
    pub const fn side(self) -> PaneSide {
        match self {
            Self::Sidebar | Self::Unstaged => PaneSide::Start,
            Self::Detail | Self::CommitBox => PaneSide::End,
        }
    }
}

/// The sizes the user dragged to, as the app remembers them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SavedPanes {
    pub sidebar: Option<u16>,
    pub detail: Option<u16>,
    pub unstaged: Option<u16>,
    pub commit_box: Option<u16>,
}

impl SavedPanes {
    pub const NONE: Self = Self {
        sidebar: None,
        detail: None,
        unstaged: None,
        commit_box: None,
    };
}

/// The width of the pane of the local changes and of a file's history: the
/// buttons of a file and the lines of a diff need the room.
pub const WIP_PANE: f32 = 544.0;

/// Below this window width the detail pane starts as wide as the sidebar
/// and the commit list drops its SHA column, so the message keeps its room.
pub const NARROW_WIDTH: f32 = 1400.0;

/// The commit list keeps this much while a side pane is dragged wider: enough to
/// tell commits apart by their message and their date, with a graph of three lanes.
pub const COMMIT_LIST_MIN: f32 = commit_list_min(ncrs_ui_kit::commit_graph::LANE_WIDTH * 3.0);
/// The head of the changes pane: padding around two lines (branch, summary). The view
/// gives each line this height, so the bars are sized by the same numbers.
pub const WIP_HEAD_LINE: f32 = size::ROW;
pub const WIP_HEAD: f32 = 2.0 * spacing::M + 2.0 * WIP_HEAD_LINE + spacing::XS;
/// A file row with its buttons.
pub const FILE_ROW: f32 = size::ROW_TALL;
/// The text field for the longer commit text is at least this high.
pub const COMMIT_BODY_MIN: f32 = 84.0;
/// The commit field of the title: its line and the padding the field keeps above and below.
pub const COMMIT_TITLE: f32 = ncrs_ui_kit::kit::FIELD_LINE_HEIGHT + 2.0 * spacing::XS;
/// The box: padding, then title, text, the two ticks and the button with a gap between each.
pub const COMMIT_FORM: f32 = 2.0 * spacing::M
    + 3.0 * spacing::M
    + COMMIT_TITLE
    + COMMIT_BODY_MIN
    + size::ROW_TALL
    + size::BUTTON;
/// The line that tells why nothing can be committed, with the gap before it.
pub const COMMIT_NOTE_LINE: f32 = size::ROW;
pub const COMMIT_NOTE: f32 = spacing::M + COMMIT_NOTE_LINE;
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
    /// The height the changes pane has below its head.
    changes_room: f32,
    unstaged_shown: f32,
    commit_shown: f32,
    unstaged_default: f32,
    commit_default: f32,
    both_open: bool,
    unstaged_open: bool,
}

/// How far down the body starts: the header, the gap below it and the banners.
pub fn body_top(state: &State) -> f32 {
    let banner = |present: bool| if present { BANNER_HEIGHT } else { 0.0 };
    size::PICKER_HEADER
        + spacing::HEAD_GAP
        + if state.actions.unavailable.is_some() {
            size::ROW
        } else {
            0.0
        }
        + banner(state.actions.merge.is_some())
        + banner(state.actions.notice.is_some())
}

impl Layout {
    pub fn of(state: &State, window: (f32, f32), saved: SavedPanes) -> Self {
        let (window_width, window_height) = window;
        let local = state.actions.local.as_ref();
        let rows = |count: usize| size::SECTION_HEAD + count.max(1) as f32 * FILE_ROW;
        let unstaged_open = local.is_some_and(|l| !l.folded.contains(&ChangeSide::Unstaged));
        let staged_open = local.is_some_and(|l| !l.folded.contains(&ChangeSide::Staged));
        let can_commit = local.is_some_and(|l| !l.staged.is_empty() || l.amend);
        let mut layout = Self {
            window_width,
            saved,
            right: right_pane_of(state),
            sidebar_shown: 0.0,
            changes_room: window_height - body_top(state) - size::STATUS_BAR - WIP_HEAD,
            unstaged_default: rows(local.map_or(0, |l| l.unstaged.len())),
            commit_default: COMMIT_FORM + if can_commit { 0.0 } else { COMMIT_NOTE },
            unstaged_shown: 0.0,
            commit_shown: 0.0,
            both_open: unstaged_open && staged_open,
            unstaged_open,
        };
        layout.commit_shown = layout.commit_default;
        layout.sidebar_shown = state
            .split
            .size_of(Split::Sidebar, layout.pane(Split::Sidebar));
        // The two heights limit each other: the unstaged list first, with the
        // commit box at its default, then the box, then the list again.
        layout.unstaged_shown = layout.unstaged_height(state);
        layout.commit_shown = state
            .split
            .size_of(Split::CommitBox, layout.pane(Split::CommitBox));
        layout.unstaged_shown = layout.unstaged_height(state);
        layout
    }

    fn unstaged_height(self, state: &State) -> f32 {
        if self.unstaged_open {
            state
                .split
                .size_of(Split::Unstaged, self.pane(Split::Unstaged))
        } else {
            size::SECTION_HEAD
        }
    }

    /// The height of the unstaged list while both lists are open.
    pub fn unstaged_height_shown(self) -> f32 {
        self.unstaged_shown
    }

    /// Whether the bar between the lists is there: not while one is folded.
    pub fn has_list_bar(self) -> bool {
        self.both_open
    }

    /// How much taller than its default the commit box is.
    pub fn commit_growth(self) -> f32 {
        (self.commit_shown - self.commit_default).max(0.0)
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
            Split::Unstaged => Pane {
                axis: Axis::Rows,
                side: PaneSide::Start,
                min: size::SECTION_HEAD + size::ROW,
                default: self.unstaged_default,
                room: self.changes_room,
                taken: 2.0 * size::SPLITTER + self.commit_shown,
                middle_min: size::MIDDLE_MIN_ROWS,
                saved: self.saved.unstaged,
            },
            Split::CommitBox => Pane {
                axis: Axis::Rows,
                side: PaneSide::End,
                min: self.commit_default,
                default: self.commit_default,
                room: self.changes_room,
                taken: 2.0 * size::SPLITTER + self.unstaged_shown,
                middle_min: size::MIDDLE_MIN_ROWS,
                saved: self.saved.commit_box,
            },
        }
    }
}

/// Only the keys of the page, the keys that act on a bar and what arrives on its own leave the
/// keys on a bar. Any other message is a click or an action, so the keys follow it; a list of
/// the clicks would miss the next button.
pub const fn takes_the_keys_back(message: &Message) -> bool {
    !matches!(
        message,
        Message::Up
            | Message::Down
            | Message::Left
            | Message::Right
            | Message::Enter
            | Message::Escape
            | Message::NextArea
            | Message::PreviousArea
            | Message::NextHunk
            | Message::PreviousHunk
            | Message::NextFile
            | Message::PreviousFile
            | Message::ViewFile
            | Message::Extend(_)
            | Message::MarkBranch
            | Message::MarkCommit
            | Message::HistoryKey
            | Message::BlameKey
            | Message::SyncMenuLetter(_)
            | Message::PickerEnterWithStash
            | Message::PickerNewBranch
            | Message::PickerSubmit
            | Message::Cleanup(_)
            | Message::Split(_)
            | Message::ColumnSplit(_)
            | Message::RefsLoaded(..)
            | Message::LogLoaded(..)
            | Message::DetailLoaded(..)
            | Message::WorkingLoaded(..)
            | Message::DiffLoaded(..)
            | Message::ContainingLoaded(..)
            | Message::ActionsLoaded(..)
            | Message::JobDone(_)
            | Message::RangeLoaded(..)
            | Message::ResetLossLoaded(..)
            | Message::CompareLoaded(..)
            | Message::HistoryLoaded(..)
            | Message::HistoryDiffLoaded(..)
            | Message::BlameLoaded(..)
            | Message::ChangeRowMeasured(_)
            | Message::CommitsScrolled(_)
            | Message::HistoryScrolled(_)
            | Message::BlameScrolled(_)
            | Message::CredentialAsked(_)
            | Message::BackgroundFetch
    )
}

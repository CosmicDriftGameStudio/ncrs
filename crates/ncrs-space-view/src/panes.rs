//! The bars of the Platz tab: left and right of the list in the decide pane, right of the list
//! of a result, and above the log. What the panes at their sides may be, the stops of Tab and
//! what the app is told to save.

use iced::{Size, Task};
use ncrs_ui_kit::page::tab_stops::TabStop;
use ncrs_ui_kit::splitter::{Axis, Pane, PaneSide, SplitMessage};
use ncrs_ui_kit::theme::size;

use crate::action::Action;
use crate::decide::DecideArea;
use crate::state::State;
use crate::update::Outcome;

/// The bars: right of the overview, left of the detail or Hermes pane, above the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Split {
    Side,
    Detail,
    Log,
}

impl Split {
    pub const fn axis(self) -> Axis {
        match self {
            Self::Side | Self::Detail => Axis::Columns,
            Self::Log => Axis::Rows,
        }
    }

    const fn side(self) -> PaneSide {
        match self {
            Self::Side => PaneSide::Start,
            Self::Detail | Self::Log => PaneSide::End,
        }
    }
}

/// The sizes the user dragged to, as the app remembers them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SavedPanes {
    pub side: Option<u16>,
    pub detail: Option<u16>,
    pub log: Option<u16>,
}

pub const SIDE_MIN: f32 = 200.0;
pub const DETAIL_MIN: f32 = 280.0;
pub const LOG_MIN: f32 = 96.0;

/// The height of the title line of the log panel with its rule.
pub const LOG_TITLE: f32 = 26.0;
/// The height of the head and the banner of a result together. The view gives them exactly this
/// room, so the page's sum below is what is drawn (`the_list_of_a_result_is_exactly_its_minimum…`
/// in `tests/snapshot.rs` measures it).
pub const RESULT_TOP: f32 = 101.0;
/// The height of the line under the list.
pub const LIST_FOOT: f32 = 26.0;
/// What the page keeps above the log besides the list: head, banner, column header with the rule
/// under it, and footer.
const ABOVE_LOG: f32 = RESULT_TOP + size::COLUMN_HEADER + 1.0 + LIST_FOOT;

/// Everything the bounds of the panes depend on.
#[derive(Debug, Clone, Copy)]
pub struct Layout {
    window: Size,
    saved: SavedPanes,
    /// The decide pane is up: the overview is a pane too.
    with_side: bool,
    /// The overview as shown, the room the detail pane gets to share.
    side_shown: f32,
}

impl Layout {
    pub fn of(state: &State, window: Size, saved: SavedPanes) -> Self {
        let mut layout = Self {
            window,
            saved,
            with_side: state.decide().is_some(),
            side_shown: 0.0,
        };
        if layout.with_side {
            layout.side_shown = state.split.size_of(Split::Side, layout.pane(Split::Side));
        }
        layout
    }

    pub fn pane(self, split: Split) -> Pane {
        let bars = if self.with_side { 2.0 } else { 1.0 } * size::SPLITTER;
        match split {
            Split::Side => Pane {
                axis: Axis::Columns,
                side: PaneSide::Start,
                min: SIDE_MIN,
                default: size::SIDE_PANE,
                room: self.window.width,
                // The overview leaves the detail pane its minimum, whatever it is now:
                // the detail pane in turn gives way to the overview.
                taken: bars + DETAIL_MIN,
                middle_min: size::MIDDLE_MIN_COLUMNS,
                saved: self.saved.side,
            },
            Split::Detail => Pane {
                axis: Axis::Columns,
                side: PaneSide::End,
                min: DETAIL_MIN,
                default: size::DETAIL_PANE,
                room: self.window.width,
                taken: bars + self.side_shown,
                middle_min: size::MIDDLE_MIN_COLUMNS,
                saved: self.saved.detail,
            },
            Split::Log => Pane {
                axis: Axis::Rows,
                side: PaneSide::End,
                min: LOG_MIN,
                default: size::LOG_PANEL_HEIGHT,
                room: self.window.height,
                taken: ABOVE_LOG + size::STATUS_BAR + LOG_TITLE + size::SPLITTER,
                middle_min: size::MIDDLE_MIN_ROWS,
                saved: self.saved.log,
            },
        }
    }
}

/// The size of a pane as shown now, also while its bar is dragged.
pub fn size_of(state: &State, window: Size, saved: SavedPanes, split: Split) -> f32 {
    let layout = Layout::of(state, window, saved);
    state.split.size_of(split, layout.pane(split))
}

/// The areas and the bars on the page now, in the order Tab visits them.
pub fn tab_stops(state: &State) -> Vec<TabStop<DecideArea, Split>> {
    let bar = |split: Split| TabStop::Bar(split, split.axis(), split.side());
    let list = TabStop::Area(DecideArea::List);
    if state.decide().is_some() {
        let side = TabStop::Area(DecideArea::Side);
        return vec![side, bar(Split::Side), list, bar(Split::Detail)];
    }
    if state.show_rules() || state.result().is_none() {
        return vec![list];
    }
    let mut stops = vec![list, bar(Split::Detail)];
    if !state.log_folded {
        stops.push(bar(Split::Log));
    }
    stops
}

/// Moves a bar, and tells the app what to save.
pub fn split(
    state: &mut State,
    message: SplitMessage<Split>,
    window: Size,
    saved: SavedPanes,
) -> Outcome {
    let layout = Layout::of(state, window, saved);
    let resized = state.split.update(message, |bar| layout.pane(bar));
    (
        Task::none(),
        resized.map(Action::PaneResized).into_iter().collect(),
    )
}

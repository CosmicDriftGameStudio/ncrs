//! The two handles of the page, between the top band and the rest and between
//! the side band and the tasks, and the stops Tab walks through.

use iced::Size;
use ncrs_ui_kit::splitter::{Axis, Pane, PaneSide};
use ncrs_ui_kit::theme::{size, spacing};

use crate::layout::{TOP_BAND_HEIGHT, TOP_BAND_MIN};
use crate::message::MonitorMessage;
use crate::state::State;

/// The two handles: under the top band and right of the side band.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Split {
    Side,
    Top,
}

impl Split {
    /// The hint of the status bar while the handle has the keys: only the arrows that move it.
    pub const fn status_text(self) -> ncrs_i18n::Msg {
        match self {
            Self::Side => ncrs_i18n::Msg::SplitterStatus,
            Self::Top => ncrs_i18n::Msg::SplitterStatusRows,
        }
    }
}

/// The sizes the user dragged to, as the app remembers them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SavedPanes {
    pub side: Option<u16>,
    pub top: Option<u16>,
}

/// What the network, drive and sensor rows need without cutting a column.
const SIDE_CONTENT_MIN: f32 = 420.0;
/// The side band keeps this much of the window until the window is wider.
const SIDE_CONTENT_MAX: f32 = 590.0;
const SIDE_CONTENT_SHARE: f32 = 0.34;

/// The side band is the drive-line wide only where the drive lines fit side by side.
pub const SIDE_WIDE_FROM: f32 = SIDE_CONTENT_MAX + 2.0 * spacing::PAGE_INSET;

/// Everything the bounds of the two panes depend on.
#[derive(Debug, Clone, Copy)]
pub struct Layout {
    window: Size,
    saved: SavedPanes,
}

impl Layout {
    pub fn new(window: Size, saved: SavedPanes) -> Self {
        Self { window, saved }
    }

    pub fn pane(self, split: Split) -> Pane {
        match split {
            Split::Side => Pane {
                axis: Axis::Columns,
                side: PaneSide::Start,
                min: SIDE_CONTENT_MIN + 2.0 * spacing::PAGE_INSET,
                default: (self.window.width * SIDE_CONTENT_SHARE)
                    .clamp(SIDE_CONTENT_MIN, SIDE_CONTENT_MAX)
                    + 2.0 * spacing::PAGE_INSET,
                room: self.window.width,
                taken: size::SPLITTER,
                middle_min: size::MIDDLE_MIN_COLUMNS,
                saved: self.saved.side,
            },
            Split::Top => Pane {
                axis: Axis::Rows,
                side: PaneSide::Start,
                min: TOP_BAND_MIN,
                default: TOP_BAND_HEIGHT,
                room: self.window.height - size::TITLE_BAR - size::STATUS_BAR,
                taken: size::SPLITTER,
                middle_min: size::MIDDLE_MIN_ROWS,
                saved: self.saved.top,
            },
        }
    }

    /// The width of the side band as shown now, also while its handle is dragged.
    pub fn side_width(self, state: &State) -> f32 {
        state.split.size_of(Split::Side, self.pane(Split::Side))
    }

    /// The width of the task table as shown now.
    pub fn tasks_width(self, state: &State) -> f32 {
        self.window.width - self.side_width(state) - size::SPLITTER - 2.0 * spacing::PAGE_INSET
    }

    /// The height of the top band as shown now, also while its handle is dragged.
    pub fn top_height(self, state: &State) -> f32 {
        state.split.size_of(Split::Top, self.pane(Split::Top))
    }
}

/// Where the keys are: the tasks, the drive list or one of the handles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stop {
    Tasks,
    Drives,
    Handle(Split),
}

/// Tab and Shift+Tab: the next stop among the tasks, the drives (when the page
/// lists any) and the two handles.
pub fn move_focus(state: &mut State, forwards: bool) {
    let mut stops = vec![Stop::Tasks];
    if state.drives_are_listed() {
        stops.push(Stop::Drives);
    }
    stops.extend([Stop::Handle(Split::Side), Stop::Handle(Split::Top)]);
    let now = match (state.bar_focus, state.drive_focus) {
        (Some(split), _) => Stop::Handle(split),
        (None, Some(_)) => Stop::Drives,
        (None, None) => Stop::Tasks,
    };
    let at = stops.iter().position(|stop| *stop == now).unwrap_or(0);
    let next = if forwards {
        (at + 1) % stops.len()
    } else {
        (at + stops.len() - 1) % stops.len()
    };
    state.bar_focus = None;
    state.drive_focus = None;
    match stops.get(next).copied().unwrap_or(Stop::Tasks) {
        Stop::Tasks => {}
        Stop::Drives => state.drive_focus = Some(0),
        Stop::Handle(split) => state.bar_focus = Some(split),
    }
}

/// Only the keys of the page, the keys that move a handle and what arrives on its own leave the
/// keys on a handle. Any other message is a click or an action, so the keys follow it; a list of
/// the clicks would miss the next button.
pub const fn takes_the_keys_back(message: &MonitorMessage) -> bool {
    use MonitorMessage as M;
    !matches!(
        message,
        M::Move(_)
            | M::PageMove(_)
            | M::First
            | M::Last
            | M::ShiftCommands(_)
            | M::Scroll(_)
            | M::Escape
            | M::NextStop
            | M::PreviousStop
            | M::Split(_)
            | M::DriveMove(_)
            | M::DriveOpen
            | M::Tick
            | M::MeasureAgain
            | M::Measured(..)
            | M::DrivesMeasured(_)
            | M::MeasureFailed(_)
            | M::Killed { .. }
            | M::FilterFocusChecked(_)
    )
}

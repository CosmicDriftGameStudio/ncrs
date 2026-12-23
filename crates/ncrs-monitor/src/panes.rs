//! The handles of the page: under the head, right of the column beside the list
//! and above the detail. And the stops Tab walks through.

use iced::Size;
use ncrs_ui_kit::splitter::{Axis, Pane, PaneSide};
use ncrs_ui_kit::theme::{size, spacing};

use crate::layout::{body_height, DETAIL_LINE, LIST_MIN, VERDICT_HEIGHT};
use crate::message::MonitorMessage;
use crate::state::State;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Split {
    Side,
    Top,
    Detail,
}

impl Split {
    /// The hint of the status bar while the handle has the keys: only the arrows that move it.
    pub const fn status_text(self) -> ncrs_i18n::Msg {
        match self {
            Self::Side => ncrs_i18n::Msg::SplitterStatus,
            Self::Top | Self::Detail => ncrs_i18n::Msg::SplitterStatusRows,
        }
    }
}

/// The sizes the user dragged to, as the app remembers them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SavedPanes {
    pub side: Option<u16>,
    pub top: Option<u16>,
    pub detail: Option<u16>,
}

/// The defaults are the design's, drawn at this window size; smaller windows
/// scale them down to a floor.
const DESIGN_WINDOW: Size = Size::new(1740.0, 1130.0);
const SIDE_DEFAULT: f32 = 560.0;
const SIDE_DEFAULT_LEAST: f32 = 440.0;
const TOP_DEFAULT: f32 = 256.0;
const TOP_DEFAULT_LEAST: f32 = 170.0;
const DETAIL_DEFAULT: f32 = 150.0;

/// Everything the bounds of the panes depend on.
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
        let under_verdict = body_height(self.window.height) - VERDICT_HEIGHT;
        match split {
            Split::Side => Pane {
                axis: Axis::Columns,
                side: PaneSide::Start,
                min: size::MIDDLE_MIN_COLUMNS,
                default: (self.window.width * SIDE_DEFAULT / DESIGN_WINDOW.width)
                    .clamp(SIDE_DEFAULT_LEAST, SIDE_DEFAULT)
                    .floor(),
                room: self.window.width,
                taken: size::SPLITTER,
                middle_min: size::MIDDLE_MIN_COLUMNS + 2.0 * spacing::PAGE_INSET,
                saved: self.saved.side,
            },
            Split::Top => Pane {
                axis: Axis::Rows,
                side: PaneSide::Start,
                min: size::MIDDLE_MIN_ROWS,
                default: (self.window.height * TOP_DEFAULT / DESIGN_WINDOW.height)
                    .clamp(TOP_DEFAULT_LEAST, TOP_DEFAULT)
                    .floor(),
                room: under_verdict,
                taken: size::SPLITTER,
                middle_min: LIST_MIN + DETAIL_LINE + 2.0 * spacing::PAGE_INSET,
                saved: self.saved.top,
            },
            Split::Detail => Pane {
                axis: Axis::Rows,
                side: PaneSide::End,
                min: size::MIDDLE_MIN_ROWS,
                default: DETAIL_DEFAULT,
                room: under_verdict
                    - self.pane(Split::Top).size()
                    - size::SPLITTER
                    - 2.0 * spacing::PAGE_INSET,
                taken: size::SPLITTER,
                middle_min: LIST_MIN,
                saved: self.saved.detail,
            },
        }
    }
}

/// Where the keys are: the list, the drive list or one of the handles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stop {
    List,
    Drives,
    Handle(Split),
}

/// Tab and Shift+Tab: the next stop among the list, the drives (when the page
/// lists any) and the handles; the detail has one only while it is more than a line.
pub fn move_focus(state: &mut State, forwards: bool, detail_has_handle: bool) {
    let mut stops = vec![Stop::List];
    if state.drives_are_listed() {
        stops.push(Stop::Drives);
    }
    stops.extend([Stop::Handle(Split::Side), Stop::Handle(Split::Top)]);
    if detail_has_handle {
        stops.push(Stop::Handle(Split::Detail));
    }
    let now = match (state.bar_focus, state.drive_focus) {
        (Some(split), _) => Stop::Handle(split),
        (None, Some(_)) => Stop::Drives,
        (None, None) => Stop::List,
    };
    let at = stops.iter().position(|stop| *stop == now).unwrap_or(0);
    let next = if forwards {
        (at + 1) % stops.len()
    } else {
        (at + stops.len() - 1) % stops.len()
    };
    state.bar_focus = None;
    state.drive_focus = None;
    match stops.get(next).copied().unwrap_or(Stop::List) {
        Stop::List => {}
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
            | M::LookBack(_)
            | M::Scroll(_)
            | M::Escape
            | M::NextStop
            | M::PreviousStop
            | M::Split(_)
            | M::DriveMove(_)
            | M::DriveOpen
            | M::Tick
            | M::Ended { .. }
            | M::FilterFocusChecked(_)
    )
}

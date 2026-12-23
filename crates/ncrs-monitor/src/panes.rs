//! The handles of the page: under the head, right of the column beside the list
//! and above the detail. And the stops Tab walks through.

use iced::Size;
use ncrs_ui_kit::page::tab_stops::TabStop;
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
    pub const fn axis(self) -> Axis {
        match self {
            Self::Side => Axis::Columns,
            Self::Top | Self::Detail => Axis::Rows,
        }
    }

    const fn side(self) -> PaneSide {
        match self {
            Self::Side | Self::Top => PaneSide::Start,
            Self::Detail => PaneSide::End,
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
                axis: split.axis(),
                side: split.side(),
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
                axis: split.axis(),
                side: split.side(),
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
                axis: split.axis(),
                side: split.side(),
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

/// What takes keys besides the handles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Area {
    List,
    Drives,
}

/// The stops of Tab: the list, the drives (when the page lists any) and the handles; the detail
/// has one only while it is more than a line. The App Store build draws neither list nor detail,
/// so no handle beside or between them; the list stays the stop where the arrows go through time.
pub fn tab_stops(
    state: &State,
    detail_has_handle: bool,
    sandboxed: bool,
) -> Vec<TabStop<Area, Split>> {
    let bar = |split: Split| TabStop::Bar(split, split.axis(), split.side());
    let stops = [
        Some(TabStop::Area(Area::List)),
        state
            .drives_are_listed()
            .then_some(TabStop::Area(Area::Drives)),
        (!sandboxed).then_some(bar(Split::Side)),
        Some(bar(Split::Top)),
        (detail_has_handle && !sandboxed).then_some(bar(Split::Detail)),
    ];
    stops.into_iter().flatten().collect()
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
            | M::Page(_)
            | M::Split(_)
            | M::DriveMove(_)
            | M::DriveOpen
            | M::Tick
            | M::Ended { .. }
            | M::FilterFocusChecked(_)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_reaches_only_the_handles_the_build_draws() {
        let bars = |sandboxed| -> Vec<Split> {
            tab_stops(&State::default(), true, sandboxed)
                .into_iter()
                .filter_map(|stop| match stop {
                    TabStop::Bar(split, ..) => Some(split),
                    TabStop::Area(_) => None,
                })
                .collect()
        };
        assert_eq!(bars(false), [Split::Side, Split::Top, Split::Detail]);
        assert_eq!(bars(true), [Split::Top]);
    }
}

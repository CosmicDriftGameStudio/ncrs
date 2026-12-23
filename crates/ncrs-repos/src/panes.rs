//! The two bars of the tab that lie between areas, left of the clean-up pane
//! and above the log, and what the areas at their sides may be.

use iced::Size;
use ncrs_ui_kit::page::tab_stops::TabStop;
use ncrs_ui_kit::splitter::{Axis, Pane, PaneSide};
use ncrs_ui_kit::theme::{size, spacing};

use crate::state::State;

/// The two bars: left of the clean-up pane and above the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Split {
    Cleanup,
    Log,
}

impl Split {
    pub const fn axis(self) -> Axis {
        match self {
            Self::Cleanup => Axis::Columns,
            Self::Log => Axis::Rows,
        }
    }

    pub const fn side(self) -> PaneSide {
        PaneSide::End
    }
}

/// The sizes the user dragged to, as the app remembers them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SavedPanes {
    pub cleanup: Option<u16>,
    pub log: Option<u16>,
}

/// The width the clean-up pane starts with.
pub const CLEANUP_DEFAULT: f32 = 560.0;
const CLEANUP_MIN: f32 = 360.0;
/// The log starts as one line and is never lower than that.
pub const LOG_MIN: f32 = size::HEADER;

/// Everything the bounds of the two panes depend on.
#[derive(Debug, Clone, Copy)]
pub struct Layout {
    window: Size,
    saved: SavedPanes,
    banner: bool,
    /// The clean-up pane as shown, with its bar.
    cleanup_room: Option<f32>,
    log_shown: Option<f32>,
}

impl Layout {
    pub fn of(state: &State, window: Size, saved: SavedPanes) -> Self {
        let mut layout = Self {
            window,
            saved,
            banner: state.run().is_some_and(crate::state::Run::is_finished),
            cleanup_room: None,
            log_shown: None,
        };
        layout.cleanup_room = state.cleanup.is_some().then(|| {
            state
                .panes
                .size_of(Split::Cleanup, layout.pane(Split::Cleanup))
                + size::SPLITTER
        });
        layout.log_shown = state
            .run()
            .map(|_| state.panes.size_of(Split::Log, layout.pane(Split::Log)));
        layout
    }

    /// What the clean-up pane and its bar take from the width, while it is open.
    pub const fn cleanup_room(self) -> Option<f32> {
        self.cleanup_room
    }

    /// The height of the log as shown, while a run has one.
    pub const fn log_shown(self) -> Option<f32> {
        self.log_shown
    }

    /// How far down the column head ends: the title, the bar of the actions,
    /// the banner of a finished run and the head of the columns.
    pub const fn list_top(self) -> f32 {
        size::HEADER
            + spacing::HEAD_GAP
            + size::HEADER
            + if self.banner {
                size::RESULT_BANNER
            } else {
                0.0
            }
            + size::COLUMN_HEADER
    }

    pub fn pane(self, split: Split) -> Pane {
        match split {
            Split::Cleanup => Pane {
                axis: Axis::Columns,
                side: PaneSide::End,
                min: CLEANUP_MIN,
                default: CLEANUP_DEFAULT,
                room: self.window.width,
                taken: size::SPLITTER,
                middle_min: crate::resize::list_min(),
                saved: self.saved.cleanup,
            },
            Split::Log => Pane {
                axis: Axis::Rows,
                side: PaneSide::End,
                min: LOG_MIN,
                default: LOG_MIN,
                room: self.window.height,
                taken: self.list_top() + size::STATUS_BAR + size::SPLITTER,
                middle_min: size::MIDDLE_MIN_ROWS,
                saved: self.saved.log,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Area {
    List,
    Cleanup,
}

/// Where Tab stops, in its order: the list, the bars that exist now, the clean-up pane.
pub fn tab_stops(state: &State) -> Vec<TabStop<Area, Split>> {
    let bar = |split: Split| TabStop::Bar(split, split.axis(), split.side());
    let has_pane = state.cleanup.is_some();
    let stops = [
        Some(TabStop::Area(Area::List)),
        has_pane.then_some(bar(Split::Cleanup)),
        state.run().map(|_| bar(Split::Log)),
        has_pane.then_some(TabStop::Area(Area::Cleanup)),
    ];
    stops.into_iter().flatten().collect()
}

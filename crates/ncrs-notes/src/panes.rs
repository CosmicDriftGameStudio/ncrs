//! The two bars of the tab, between the list and the note and between the
//! editor and the preview, and what the panes at their sides may be.

use iced::Task;
use ncrs_ui_kit::page::tab_stops::TabStop;
use ncrs_ui_kit::splitter::{Axis, Pane, PaneSide};
use ncrs_ui_kit::theme::size;

use crate::action::Action;
use crate::ctx::Ctx;
use crate::message::Message;
use crate::state::State;

/// The two bars: right of the list and left of the preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Split {
    Sidebar,
    Preview,
}

/// The parts of the tab that can have the keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Area {
    /// The tree, or the hits of the search.
    List,
    /// The note on the right, read or edited.
    Note,
}

/// Where Tab stops, from left to right.
pub fn tab_stops(state: &State, preview_is_shown: bool) -> Vec<TabStop<Area, Split>> {
    let mut stops = vec![
        TabStop::Area(Area::List),
        TabStop::Bar(Split::Sidebar, Axis::Columns, PaneSide::Start),
    ];
    if state.shown().is_some() {
        stops.push(TabStop::Area(Area::Note));
    }
    if state.editing() && preview_is_shown {
        stops.push(TabStop::Bar(Split::Preview, Axis::Columns, PaneSide::End));
    }
    stops
}

/// The sizes the user dragged to, as the app remembers them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SavedPanes {
    pub sidebar: Option<u16>,
    pub preview: Option<u16>,
}

/// From this width of the note pane the editor and the rendered note sit side by side.
pub const SPLIT_MIN_WIDTH: f32 = 1100.0;

const SIDEBAR_MIN: f32 = 200.0;
const PREVIEW_MIN: f32 = 320.0;

/// Everything the bounds of the two panes depend on.
#[derive(Debug, Clone, Copy)]
pub struct Layout {
    window_width: f32,
    saved: SavedPanes,
    /// The list as shown, the room the note pane gets.
    sidebar_shown: f32,
}

impl Layout {
    pub fn of(state: &State, window_width: f32, saved: SavedPanes) -> Self {
        let mut layout = Self {
            window_width,
            saved,
            sidebar_shown: 0.0,
        };
        layout.sidebar_shown = state
            .split
            .size_of(Split::Sidebar, layout.pane(Split::Sidebar));
        layout
    }

    /// The width of the note pane: what the list and its bar leave.
    pub fn note_width(self) -> f32 {
        self.window_width - self.sidebar_shown - size::SPLITTER
    }

    /// The editor has the rendered note beside it.
    pub fn preview_is_shown(self) -> bool {
        self.note_width() >= SPLIT_MIN_WIDTH
    }

    pub fn pane(self, split: Split) -> Pane {
        match split {
            Split::Sidebar => Pane {
                axis: Axis::Columns,
                side: PaneSide::Start,
                min: SIDEBAR_MIN,
                default: size::SIDE_PANE,
                room: self.window_width,
                taken: size::SPLITTER,
                middle_min: size::MIDDLE_MIN_COLUMNS,
                saved: self.saved.sidebar,
            },
            Split::Preview => {
                let room = self.note_width();
                Pane {
                    axis: Axis::Columns,
                    side: PaneSide::End,
                    min: PREVIEW_MIN,
                    default: ((room - size::SPLITTER) / 2.0).floor(),
                    room,
                    taken: size::SPLITTER,
                    middle_min: size::MIDDLE_MIN_COLUMNS,
                    saved: self.saved.preview,
                }
            }
        }
    }
}

/// The width of the list as shown now, also while its bar is dragged.
pub fn sidebar_width(state: &State, window_width: f32, saved: SavedPanes) -> f32 {
    let layout = Layout::of(state, window_width, saved);
    state
        .split
        .size_of(Split::Sidebar, layout.pane(Split::Sidebar))
}

/// The width of the rendered note beside the editor as shown now.
pub fn preview_width(state: &State, window_width: f32, saved: SavedPanes) -> f32 {
    let layout = Layout::of(state, window_width, saved);
    state
        .split
        .size_of(Split::Preview, layout.pane(Split::Preview))
}

/// Moves a bar, and tells the app what to save.
pub fn split(
    state: &mut State,
    message: ncrs_ui_kit::splitter::SplitMessage<Split>,
    ctx: &Ctx,
) -> (Task<Message>, Option<Action>) {
    let layout = Layout::of(state, ctx.window_width, ctx.panes);
    let resized = state.split.update(message, |bar| layout.pane(bar));
    (Task::none(), resized.map(Action::PaneResized))
}

//! The two bars of the tab, between the list and the note and between the
//! editor and the preview, and what the panes at their sides may be.

use iced::Task;
use ncrs_ui_kit::splitter::{Axis, Pane, PaneSide};
use ncrs_ui_kit::theme::size;

use crate::action::Action;
use crate::ctx::Ctx;
use crate::message::Message;
use crate::state::State;
use crate::view::EDITOR_ID;

/// The two bars: right of the list and left of the preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Split {
    Sidebar,
    Preview,
}

/// Where the keys are: in the tree, or on one of the bars (reached with Tab).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Focus {
    #[default]
    Tree,
    Bar(Split),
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

/// The bar a Tab moves on to, `None` for the way back to the tree.
fn bar_after(focus: Focus, preview: bool, forwards: bool) -> Focus {
    match (focus, forwards, preview) {
        (Focus::Tree, true, _) => Focus::Bar(Split::Sidebar),
        (Focus::Tree, false, true) => Focus::Bar(Split::Preview),
        (Focus::Tree, false, false) => Focus::Bar(Split::Sidebar),
        (Focus::Bar(Split::Sidebar), true, true) => Focus::Bar(Split::Preview),
        (Focus::Bar(Split::Sidebar), true, false) => Focus::Tree,
        (Focus::Bar(Split::Sidebar), false, _) => Focus::Tree,
        (Focus::Bar(Split::Preview), true, _) => Focus::Tree,
        (Focus::Bar(Split::Preview), false, _) => Focus::Bar(Split::Sidebar),
    }
}

/// Tab and Shift+Tab: the next stop among the tree and the bars.
pub fn move_focus(state: &mut State, ctx: &Ctx, forwards: bool) -> Task<Message> {
    let layout = Layout::of(state, ctx.window_width, ctx.panes);
    let preview = state.editing() && layout.preview_is_shown();
    state.focus = bar_after(state.focus, preview, forwards);
    keys_taken_or_given_back(state)
}

/// Where the keys are now: on a bar the text lets go of them, back from a bar
/// a note being edited gets its input focus again.
fn keys_taken_or_given_back(state: &State) -> Task<Message> {
    if state.focus == Focus::Tree && state.editing() {
        iced::widget::operation::focus(EDITOR_ID)
    } else {
        ncrs_ui_kit::focus::release_focus()
    }
}

/// Escape on a bar: back to the tree, or to the text of a note being edited.
pub fn leave_bar(state: &mut State) -> Task<Message> {
    state.focus = Focus::Tree;
    keys_taken_or_given_back(state)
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

/// Only the keys of the tree and of a bar and what arrives on its own leave the keys on a bar.
/// Any other message is a click or an action (a click into the editor too), so the keys follow
/// it; a list of the clicks would miss the next button.
pub fn takes_the_keys_back(message: &Message) -> bool {
    !matches!(
        message,
        Message::Up
            | Message::Down
            | Message::Left
            | Message::Right
            | Message::Enter
            | Message::Escape
            | Message::Split(_)
            | Message::NextStop
            | Message::PreviousStop
            | Message::DialogToggleFocus
            | Message::Tick(_)
            | Message::Loaded(_)
            | Message::Saved(..)
            | Message::SaveDue(_)
            | Message::FolderMade(_)
            | Message::LinksResolved(..)
            | Message::Unlocked(..)
            | Message::UnlockDenied(_)
            | Message::RecoveryReady(_)
            | Message::RecoveryDenied(_)
            | Message::Restored(..)
            | Message::SyncDone(_)
    )
}

//! The two bars of the tab that lie between areas, left of the clean-up pane
//! and above the log, and what the areas at their sides may be.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::Size;
use ncrs_ui_kit::splitter::{key_message, Axis, Pane, PaneSide, SplitMessage};
use ncrs_ui_kit::theme::{size, spacing};

use crate::cleanup::CleanupMessage;
use crate::message::Message;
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

/// What the banner of a finished run takes from the height.
const BANNER_HEIGHT: f32 = 36.0;
/// The note under the list; a run shows results there instead and has none.
pub const FOOTNOTE_HEIGHT: f32 = 30.0;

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
            + if self.banner { BANNER_HEIGHT } else { 0.0 }
            + size::COLUMN_HEADER
    }

    /// What lies under the list: the status bar, and the note or the log with its bar.
    pub fn below_list(self) -> f32 {
        let under = match self.log_shown {
            Some(log) => log + size::SPLITTER,
            None => FOOTNOTE_HEIGHT,
        };
        size::STATUS_BAR + under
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

/// The bars that exist now, in the order Tab walks them.
pub fn bars_of(state: &State) -> Vec<Split> {
    let mut bars = Vec::new();
    if state.cleanup.is_some() {
        bars.push(Split::Cleanup);
    }
    if state.run().is_some() {
        bars.push(Split::Log);
    }
    bars
}

/// The message of an arrow, Home or Shift+arrow while a bar has the keys.
/// The tab's key handler turns them into list messages; a bar takes them over.
pub fn bar_message(split: Split, message: &Message) -> Option<SplitMessage<Split>> {
    let (named, modifiers) = match message {
        Message::Left => (Named::ArrowLeft, Modifiers::empty()),
        Message::Right => (Named::ArrowRight, Modifiers::empty()),
        Message::Up => (Named::ArrowUp, Modifiers::empty()),
        Message::Down => (Named::ArrowDown, Modifiers::empty()),
        Message::ExtendUp => (Named::ArrowUp, Modifiers::SHIFT),
        Message::ExtendDown => (Named::ArrowDown, Modifiers::SHIFT),
        Message::ExtendLeft => (Named::ArrowLeft, Modifiers::SHIFT),
        Message::ExtendRight => (Named::ArrowRight, Modifiers::SHIFT),
        Message::First => (Named::Home, Modifiers::empty()),
        _ => return None,
    };
    key_message(
        split,
        split.axis(),
        split.side(),
        &Key::Named(named),
        modifiers,
    )
}

/// Only the keys of a bar, the login dialog over it and what arrives on its own leave the keys
/// on the bar. Any other message is a click or an action of the page itself, so the keys follow
/// it; a list of the clicks would miss the next button.
pub fn takes_the_keys_back(message: &Message) -> bool {
    let is_key_of_a_bar = is_idle_with_bar(message)
        || matches!(
            message,
            Message::Up
                | Message::Down
                | Message::Left
                | Message::Right
                | Message::ExtendUp
                | Message::ExtendDown
                | Message::ExtendLeft
                | Message::ExtendRight
                | Message::First
                | Message::SwitchFocus
                | Message::Escape
                | Message::Split(_)
                | Message::PaneSplit(_)
        );
    let comes_on_its_own = matches!(
        message,
        Message::Hovered(_)
            | Message::ListScrolled(_)
            | Message::Rescan
            | Message::Scanned(_)
            | Message::Learn(_)
            | Message::SummaryRead(..)
            | Message::CleanableRead(..)
            | Message::Tick
            | Message::Shown
            | Message::StepDone(..)
            | Message::CredentialAsked(_)
            | Message::CredentialTyped(..)
            | Message::CredentialSend(_)
            | Message::CredentialCancel(_)
            | Message::CloneDone(_)
            | Message::Cleanup(
                CleanupMessage::Scanned(..)
                    | CleanupMessage::Deleted(..)
                    | CleanupMessage::Undone(..)
            )
    );
    !is_key_of_a_bar && !comes_on_its_own
}

/// Keys of the list that do nothing while a bar has the keys, so that the
/// hidden cursor is not acted on (Enter would confirm a clean-up).
pub const fn is_idle_with_bar(message: &Message) -> bool {
    matches!(
        message,
        Message::Enter
            | Message::Mark
            | Message::MarkAll
            | Message::PageUp
            | Message::PageDown
            | Message::Last
            | Message::ToggleFavouriteAtCursor
            | Message::RemoveAtCursor
            | Message::OpenMenuKey
            | Message::ShowInFilesAtCursor
            | Message::OpenTerminalAtCursor
            | Message::CopyPathAtCursor
    )
}

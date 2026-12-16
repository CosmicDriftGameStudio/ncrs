//! The bars of the Platz tab: left and right of the list in the decide pane, right of the list
//! of a result, and above the log. What the panes at their sides may be, the keys on a bar and
//! what the app is told to save.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::{Size, Task};
use ncrs_ui_kit::splitter::{key_message, Axis, Pane, PaneSide, SplitMessage};
use ncrs_ui_kit::theme::size;

use crate::action::Action;
use crate::decide::DecideArea;
use crate::message::Message;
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
    const fn axis(self) -> Axis {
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

/// An arrow with Shift held: the big step of the bar that has the keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrow {
    Left,
    Right,
    Up,
    Down,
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
/// Where the rows of a result start.
// The column header is its height and the rule under it.
pub const RESULT_LIST_TOP: f32 = RESULT_TOP + size::COLUMN_HEADER + 1.0;
/// Where the rows start while a run goes on.
pub const RUN_LIST_TOP: f32 = 104.0;
/// The height of the line under the list.
pub const LIST_FOOT: f32 = 26.0;
/// What the page keeps above the log besides the list: head, banner, column header and footer.
const ABOVE_LOG: f32 = RESULT_LIST_TOP + LIST_FOOT;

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

/// The height of the open log panel with its bar, `0` while it is folded or there is none.
pub fn log_room(state: &State, window: Size, saved: SavedPanes) -> f32 {
    if state.result().is_none() {
        return 0.0;
    }
    if state.log_folded {
        return LOG_TITLE;
    }
    LOG_TITLE + size::SPLITTER + size_of(state, window, saved, Split::Log)
}

/// The bars on the page now, in the order Tab visits them.
pub fn visible_bars(state: &State) -> Vec<Split> {
    if state.decide().is_some() {
        return vec![Split::Side, Split::Detail];
    }
    if state.show_rules() || state.result().is_none() {
        return Vec::new();
    }
    let mut bars = vec![Split::Detail];
    if !state.log_folded {
        bars.push(Split::Log);
    }
    bars
}

impl State {
    /// Gives the keys to a bar, or takes them back. The areas of the decide pane then show no
    /// frame, so one thing at a time has the focus mark.
    pub(crate) fn set_bar(&mut self, bar: Option<Split>) {
        self.bar = bar;
        if let Some(pane) = self.decide.as_mut() {
            pane.bar_has_keys = bar.is_some();
        }
    }

    /// The bar that has the keys, when it is on the page.
    pub fn bar_in_focus(&self) -> Option<Split> {
        self.bar.filter(|bar| visible_bars(self).contains(bar))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stop {
    /// The page itself: the list, or in the decide pane one of its areas.
    Area(DecideArea),
    Bar(Split),
}

/// Tab and Shift+Tab: the next stop among the areas of the page and the bars.
pub fn move_stop(state: &mut State, forwards: bool) -> Outcome {
    let bars = visible_bars(state);
    let mut stops: Vec<Stop> = Vec::new();
    let current_area = match state.decide() {
        Some(pane) => {
            stops.extend([
                Stop::Area(DecideArea::Side),
                Stop::Area(DecideArea::List),
                Stop::Area(DecideArea::Detail),
            ]);
            pane.area()
        }
        None => {
            stops.push(Stop::Area(DecideArea::List));
            DecideArea::List
        }
    };
    stops.extend(bars.into_iter().map(Stop::Bar));
    let here = state
        .bar_in_focus()
        .map_or(Stop::Area(current_area), Stop::Bar);
    let at = stops.iter().position(|stop| *stop == here).unwrap_or(0);
    let count = stops.len();
    let next = if forwards {
        (at + 1) % count
    } else {
        (at + count - 1) % count
    };
    match stops.get(next).copied() {
        Some(Stop::Bar(bar)) => state.set_bar(Some(bar)),
        Some(Stop::Area(area)) => {
            state.set_bar(None);
            if let Some(pane) = state.decide.as_mut() {
                pane.area = area;
            }
        }
        None => {}
    }
    (Task::none(), Vec::new())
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

/// A key that reaches the page while a bar has the keys: arrows move the bar, Home sets it
/// back, Escape goes back to the page. Every other key does nothing, so that the hidden cursor
/// of the list is not acted on. `None` when no bar has the keys or the message is not a key.
pub fn bar_key(
    state: &mut State,
    message: &Message,
    window: Size,
    saved: SavedPanes,
) -> Option<Outcome> {
    let bar = state.bar_in_focus()?;
    let pressed = |named: Named, modifiers: Modifiers| {
        key_message(bar, bar.axis(), bar.side(), &Key::Named(named), modifiers)
    };
    let nudge = match message {
        Message::Escape => {
            state.set_bar(None);
            return Some((Task::none(), Vec::new()));
        }
        Message::Left => pressed(Named::ArrowLeft, Modifiers::empty()),
        Message::Right => pressed(Named::ArrowRight, Modifiers::empty()),
        Message::Up => pressed(Named::ArrowUp, Modifiers::empty()),
        Message::Down => pressed(Named::ArrowDown, Modifiers::empty()),
        Message::First => pressed(Named::Home, Modifiers::empty()),
        Message::BarCoarse(arrow) => pressed(
            match arrow {
                Arrow::Left => Named::ArrowLeft,
                Arrow::Right => Named::ArrowRight,
                Arrow::Up => Named::ArrowUp,
                Arrow::Down => Named::ArrowDown,
            },
            Modifiers::SHIFT,
        ),
        Message::Last
        | Message::PageUp
        | Message::PageDown
        | Message::Toggle
        | Message::Enter
        | Message::OpenMenuKey => None,
        _ => return None,
    };
    Some(match nudge {
        Some(step) => split(state, step, window, saved),
        None => (Task::none(), Vec::new()),
    })
}

/// Only the keys of a bar and what arrives on its own leave the keys on the bar. Any other
/// message is a click or an action of the page itself, so the keys follow it; a list of the
/// clicks would miss the next button.
pub fn takes_the_keys_back(message: &Message) -> bool {
    use crate::decide::DecideMessage;
    !matches!(
        message,
        Message::Up
            | Message::Down
            | Message::PageUp
            | Message::PageDown
            | Message::First
            | Message::Last
            | Message::Left
            | Message::Right
            | Message::Toggle
            | Message::Enter
            | Message::Escape
            | Message::OpenMenuKey
            | Message::BarCoarse(_)
            | Message::Split(_)
            | Message::NextStop
            | Message::PreviousStop
            | Message::ListScrolled(_)
            | Message::ScanProgress { .. }
            | Message::ScanFound { .. }
            | Message::Scanned { .. }
            | Message::RunProgress { .. }
            | Message::RunRow { .. }
            | Message::RunFinished(_)
            | Message::LogRead(_)
            | Message::Decide(
                DecideMessage::Loaded { .. } | DecideMessage::Trashed(_) | DecideMessage::Undone(_)
            )
    )
}

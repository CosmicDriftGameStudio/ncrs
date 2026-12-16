//! How large a pane may get and how far a drag or a key moves it.

use crate::theme::size;

/// What a press of an arrow key moves a pane by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// An arrow key.
    Fine,
    /// An arrow key with Shift.
    Coarse,
}

impl Step {
    pub const fn pixels(self) -> f32 {
        match self {
            Self::Fine => 16.0,
            Self::Coarse => 64.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Wider,
    Narrower,
}

/// Which way the panes lie.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    /// Side by side: the bar is vertical and a pane has a width.
    Columns,
    /// Above each other: the bar is horizontal and a pane has a height.
    Rows,
}

impl Axis {
    /// What the pane between two bars keeps at least.
    pub const fn middle_min(self) -> f32 {
        match self {
            Self::Columns => size::MIDDLE_MIN_COLUMNS,
            Self::Rows => size::MIDDLE_MIN_ROWS,
        }
    }
}

/// On which side of its bar a pane lies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaneSide {
    /// Before the bar (left, above): dragging to the right or down grows it.
    Start,
    /// Behind the bar (right, below): dragging to the right or down shrinks it.
    End,
}

/// One pane that has a bar: what it may be and what the user chose.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pane {
    pub axis: Axis,
    pub side: PaneSide,
    pub min: f32,
    pub default: f32,
    /// The whole length along the axis.
    pub room: f32,
    /// What the other panes and bars in the same row already take.
    pub taken: f32,
    /// What the pane between the bars keeps at least; [`Axis::middle_min`]
    /// unless the middle needs more.
    pub middle_min: f32,
    /// The size the user dragged to.
    pub saved: Option<u16>,
}

impl Pane {
    /// What the pane may grow to: the room the others leave, less what the
    /// middle keeps. A room too small for the minimum leaves the minimum.
    pub fn max(self) -> f32 {
        (self.room - self.taken - self.middle_min).max(self.min)
    }

    /// The left of two halves side by side with one bar between them: each
    /// keeps at least [`size::MIDDLE_MIN_COLUMNS`] and the default is half of
    /// what the bar leaves.
    pub fn left_half(window_width: f32, saved: Option<u16>) -> Self {
        Self {
            axis: Axis::Columns,
            side: PaneSide::Start,
            min: size::MIDDLE_MIN_COLUMNS,
            default: ((window_width - size::SPLITTER) / 2.0).floor(),
            room: window_width,
            taken: size::SPLITTER,
            middle_min: size::MIDDLE_MIN_COLUMNS,
            saved,
        }
    }

    /// A column of a list: at least [`size::COLUMN_MIN`], at most `max`, the
    /// room the list leaves it; there is no middle pane to keep.
    pub fn column(side: PaneSide, default: f32, saved: Option<u16>, max: f32) -> Self {
        Self {
            axis: Axis::Columns,
            side,
            min: size::COLUMN_MIN,
            default,
            room: max,
            taken: 0.0,
            middle_min: 0.0,
            saved,
        }
    }

    pub fn clamp(self, size: f32) -> f32 {
        size.clamp(self.min, self.max())
    }

    /// The size shown: the saved one, else the default, inside the bounds of
    /// the window as it is now. The saved size itself is never changed by it.
    pub fn size(self) -> f32 {
        self.clamp(self.saved.map_or(self.default, f32::from))
    }

    /// `size` moved by `delta` pixels in the direction the pointer went; a
    /// pane behind its bar shrinks when the pointer goes on.
    pub fn moved(self, from: f32, delta: f32) -> f32 {
        let signed = match self.side {
            PaneSide::Start => delta,
            PaneSide::End => -delta,
        };
        self.clamp(from + signed)
    }
}

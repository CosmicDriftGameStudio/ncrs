//! What a pane with a bar remembers while it is dragged, and what the bar
//! reports once the size has changed.

use iced::Point;

use super::pane::{Axis, Direction, Pane, Step};

/// What the bar and the layer over the view send.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SplitMessage<Id> {
    Pressed(Id),
    Hover(Id),
    Leave,
    /// A double click.
    Reset(Id),
    Nudge(Id, Step, Direction),
    /// The pointer moved while a bar is dragged.
    Moved(Point),
    Released,
    /// Escape while a bar is dragged: the pane goes back to the size it had.
    Cancelled,
}

/// A pane got another size; `None` means the default again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Resized<Id> {
    pub id: Id,
    pub size: Option<u16>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Drag<Id> {
    id: Id,
    pane: Pane,
    /// The size shown when the press began: a window made smaller since the
    /// size was saved starts the drag where the pane is, not where it was.
    shown: f32,
    origin: Option<f32>,
    current: f32,
    /// The last place the pointer was seen while dragging.
    pointer: Option<Point>,
}

/// The bars of one view: the one being dragged and the one under the pointer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplitState<Id> {
    drag: Option<Drag<Id>>,
    hovered: Option<Id>,
}

impl<Id> Default for SplitState<Id> {
    fn default() -> Self {
        Self {
            drag: None,
            hovered: None,
        }
    }
}

fn pixels(size: f32) -> u16 {
    size.round().clamp(0.0, f32::from(u16::MAX)) as u16
}

impl<Id: Copy + Eq> SplitState<Id> {
    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    pub fn is_dragged(&self, id: Id) -> bool {
        self.drag.is_some_and(|drag| drag.id == id)
    }

    pub fn is_hovered(&self, id: Id) -> bool {
        self.hovered == Some(id)
    }

    /// The axis of the pane being dragged, the size dragged to and where the
    /// pointer was last seen (`None` before the first move).
    pub(in crate::splitter) fn drag_in_view(&self) -> Option<(Axis, f32, Option<Point>)> {
        let drag = self.drag?;
        Some((drag.pane.axis, drag.current, drag.pointer))
    }

    /// The size of `pane` as shown: the one dragged to while its bar is dragged.
    pub fn size_of(&self, id: Id, pane: Pane) -> f32 {
        match self.drag {
            Some(drag) if drag.id == id => drag.current,
            _ => pane.size(),
        }
    }

    /// Takes a message of the bar. Answers only when a size changed: a drag
    /// when it ends, a key or a double click at once.
    pub fn update(
        &mut self,
        message: SplitMessage<Id>,
        pane_of: impl Fn(Id) -> Pane,
    ) -> Option<Resized<Id>> {
        match message {
            SplitMessage::Pressed(id) => {
                let pane = pane_of(id);
                let shown = pane.size();
                self.drag = Some(Drag {
                    id,
                    pane,
                    shown,
                    origin: None,
                    current: shown,
                    pointer: None,
                });
                None
            }
            SplitMessage::Hover(id) => {
                self.hovered = Some(id);
                None
            }
            SplitMessage::Leave => {
                self.hovered = None;
                None
            }
            SplitMessage::Reset(id) => {
                self.drag = None;
                pane_of(id).saved.map(|_| Resized { id, size: None })
            }
            SplitMessage::Nudge(id, step, direction) => {
                let pane = pane_of(id);
                let shown = pane.size();
                let delta = match direction {
                    Direction::Wider => step.pixels(),
                    Direction::Narrower => -step.pixels(),
                };
                let next = pane.clamp(shown + delta);
                (pixels(next) != pixels(shown)).then(|| Resized {
                    id,
                    size: Some(pixels(next)),
                })
            }
            SplitMessage::Moved(point) => {
                if let Some(drag) = self.drag.as_mut() {
                    drag.pointer = Some(point);
                    let along = match drag.pane.axis {
                        Axis::Columns => point.x,
                        Axis::Rows => point.y,
                    };
                    let origin = *drag.origin.get_or_insert(along);
                    drag.current = drag.pane.moved(drag.shown, along - origin);
                }
                None
            }
            SplitMessage::Cancelled => {
                self.drag = None;
                None
            }
            SplitMessage::Released => {
                let drag = self.drag.take()?;
                drag.origin?;
                (pixels(drag.current) != pixels(drag.shown)).then(|| Resized {
                    id: drag.id,
                    size: Some(pixels(drag.current)),
                })
            }
        }
    }
}

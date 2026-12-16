//! An area of a tab with a head over its content, spaced the same on every
//! tab: the edge of the area, the head, [`spacing::HEAD_GAP`], the content.
//! There is no rule between the head and the content: the distance is enough.

use iced::widget::{column, container};
use iced::{Element, Length, Padding};

use crate::theme::spacing;

/// What kind of area it is: a page is the whole tab or the main part of it, a
/// pane lies beside other panes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AreaKind {
    Page,
    Pane,
}

impl AreaKind {
    /// The distance between the edge of the area and its content.
    pub const fn inset(self) -> f32 {
        match self {
            Self::Page => spacing::PAGE_INSET,
            Self::Pane => spacing::PANE_INSET,
        }
    }
}

/// `head`, then `content`. The head is set in from the edges of the area. The
/// content gets the whole width and is told the margin it keeps inside itself
/// (`Padding` with the inset at the left, right and bottom): a scroll bar of
/// the content belongs at the edge of the area, not inside the margin.
pub fn titled_area<'a, M: 'a>(
    head: impl Into<Element<'a, M>>,
    content: impl FnOnce(Padding) -> Element<'a, M>,
    kind: AreaKind,
) -> Element<'a, M> {
    let inset = kind.inset();
    let head_row = container(head).padding(Padding {
        top: inset,
        right: inset,
        bottom: 0.0,
        left: inset,
    });
    let margin = Padding {
        top: spacing::HEAD_GAP,
        right: inset,
        bottom: inset,
        left: inset,
    };
    column![head_row, content(margin)]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

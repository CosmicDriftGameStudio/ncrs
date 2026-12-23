//! The regions of the page in pixels. The view gives them exactly these sizes;
//! the row count, the menu position and the data fetched for drawing are worked
//! out from the same numbers.

use iced::Size;
use ncrs_ui_kit::layout::ROW_HEIGHT;
use ncrs_ui_kit::theme::{size, spacing};

use crate::head_data::HeadRoom;
use crate::panes::{Layout, SavedPanes, Split};
use crate::state::State;
use crate::view::list;

/// App Store: the sandbox shows no other programs.
pub const SANDBOXED: bool = cfg!(feature = "sandbox");
pub const VERDICT_HEIGHT: f32 = 44.0;
/// Heading, switch and filter above the table.
pub const LIST_HEAD_HEIGHT: f32 = 28.0;
/// The head of the list, the column header and four rows.
pub const LIST_MIN: f32 = LIST_HEAD_HEIGHT + spacing::HEAD_GAP + 5.0 * ROW_HEIGHT;
/// The detail when it is not more than its first line.
pub const DETAIL_LINE: f32 = 36.0;
/// A page lower than this under its head opens with the detail as one line.
const DETAIL_OPENS_FROM: f32 = 480.0;

pub fn body_height(window_height: f32) -> f32 {
    window_height - size::TITLE_BAR - size::STATUS_BAR
}

#[derive(Debug, Clone, Copy)]
pub struct Areas {
    window: Size,
    head: f32,
    side: f32,
    /// The height of the detail, when it is more than one line.
    detail: Option<f32>,
}

impl Areas {
    /// The sizes as shown now, also while a handle is dragged.
    pub fn of(state: &State, window: Size, saved: SavedPanes) -> Self {
        let layout = Layout::new(window, saved);
        let shown = |split| state.split.size_of(split, layout.pane(split));
        let mut areas = Self {
            window,
            head: shown(Split::Top),
            side: shown(Split::Side),
            detail: None,
        };
        let detail = layout.pane(Split::Detail);
        let room = areas.inner_height() - LIST_MIN - size::SPLITTER;
        if state.detail_open && room >= detail.min {
            areas.detail = Some(shown(Split::Detail).min(room));
        }
        areas
    }

    /// Whether a page of this size starts with the full detail.
    pub fn opens_with_detail(self) -> bool {
        self.lower_height() >= DETAIL_OPENS_FROM
    }

    pub fn head_room(self) -> HeadRoom {
        if SANDBOXED {
            HeadRoom::from_bands(self.window.width, self.window.width / 2.0)
        } else {
            HeadRoom::from_bands(self.window.width, self.side)
        }
    }

    pub fn cpu_band(self) -> Size {
        Size::new(self.window.width, self.head)
    }

    fn lower_height(self) -> f32 {
        body_height(self.window.height) - VERDICT_HEIGHT - self.head - size::SPLITTER
    }

    /// Everything under the handle of the head.
    pub fn lower(self) -> Size {
        Size::new(self.window.width, self.lower_height())
    }

    pub fn side_band(self) -> Size {
        Size::new(self.side, self.lower_height())
    }

    fn inner_width(self) -> f32 {
        self.window.width - self.side - size::SPLITTER - 2.0 * spacing::PAGE_INSET
    }

    fn inner_height(self) -> f32 {
        self.lower_height() - 2.0 * spacing::PAGE_INSET
    }

    pub fn list(self) -> Size {
        let below = self
            .detail
            .map_or(DETAIL_LINE, |detail| detail + size::SPLITTER);
        Size::new(self.inner_width(), self.inner_height() - below)
    }

    /// The height of the detail's handle's pane; `None` while it is one line.
    pub fn detail_pane(self) -> Option<f32> {
        self.detail
    }

    pub fn detail(self) -> Size {
        Size::new(self.inner_width(), self.detail.unwrap_or(DETAIL_LINE))
    }

    pub fn visible_rows(self) -> usize {
        list::visible_rows(self.list().height)
    }

    /// From the top of the window to the first row of the list.
    pub fn rows_top(self) -> f32 {
        size::TITLE_BAR
            + VERDICT_HEIGHT
            + self.head
            + size::SPLITTER
            + spacing::PAGE_INSET
            + LIST_HEAD_HEIGHT
            + spacing::HEAD_GAP
            + ROW_HEIGHT
    }
}

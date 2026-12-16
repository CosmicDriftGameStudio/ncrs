//! The state the two panels share: both panels, which one is active, the
//! type-ahead prefix and the drag between the panels.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use iced::keyboard::Modifiers;
use iced::{mouse, Point};
use ncrs_core::PanelSide;

use crate::context_menu::ContextMenu;
use crate::folder_size::{FolderSizeRun, FolderSizes};
use crate::header_drag::HeaderPress;
use crate::header_menu::HeaderMenu;
use crate::mail_box::MailBox;
use crate::mail_origin::MailOrigins;
use crate::panel::PanelState;
use crate::panel_drag::{self, PanelDrag};
use crate::panes::Bar;
use crate::volumes::VolumeMenu;
use ncrs_ui_kit::column_header::HeaderDrag;
use ncrs_ui_kit::splitter::SplitState;

/// How long a typed character still belongs to the same prefix.
const TYPE_AHEAD_WINDOW: Duration = Duration::from_secs(1);

/// What has been typed to jump to an entry.
#[derive(Debug, Default)]
pub struct TypeAhead {
    prefix: String,
    last_typed: Option<Instant>,
}

impl TypeAhead {
    /// The prefix after `typed` arrives at `now`: it extends the previous one
    /// within the window and starts a new one after it.
    pub fn extend(&mut self, typed: &str, now: Instant) -> &str {
        let continues = self
            .last_typed
            .is_some_and(|last| now.saturating_duration_since(last) <= TYPE_AHEAD_WINDOW);
        if !continues {
            self.prefix.clear();
        }
        self.prefix.push_str(typed);
        self.last_typed = Some(now);
        &self.prefix
    }

    pub fn reset(&mut self) {
        self.prefix.clear();
        self.last_typed = None;
    }
}

#[derive(Debug)]
pub struct Panels {
    pub left: PanelState,
    pub right: PanelState,
    pub active: PanelSide,
    pub type_ahead: TypeAhead,
    /// A row is held with the left button; it is a drag once the pointer moved.
    pub drag: Option<PanelDrag>,
    /// The panel under the pointer, which is where a drag can be dropped.
    pub hovered: Option<PanelSide>,
    /// The folder sizes measured in this session.
    pub folder_sizes: FolderSizes,
    /// The "Compute folder sizes" run that is under way.
    pub folder_size_run: Option<FolderSizeRun>,
    pub folder_size_runs_started: u64,
    /// The context menu, while it is up.
    pub context_menu: Option<ContextMenu>,
    /// The drive menu, while it is up.
    pub volume_menu: Option<VolumeMenu>,
    /// A column title is held with the left button.
    pub header_press: Option<HeaderPress>,
    /// The menu of columns, while it is up.
    pub header_menu: Option<HeaderMenu>,
    /// The path as typed while the status bar's path field is being edited.
    pub path_field: Option<String>,
    /// Id of the latest path check; an older answer is ignored.
    pub path_check_id: u64,
    /// Number of the latest read for the drive menu; an older answer is ignored.
    pub volume_menu_request: u64,
    /// The folders pinned in the drive menu.
    pub favourites: Vec<PathBuf>,
    /// Which files came from a mail, as the app looked them up.
    pub mail_origins: MailOrigins,
    /// The box that answers "Show the mail" when the mail cannot just be opened.
    pub mail_box: Option<MailBox>,
    /// Where the pointer stood at the last key in the context menu. A hover
    /// from that same spot comes from the menu changing under a still
    /// pointer, not from the user, and must not move the highlight.
    pub menu_key_pointer: Option<Point>,
    /// The bar between the panels: the drag and the pointer on it.
    pub split: SplitState<Bar>,
}

impl Panels {
    pub fn new(left: PanelState, right: PanelState, active: PanelSide) -> Self {
        Self {
            left,
            right,
            active,
            type_ahead: TypeAhead::default(),
            drag: None,
            hovered: None,
            folder_sizes: FolderSizes::new(),
            folder_size_run: None,
            folder_size_runs_started: 0,
            context_menu: None,
            volume_menu: None,
            header_press: None,
            header_menu: None,
            path_field: None,
            path_check_id: 0,
            volume_menu_request: 0,
            favourites: Vec::new(),
            mail_origins: MailOrigins::default(),
            mail_box: None,
            menu_key_pointer: None,
            split: SplitState::default(),
        }
    }

    /// What the header of `side` draws of a title being dragged; `None` when
    /// the held title is in another panel or has not been moved yet.
    pub fn header_drag_view(&self, side: PanelSide) -> Option<HeaderDrag> {
        let held = self.header_press.filter(|press| press.side == side)?;
        held.view()
    }

    pub fn panel(&self, side: PanelSide) -> &PanelState {
        match side {
            PanelSide::Left => &self.left,
            PanelSide::Right => &self.right,
        }
    }

    pub fn panel_mut(&mut self, side: PanelSide) -> &mut PanelState {
        match side {
            PanelSide::Left => &mut self.left,
            PanelSide::Right => &mut self.right,
        }
    }

    pub fn active_panel(&self) -> &PanelState {
        self.panel(self.active)
    }

    pub fn active_panel_mut(&mut self) -> &mut PanelState {
        self.panel_mut(self.active)
    }

    /// Rows a page of this panel moves by: a hit list fits fewer, taller rows.
    pub fn visible_rows_of(&self, side: PanelSide, folder_rows: usize) -> usize {
        self.panel(side).rows_in_view(folder_rows)
    }

    /// A row dragged from the other panel is over `side`.
    pub fn drag_hovers_side(&self, side: PanelSide) -> bool {
        self.drag.is_some_and(|drag| {
            drag.is_dragging() && drag.source().other() == side && self.hovered == Some(side)
        })
    }

    /// A cursor only where a drag from a panel is over a panel; files held over
    /// the window from another app keep the OS cursor.
    pub fn drag_cursor(&self, side: PanelSide, modifiers: Modifiers) -> Option<mouse::Interaction> {
        let drag = self.drag.filter(|drag| drag.is_dragging())?;
        if self.hovered != Some(side) {
            return None;
        }
        if drag.source() == side {
            Some(mouse::Interaction::NoDrop)
        } else if panel_drag::move_modifier_held(modifiers) {
            Some(mouse::Interaction::Move)
        } else {
            Some(mouse::Interaction::Copy)
        }
    }
}

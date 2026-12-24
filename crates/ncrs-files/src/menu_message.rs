//! What the drive menu and the context menu of a panel row send to the app.

use std::path::PathBuf;

use ncrs_core::PanelSide;

use crate::{MailOrigin, VolumeFacts};

#[derive(Debug, Clone, PartialEq)]
pub enum MenuMessage {
    /// Alt+F1 or Alt+F2: choose the drive of that panel.
    VolumeMenu(PanelSide),
    /// What the drive menu lists has been read. Dropped when `request` is not
    /// the latest one.
    VolumeMenuFacts {
        request: u64,
        side: PanelSide,
        on_favourites: bool,
        facts: VolumeFacts,
    },
    /// The mount of a plugged-in drive ended: the mount point, or the text of
    /// the system. `from` is the folder `side` showed when the mount started.
    DeviceMounted {
        side: PanelSide,
        from: PathBuf,
        name: String,
        result: Result<PathBuf, String>,
    },
    /// The index answered which mail `path` came from; `None` when none.
    MailOriginFound {
        path: PathBuf,
        origin: Option<MailOrigin>,
    },
    /// Right click (or Ctrl+click on a Mac) on a row: open the menu at the pointer.
    ContextMenuAt {
        side: PanelSide,
        index: usize,
    },
    /// Shift+F10 or a tap of Option: open the menu at the cursor row, or close
    /// the open one.
    ContextMenuKey,
    ContextMenuMove(isize),
    ContextMenuFirst,
    ContextMenuLast,
    /// Enter or Space in the open menu: run the highlighted entry.
    ContextMenuActivate,
    /// A click on the entry at this index: run it.
    ContextMenuClick(usize),
    /// The pointer is over the entry at this index.
    ContextMenuHover(usize),
    ContextMenuClose,
    /// Right or Enter on the Hermes entry: open its submenu.
    ContextMenuOpenSub,
    /// Left: back from the submenu to the entry.
    ContextMenuCloseSub,
    /// The pointer is over the entry at this index of the submenu.
    ContextMenuSubHover(usize),
    /// A click on the entry at this index of the submenu: run it.
    ContextMenuSubClick(usize),
}

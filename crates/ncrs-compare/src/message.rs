use iced::mouse::ScrollDelta;
use ncrs_ui_kit::page::keys::PageKey;

use crate::core::{Compared, Direction};
use crate::scan::ScanError;
use crate::state::Line;

/// Everything the start dialog, the bar and the sync dialog send.
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    /// The key action and the command: opens the start dialog.
    Open,
    /// A press while a dialog is open.
    Key(PageKey),
    /// A click on a line of a dialog.
    Pressed(Line),
    /// The answer button of a dialog: starts the comparison, or the sync.
    Confirm,
    Cancel,
    /// A comparison ended; `generation` tells which one.
    Finished {
        generation: u64,
        result: Result<Box<Compared>, ScanError>,
    },
    ToggleOnlyDifferences,
    Again,
    /// The bar's button: ends the comparison.
    Done,
    OpenSync(Direction),
    ToggleDelete,
    SyncScrolled {
        deletions: bool,
        delta: ScrollDelta,
    },
    /// The panels moved, maybe out of the compared folders.
    PanelsChanged,
    /// The copy queue and the delete dialog have nothing left to do.
    /// `completed` is whether the copies ran to the end, without a cancel or
    /// an error; only then does the sync go on to delete.
    OpsIdle {
        completed: bool,
    },
}

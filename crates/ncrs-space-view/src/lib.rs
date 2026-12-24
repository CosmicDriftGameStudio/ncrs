//! The Platz tab: what takes the space on the drive, sorted into safe, merged
//! worktrees, what the user decides and what is in use. Nested TEA like the other
//! feature crates: `State`, `Message`, `update`, `view`.

mod action;
mod confirm;
mod ctx;
mod decide;
mod delete_flow;
mod keys;
mod message;
mod panes;
mod rows;
mod shortcuts;
mod skipped;
mod state;
mod tasks;
mod texts;
mod update;
mod view;

pub use action::Action;
pub use confirm::{ConfirmKind, ConfirmState, RunPlan};
pub use ctx::{Ctx, ViewCtx};
pub use decide::{
    DecideArea, DecideGroup, DecideGroupKind, DecideItem, DecideKey, DecideNotice, DecideReason,
    DecideState, DECIDE_LIST_ID,
};
pub use keys::{space_key, AppKey, KeyOverride, SpaceKeys, SpaceKeysError};
pub use message::{DecideTarget, Done, Finished, Message, Ui};
pub use panes::{size_of as pane_size, tab_stops, SavedPanes, Split};
pub use rows::{DisplayRow, RowKind, SpaceStop};
pub use shortcuts::{commands, message_of_command, Shortcut};
pub use skipped::skipped_lines;
pub use state::{Measuring, ResultState, RunStatus, Running, State};
pub use tasks::scan_once;
pub use update::{open, update, Outcome, LIST_ID};
pub use view::{tab_title, view};

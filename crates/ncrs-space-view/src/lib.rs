//! The Platz tab: what takes the space on the drive, sorted into safe, merged
//! worktrees, what the user decides and what is in use. Nested TEA like the other
//! feature crates: `State`, `Message`, `update`, `view`.

mod action;
mod confirm;
mod ctx;
mod decide;
mod delete_flow;
mod keys;
mod menu;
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
    DecideGroup, DecideGroupKind, DecideItem, DecideMessage, DecideNotice, DecideReason,
    DecideState, DECIDE_LIST_ID,
};
pub use keys::{space_key, AppKey, KeyMode, KeyOverride, SpaceKeys, SpaceKeysError};
pub use message::{DecideTarget, Finished, MenuEntry, Message};
pub use panes::{size_of as pane_size, Arrow, SavedPanes, Split, RESULT_LIST_TOP, RUN_LIST_TOP};
pub use rows::{DisplayRow, Item, RowKind};
pub use shortcuts::{commands, message_of_command, Shortcut};
pub use skipped::skipped_lines;
pub use state::{Measuring, ResultState, RunStatus, Running, State};
pub use tasks::scan_once;
pub use update::{open, update, Outcome, FILTER_ID, LIST_ID};
pub use view::{tab_title, view};

//! The context menu of a panel row: which entries it has and which are usable.

mod action;
mod hermes;
mod menu;

pub use action::{ContextAction, GROUPS};
pub use hermes::{HermesAction, HermesMenu};
pub use menu::{sub_height, ContextMenu, MenuEntry, SubChoice, SubEntry, SubmenuKind};

#[cfg(test)]
mod tests;

//! The file panels: their state, the messages they send, `update` and `view`,
//! the folders they were in, the drag between the panels
//! and the list of search hits a panel can show.

pub mod action;
#[cfg(test)]
mod column_grip_tests;
#[cfg(test)]
mod compare_column_ui_tests;
pub mod context_menu;
pub mod context_menu_flow;
pub mod context_menu_view;
pub mod ctx;
pub mod favourites;
pub mod favourites_bar;
pub mod folder_size;
pub mod folder_watch;
pub mod git_status;
#[cfg(test)]
mod git_status_tests;
#[cfg(test)]
mod go_to_path_tests;
pub mod header_drag;
pub mod header_menu;
pub mod hit_list;
pub mod hit_list_flow;
pub mod keys;
pub mod load_flow;
#[cfg(test)]
mod mail_board_tests;
pub mod mail_box;
pub mod mail_origin;
#[cfg(test)]
mod mail_snapshot_tests;
pub mod menu_message;
pub mod message;
pub mod name_match;
pub mod name_pattern;
pub mod open_flow;
pub mod open_plan;
pub mod panel;
pub mod panel_drag;
pub mod panel_history;
pub mod panel_totals;
pub mod panes;
pub mod path_field;
pub mod platform;
pub mod reload;
pub mod rename;
pub mod special_folders;
pub mod state;
pub mod typed_path_text;
pub mod update;
pub mod view;
pub mod volume_flow;
pub mod volumes;
pub mod volumes_view;

pub use action::Action;
pub use ctx::{ColumnSettings, Ctx, HermesCellOf, ViewCtx};
pub use favourites_bar::{FavouriteMenu, FavouritesBarMessage};
pub use header_menu::{header_menu_view, HeaderMenu};
pub use mail_box::{
    mail_box_view, MailBlock, MailBox, MailBoxMessage, MailDirection, MailStep, MailTrace,
};
pub use mail_origin::{MailFiled, MailOrigin, MailReceived, MailSent};
pub use menu_message::MenuMessage;
pub use message::PanelMessage;
pub use panes::Bar;
pub use state::Panels;
pub use update::update;
pub use view::view;
pub use volume_flow::{server_rows, VolumeFacts};

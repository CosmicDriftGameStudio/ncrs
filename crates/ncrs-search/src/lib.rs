//! The search: the file search engine, the filters over what the index found,
//! the state of the search view, its messages, `update` and `view`.

pub mod action;
pub mod ctx;
pub use ncrs_fs::search as engine;
pub mod filters;
pub mod keys;
pub mod message;
pub mod open;
pub mod state;
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
pub mod update;
pub mod view;
pub mod view_state;

pub use action::Action;
pub use ctx::{
    BlockedMailbox, Ctx, MailReading, SearchIndex, TogglePress, ToggleShortcuts, ViewCtx,
};
pub use keys::{search_key, SearchKey, SearchKeyFacts};
pub use message::SearchMessage;
pub use ncrs_fs::search::search_events;
pub use state::Search;
pub use update::{activates_panel, needs_keys, update};
pub use view::{cursor_hermes_note, field_id, title, title_at, view, NAMES_ID, QUERY_ID};

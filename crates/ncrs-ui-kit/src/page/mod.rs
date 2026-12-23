//! How every page of the app behaves: which keys reach it, how its list moves, marks and folds,
//! what the filter and the row menu do, and what a question answers. A page decides only what
//! [`list_page::Asked`] names.

pub mod keys;
pub mod list_model;
pub mod list_page;
pub mod question;
pub mod status_keys;
pub mod tab_stops;
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
pub mod view;

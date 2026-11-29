pub(in crate::app) mod acceptance_a;
pub(in crate::app) mod acceptance_a_cutouts;
pub(in crate::app) mod acceptance_a_first_sync;
pub(in crate::app) mod acceptance_a_main;
pub(in crate::app) mod acceptance_b;
pub(in crate::app) mod acceptance_b_activity;
pub(in crate::app) mod acceptance_b_search;
pub(in crate::app) mod acceptance_c;
pub(in crate::app) mod acceptance_c_after;
pub(in crate::app) mod acceptance_connect;
pub(in crate::app) mod acceptance_d;
pub(in crate::app) mod acceptance_learn;
pub(in crate::app) mod acceptance_watch;
mod app_fixtures;
mod app_helpers;
pub(in crate::app) mod fixed;
#[cfg(unix)]
mod hermes_acceptance;
mod hermes_pages_fixtures;
pub(in crate::app) mod mail_source;
pub(in crate::app) mod shots;
#[cfg(feature = "media-tools")]
mod shown_pages;

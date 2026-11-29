mod app_fixtures;
mod app_helpers;
pub(in crate::app) mod fixed;
#[cfg(unix)]
mod hermes_acceptance;
mod hermes_pages_fixtures;
pub(in crate::app) mod mail_source;
#[cfg(feature = "media-tools")]
mod shown_pages;

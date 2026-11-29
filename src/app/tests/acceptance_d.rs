//! Wave 9: the Platz boards of the designs as pictures of the whole window.

use crate::app::tests::support::acceptance_d::{
    confirm_app, decide_app, main_app, monitor_app, platz_app, result_app, rules_app, settings_app,
};
use crate::app::tests::support::shots::matches_snapshot;

#[tokio::test]
async fn space_overview() {
    let app = platz_app();
    matches_snapshot(&app, "acceptance_d_space_de");
}

#[tokio::test]
async fn space_confirm() {
    matches_snapshot(&confirm_app(), "acceptance_d_confirm_de");
}

#[tokio::test]
async fn space_result() {
    matches_snapshot(&result_app(), "acceptance_d_result_de");
}

#[tokio::test]
async fn space_decide() {
    matches_snapshot(&decide_app(), "acceptance_d_decide_de");
}

#[tokio::test]
async fn space_rules() {
    matches_snapshot(&rules_app(), "acceptance_d_rules_de");
}

#[tokio::test]
async fn space_settings() {
    matches_snapshot(&settings_app(), "acceptance_d_settings_de");
}

#[tokio::test]
async fn space_monitor() {
    matches_snapshot(&monitor_app(), "acceptance_d_monitor_de");
}

#[tokio::test]
async fn space_main() {
    matches_snapshot(&main_app(), "acceptance_d_main_de");
}

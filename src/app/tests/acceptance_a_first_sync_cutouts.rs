//! The cut-outs of the board FirstSync as whole windows: the Index page, the Activity page, the
//! read errors and the search, each while Privat reads its inbox for the first time.

use crate::app::tests::acceptance_a_main::{first_sync_app, first_sync_settings};
use crate::app::tests::settings_pages_tests::settle;
use crate::app::tests::support::acceptance_a_cutouts::{
    board_index, hermes_reading_mails_with_failure, mid_sync_accounts,
};
use crate::app::tests::support::acceptance_b::board_search;
use crate::app::tests::support::acceptance_b_activity::board_activity;
use crate::app::tests::support::shots::matches_snapshot;
use crate::app::*;
use crate::messages::SettingsFeature;

/// The attachment of Dr. Albers Praxis that cannot be read, with the sender the index gives for it.
fn read_failure_of_the_board(app: &mut App) {
    let now = app.wall_clock.now();
    app.hermes
        .filing_status
        .set_snapshot(hermes_reading_mails_with_failure(), now);
    app.hermes.filing_status.set_mail_senders(
        [(
            std::path::PathBuf::from("Befund_2026-11-20.pdf"),
            "Dr. Albers Praxis <praxis@albers.example>".to_owned(),
        )]
        .into(),
    );
}

/// The settings on `feature` while Privat reads, over the index of the board; the folder of the
/// index has to outlive the app.
fn first_sync_with_index(feature: SettingsFeature) -> (App, tempfile::TempDir) {
    let (folder, index) = board_index();
    let counts = index.hermes_counts().expect("counts");
    let mut app = first_sync_settings(feature);
    app.hermes.filing = Some(FilingModule::in_phase_over_index(Phase::Ready, index));
    app.hermes.filing_status.counts_arrived(Ok(counts));
    read_failure_of_the_board(&mut app);
    drop(
        app.update(Message::Settings(SettingsMessage::MailFactsLoaded(
            mid_sync_accounts(),
        ))),
    );
    (app, folder)
}

#[test]
fn first_sync_part_index_counts_the_mails_read_so_far() {
    let (app, _folder) = first_sync_with_index(SettingsFeature::Index);
    matches_snapshot(&app, "acceptance_mail_first_sync_index");
}

#[tokio::test]
async fn first_sync_part_activity_shows_the_sync_above_hermes_reading() {
    let (mut app, _folder) = first_sync_with_index(SettingsFeature::Servers);
    settle(
        &mut app,
        Message::Settings(SettingsMessage::Select(SettingsFeature::Activity)),
    )
    .await;
    app.refresh_activity_trouble();
    let page = app
        .hermes
        .activity
        .as_mut()
        .expect("the Activity page is up");
    page.loaded(board_activity().batches().to_vec());
    page.set_mail_sync(Some(ncrs_hermes_ui::activity_page::MailSyncLine {
        account_label: "Privat".to_owned(),
        done: 412,
        of: 2876,
        minutes_left: Some(6),
    }));
    matches_snapshot(&app, "acceptance_mail_first_sync_activity");
}

#[tokio::test]
async fn first_sync_part_read_errors_lists_the_attachment_that_cannot_be_read() {
    let (mut app, _folder) = first_sync_with_index(SettingsFeature::Servers);
    settle(
        &mut app,
        Message::Settings(SettingsMessage::Select(SettingsFeature::ReadErrors)),
    )
    .await;
    // Opening the page takes a fresh snapshot of the pipeline, which the fixture has none of.
    read_failure_of_the_board(&mut app);
    // The head of the group, then the file; a single file has no button for all.
    drop(app.update(Message::Settings(SettingsMessage::SetFocus(
        ncrs_settings::focus::Focus::in_rows(1),
    ))));
    matches_snapshot(&app, "acceptance_mail_first_sync_read_errors");
}

#[test]
fn first_sync_part_search_says_privat_is_not_read_to_the_end() {
    let mut app = first_sync_app();
    drop(app.update(Message::OpenSearch));
    app.home = std::path::PathBuf::from("/Users/marc");
    app.search.view = Some(board_search(&app.home));
    app.search.set_mail_unfinished(app.mail_first_sync_names());
    matches_snapshot(&app, "acceptance_mail_first_sync_search");
}

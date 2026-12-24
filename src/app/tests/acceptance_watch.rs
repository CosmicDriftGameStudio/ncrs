//! The board "Watch": the plan of all inboxes with the account that is locked out, and what the
//! mail list says about it. 1740×1130, German, Cosmic.

use super::support::acceptance_c::matches_board_snapshot;
use super::support::acceptance_watch::*;
use crate::messages::Message;
use ncrs_ui_kit::page::keys::PageKey;

#[tokio::test]
async fn watch_the_plan_of_all_inboxes() {
    let mut app = watch_app();
    app.filing_view
        .mail
        .as_mut()
        .unwrap()
        .select(super::support::acceptance_a::id(5));
    matches_board_snapshot(&app, "acceptance_watch_plan");
}

#[tokio::test]
async fn watch_the_run_asks_whether_a_rule_may_run_by_itself() {
    let mut app = watch_app();
    after_the_run(&mut app);
    matches_board_snapshot(&app, "acceptance_watch_ask_automatic");
}

#[tokio::test]
async fn watch_the_mail_list_says_what_waits_in_the_plan() {
    let app = list_app(super::support::acceptance_a::all_inboxes_board());
    matches_board_snapshot(&app, "acceptance_watch_list");
}

#[tokio::test]
async fn watch_the_mail_list_after_the_run_says_what_was_filed() {
    let mut app = list_app(source_after_the_run());
    tell_the_list_about_the_run(&mut app);
    matches_board_snapshot(&app, "acceptance_watch_list_after_run");
}

#[tokio::test]
async fn watch_a_run_of_the_plan_is_counted_in_the_mail_list() {
    let mut app = list_app(source_after_the_run());
    assert_eq!(app.mail.as_ref().unwrap().filed_by_plan(), None);
    tell_the_list_about_the_run(&mut app);
    let (count, _) = app.mail.as_ref().unwrap().filed_by_plan().unwrap();
    assert_eq!(count, 5);
}

#[tokio::test]
async fn watch_a_failed_send_shows_as_the_note_of_the_open_plan() {
    let mut app = watch_app();
    app.mail_source = Some(super::support::acceptance_a::all_inboxes_board().shared());
    app.mail.as_mut().unwrap().outbox.clear();
    drop(app.update(Message::FilingView(ncrs_filing_view::Message::Tick)));
    let session = app.filing_view.mail.as_ref().unwrap();
    assert!(session.unsent_drafts.is_empty());

    let answer = petersen_answer_not_sent();
    let mut form = answer.form;
    form.phase = ncrs_mail_view::ComposePhase::Editing;
    app.mail.as_mut().unwrap().compose = Some(form);
    drop(app.update_mail(ncrs_mail_view::Message::Compose(
        ncrs_mail_view::ComposeMessage::SendFinished(ncrs_mail_view::SendResult::NotSent {
            failure: ncrs_mail_view::SendFailureKind::PasswordRejected,
            draft: Some(ncrs_mail::DraftRef {
                folder: "Entwürfe".to_owned(),
                message_id: "draft@example.test".to_owned(),
            }),
        }),
    )));
    drop(app.update_mail(ncrs_mail_view::Message::key(PageKey::Escape)));
    drop(app.update(Message::FilingView(ncrs_filing_view::Message::Tick)));

    let after_tick = app.filing_view.mail.as_ref().unwrap();
    assert_eq!(
        after_tick
            .unsent_drafts
            .get(&super::support::acceptance_a::id(8)),
        Some(&"Entwürfe".to_owned())
    );
}

//! Esc on a new mail that did not go out must not drop it without asking.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod common;

use std::sync::Arc;

use ncrs_mail_view::{
    start_files, ComposeField, ComposeMessage, ComposePhase, Message, Scope, SendFailureKind,
    SendResult,
};

use common::{send, tab_on, Fake, INBOX, PRIVAT};

/// A new mail whose send failed; the server kept `draft_folder` as a draft, or nothing.
fn failed_new_mail(draft_folder: Option<&str>) -> ncrs_mail_view::State {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(
        Scope::Folder {
            account: PRIVAT.to_owned(),
            folder: INBOX.to_owned(),
        },
        &fake,
    );
    let path = std::env::temp_dir().join("ncrs-compose-unsent-new-mail.txt");
    std::fs::write(&path, "Bescheid").unwrap();
    let _focus = start_files(&mut state, vec![path], &ctx);
    send(
        &mut state,
        Message::Compose(ComposeMessage::Input(
            ComposeField::To,
            "a@b.example".to_owned(),
        )),
        &ctx,
    );
    send(&mut state, Message::Compose(ComposeMessage::Send), &ctx);
    send(
        &mut state,
        Message::Compose(ComposeMessage::SendFinished(SendResult::NotSent {
            failure: SendFailureKind::Unreachable("mail.example".to_owned()),
            draft_folder: draft_folder.map(str::to_owned),
        })),
        &ctx,
    );
    assert!(matches!(
        state.compose().unwrap().phase,
        ComposePhase::NotSent { .. }
    ));
    send(&mut state, Message::Escape, &ctx);
    state
}

#[test]
fn escape_on_a_new_mail_that_failed_to_send_and_left_no_draft_asks_before_it_is_lost() {
    let state = failed_new_mail(None);

    assert!(state.compose().unwrap().ask.is_some());
    assert!(state.outbox.is_empty());
}

#[test]
fn escape_on_a_new_mail_whose_draft_is_on_the_server_closes_it() {
    let state = failed_new_mail(Some("Drafts"));

    assert!(state.compose().is_none());
}

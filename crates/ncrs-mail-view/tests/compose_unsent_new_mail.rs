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

use ncrs_ui_kit::page::keys::PageKey;

use common::{key, send, tab_on, Fake, INBOX, PRIVAT};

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
            draft: draft_folder.map(|folder| ncrs_mail::DraftRef {
                folder: folder.to_owned(),
                message_id: "draft@example.test".to_owned(),
            }),
        })),
        &ctx,
    );
    assert!(
        matches!(state.compose().unwrap().phase, ComposePhase::NotSent { .. }),
        "the mail that failed to send stays open"
    );
    key(&mut state, PageKey::Escape, &ctx);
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

fn typed_form() -> (ncrs_mail_view::State, ncrs_mail_view::Ctx, Arc<Fake>) {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(
        Scope::Folder {
            account: PRIVAT.to_owned(),
            folder: INBOX.to_owned(),
        },
        &fake,
    );
    let path = std::env::temp_dir().join("ncrs-compose-draft-race.txt");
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
    (state, ctx, fake)
}

#[test]
fn a_draft_saved_for_older_text_neither_cleans_nor_closes_the_form() {
    let (mut state, ctx, _fake) = typed_form();
    let saved_revision = state.compose().unwrap().revision;
    let form_id = state.compose().unwrap().form_id;
    send(
        &mut state,
        Message::Compose(ComposeMessage::Input(
            ComposeField::Subject,
            "typed while the draft was on its way".to_owned(),
        )),
        &ctx,
    );
    send(
        &mut state,
        Message::Compose(ComposeMessage::DraftSaved {
            result: Ok(common::a_draft(1)),
            then_close: true,
            revision: saved_revision,
            form_id,
        }),
        &ctx,
    );

    let form = state.compose().unwrap();
    assert!(form.dirty);
    assert_eq!(form.subject, "typed while the draft was on its way");
}

#[test]
fn a_draft_saved_for_the_current_text_closes_the_form() {
    let (mut state, ctx, _fake) = typed_form();
    let revision = state.compose().unwrap().revision;
    let form_id = state.compose().unwrap().form_id;
    send(
        &mut state,
        Message::Compose(ComposeMessage::DraftSaved {
            result: Ok(common::a_draft(1)),
            then_close: true,
            revision,
            form_id,
        }),
        &ctx,
    );

    assert!(state.compose().is_none());
}

#[test]
fn a_draft_saved_for_a_form_that_is_gone_is_not_taken_by_the_next_form() {
    let (old_revision, old_form_id) = {
        let (old_state, _ctx, _fake) = typed_form();
        let old = old_state.compose().unwrap();
        (old.revision, old.form_id)
    };
    let (mut state, ctx, _fake) = typed_form();
    assert_ne!(state.compose().unwrap().form_id, old_form_id);
    send(
        &mut state,
        Message::Compose(ComposeMessage::DraftSaved {
            result: Ok(common::a_draft(1)),
            then_close: true,
            revision: old_revision,
            form_id: old_form_id,
        }),
        &ctx,
    );

    let form = state.compose().unwrap();
    assert_eq!(form.draft, None);
    assert!(form.dirty);
}

#[test]
fn nothing_typed_while_the_mail_is_going_out_changes_the_form() {
    let (mut state, ctx, _fake) = typed_form();
    send(&mut state, Message::Compose(ComposeMessage::Send), &ctx);
    assert!(matches!(
        state.compose().unwrap().phase,
        ComposePhase::Sending { .. }
    ));
    let before = state.compose().unwrap().revision;
    send(
        &mut state,
        Message::Compose(ComposeMessage::Input(
            ComposeField::Subject,
            "too late".to_owned(),
        )),
        &ctx,
    );

    let form = state.compose().unwrap();
    assert_eq!(form.revision, before);
    assert_eq!(form.subject, "");
}

fn failed_send_with(state: &mut ncrs_mail_view::State, ctx: &ncrs_mail_view::Ctx) {
    send(state, Message::Compose(ComposeMessage::Send), ctx);
    send(
        state,
        Message::Compose(ComposeMessage::SendFinished(SendResult::NotSent {
            failure: SendFailureKind::Unreachable("mail.example".to_owned()),
            draft: Some(common::a_draft(1)),
        })),
        ctx,
    );
}

#[test]
fn an_older_saved_draft_after_a_failed_send_does_not_hold_the_text_typed_since() {
    let (mut state, ctx, _fake) = typed_form();
    let revision = state.compose().unwrap().revision;
    let form_id = state.compose().unwrap().form_id;
    send(
        &mut state,
        Message::Compose(ComposeMessage::DraftSaved {
            result: Ok(common::a_draft(1)),
            then_close: false,
            revision,
            form_id,
        }),
        &ctx,
    );
    send(
        &mut state,
        Message::Compose(ComposeMessage::Input(
            ComposeField::Subject,
            "typed after the save".to_owned(),
        )),
        &ctx,
    );
    failed_send_with(&mut state, &ctx);
    key(&mut state, PageKey::Escape, &ctx);

    let form = state.compose().unwrap();
    assert!(form.ask.is_some());
    assert_eq!(form.draft, Some(common::a_draft(1)));
}

#[test]
fn a_saved_draft_of_an_unchanged_form_after_a_failed_send_closes_without_asking() {
    let (mut state, ctx, _fake) = typed_form();
    let revision = state.compose().unwrap().revision;
    let form_id = state.compose().unwrap().form_id;
    send(
        &mut state,
        Message::Compose(ComposeMessage::DraftSaved {
            result: Ok(common::a_draft(1)),
            then_close: false,
            revision,
            form_id,
        }),
        &ctx,
    );
    failed_send_with(&mut state, &ctx);
    key(&mut state, PageKey::Escape, &ctx);

    assert!(state.compose().is_none());
}

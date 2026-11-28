//! The mail form driven by hand against the fake source: a reply, files sent by mail, the
//! send and what comes of a refusal, the draft question.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod common;

use std::sync::Arc;

use ncrs_mail::SendFailure;
use ncrs_mail_view::{
    open_files, run_send, sending, start_files, Action, ComposeMessage, ComposePhase, Job, Message,
    Mode, Scope,
};

use common::{answer, ctx_of, read_current, send, tab_on, Fake, INBOX, PRIVAT};

fn privat_inbox() -> Scope {
    Scope::Folder {
        account: PRIVAT.to_owned(),
        folder: INBOX.to_owned(),
    }
}

fn type_into(
    state: &mut ncrs_mail_view::State,
    message: ComposeMessage,
    ctx: &ncrs_mail_view::Ctx,
) {
    send(state, Message::Compose(message), ctx);
}

fn a_file() -> std::path::PathBuf {
    let path = std::env::temp_dir().join("ncrs-compose-test-bescheid.txt");
    std::fs::write(&path, "Bescheid").unwrap();
    path
}

#[test]
fn a_reply_opens_the_form_with_the_sender_and_a_reply_subject() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    read_current(&mut state, &fake, &ctx);
    let subject = state.current().unwrap().subject.clone();
    send(&mut state, Message::Reply, &ctx);
    let form = state.compose().unwrap();
    assert_eq!(state.mode, Mode::Compose);
    assert!(form.to.contains("kontakt@example.test"));
    assert_eq!(form.subject, format!("Re: {subject}"));
    assert_eq!(form.account, PRIVAT);
}

#[test]
fn escape_on_an_untouched_form_closes_it_and_on_a_typed_one_asks() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    read_current(&mut state, &fake, &ctx);
    send(&mut state, Message::Reply, &ctx);
    send(&mut state, Message::Escape, &ctx);
    assert!(state.compose().is_none());
    assert_eq!(state.mode, Mode::List);
    send(&mut state, Message::Reply, &ctx);
    type_into(
        &mut state,
        ComposeMessage::Input(ncrs_mail_view::ComposeField::Subject, "x".to_owned()),
        &ctx,
    );
    send(&mut state, Message::Escape, &ctx);
    assert!(state.compose().unwrap().ask.is_some());
    type_into(&mut state, ComposeMessage::Discard, &ctx);
    assert!(state.compose().is_none());
}

#[test]
fn sending_files_goes_out_with_the_attachment_and_ends_sent() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    let _focus = start_files(&mut state, vec![a_file()], &ctx);
    type_into(
        &mut state,
        ComposeMessage::Input(
            ncrs_mail_view::ComposeField::To,
            "Steuerbüro Lange <kanzlei@lange.example>".to_owned(),
        ),
        &ctx,
    );
    type_into(&mut state, ComposeMessage::Send, &ctx);
    assert!(matches!(
        state.compose().unwrap().phase,
        ComposePhase::Sending { .. }
    ));
    let outgoing = sending(&state).unwrap();
    let finished = run_send(fake.as_ref(), &outgoing, |_, _| {});
    send(&mut state, finished, &ctx);
    assert!(matches!(
        state.compose().unwrap().phase,
        ComposePhase::Sent { .. }
    ));
    let sent = fake.sent.lock().unwrap();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].attachments.len(), 1);
    assert_eq!(sent[0].to[0].address, "kanzlei@lange.example");
}

#[test]
fn a_refused_mail_stays_in_the_form_and_can_be_sent_again() {
    let fake = Arc::new(Fake::crowded());
    *fake.send_failure.lock().unwrap() = Some(SendFailure::TooLarge);
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    let _focus = start_files(&mut state, vec![a_file()], &ctx);
    type_into(
        &mut state,
        ComposeMessage::Input(ncrs_mail_view::ComposeField::To, "a@b.example".to_owned()),
        &ctx,
    );
    type_into(&mut state, ComposeMessage::Send, &ctx);
    let outgoing = sending(&state).unwrap();
    let finished = run_send(fake.as_ref(), &outgoing, |_, _| {});
    send(&mut state, finished, &ctx);
    assert!(matches!(
        state.compose().unwrap().phase,
        ComposePhase::NotSent { .. }
    ));
    assert!(fake.sent.lock().unwrap().is_empty());
    assert!(state.compose().unwrap().is_open_for_edits());
}

#[test]
fn a_form_without_a_valid_recipient_is_not_sent() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    let _focus = start_files(&mut state, vec![a_file()], &ctx);
    type_into(&mut state, ComposeMessage::Send, &ctx);
    assert!(matches!(
        state.compose().unwrap().phase,
        ComposePhase::Editing
    ));
    assert!(state.failure().is_some());
}

#[test]
fn keeping_the_draft_saves_it_and_closes_the_form() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    let _focus = start_files(&mut state, vec![a_file()], &ctx);
    type_into(&mut state, ComposeMessage::Keep, &ctx);
    let outgoing = ncrs_mail::Outgoing {
        account: PRIVAT.to_owned(),
        to: Vec::new(),
        cc: Vec::new(),
        bcc: Vec::new(),
        subject: String::new(),
        text: String::new(),
        attachments: Vec::new(),
        in_reply_to: None,
        references: Vec::new(),
    };
    let actions = answer(
        &mut state,
        Job::Draft {
            outgoing,
            then_close: true,
        },
        &fake,
        &ctx,
    );
    assert!(actions.is_empty());
    assert!(state.compose().is_none());
    assert_eq!(fake.drafts.lock().unwrap().len(), 1);
}

#[test]
fn typing_an_address_asks_the_source_for_proposals() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    let _focus = start_files(&mut state, vec![a_file()], &ctx);
    type_into(
        &mut state,
        ComposeMessage::Input(ncrs_mail_view::ComposeField::To, "steu".to_owned()),
        &ctx,
    );
    answer(&mut state, Job::Suggest("steu".to_owned()), &fake, &ctx);
    assert_eq!(state.compose().unwrap().suggestions.len(), 1);
    type_into(&mut state, ComposeMessage::SuggestionPicked(0), &ctx);
    assert!(state
        .compose()
        .unwrap()
        .to
        .contains("kanzlei@lange.example"));
}

#[test]
fn hermes_text_asks_the_app_with_the_facts_of_the_form() {
    let fake = Arc::new(Fake::crowded());
    let ctx = ctx_of(&fake);
    let (mut state, _) = open_files(vec![a_file()], &ctx);
    let actions = send(
        &mut state,
        Message::Compose(ComposeMessage::HermesText),
        &ctx,
    );
    assert!(
        matches!(actions.as_slice(), [Action::AskHermesForText(facts)] if facts.attachment_names == ["ncrs-compose-test-bescheid.txt"])
    );
}

#[test]
fn the_proposals_close_when_the_address_is_typed_in_full_or_the_focus_moves_on() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    let _focus = start_files(&mut state, vec![a_file()], &ctx);
    type_into(
        &mut state,
        ComposeMessage::Input(ncrs_mail_view::ComposeField::To, "steu".to_owned()),
        &ctx,
    );
    answer(&mut state, Job::Suggest("steu".to_owned()), &fake, &ctx);
    assert_eq!(state.compose().unwrap().suggestions.len(), 1);
    type_into(
        &mut state,
        ComposeMessage::Input(ncrs_mail_view::ComposeField::Subject, "Hallo".to_owned()),
        &ctx,
    );
    assert!(state.compose().unwrap().suggestions.is_empty());

    type_into(
        &mut state,
        ComposeMessage::Input(
            ncrs_mail_view::ComposeField::To,
            "kanzlei@lange.example".to_owned(),
        ),
        &ctx,
    );
    answer(
        &mut state,
        Job::Suggest("kanzlei@lange.example".to_owned()),
        &fake,
        &ctx,
    );
    assert!(state.compose().unwrap().suggestions.is_empty());
}

#[test]
fn the_send_key_sends_from_the_text_too() {
    let keys = ncrs_mail_view::MailKeys::default();
    let command = if cfg!(target_os = "macos") {
        iced::keyboard::Modifiers::LOGO
    } else {
        iced::keyboard::Modifiers::CTRL
    };
    let mode = ncrs_mail_view::KeyMode {
        confirm_open: false,
        move_open: false,
        row_menu_open: false,
        boxes_open: false,
        compose_open: true,
        draft_ask_open: false,
        suggestions_open: false,
    };
    let pressed = ncrs_mail_view::mail_key(
        &keys,
        &iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter),
        command,
        mode,
    );
    assert_eq!(pressed, Some(Message::Compose(ComposeMessage::Send)));
}

#[test]
fn after_sending_a_reply_the_fields_are_read_only_and_the_sent_folder_is_one_key_away() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    read_current(&mut state, &fake, &ctx);
    send(&mut state, Message::Reply, &ctx);
    type_into(&mut state, ComposeMessage::Send, &ctx);
    let outgoing = sending(&state).unwrap();
    let finished = run_send(fake.as_ref(), &outgoing, |_, _| {});
    send(&mut state, finished, &ctx);
    let subject = state.compose().unwrap().subject.clone();
    assert!(state.compose().unwrap().is_sent());
    assert!(!state.compose().unwrap().is_open_for_edits());
    type_into(
        &mut state,
        ComposeMessage::Input(ncrs_mail_view::ComposeField::Subject, "changed".to_owned()),
        &ctx,
    );
    assert_eq!(state.compose().unwrap().subject, subject);
    type_into(&mut state, ComposeMessage::OpenSent, &ctx);
    assert!(state.compose().is_none());
    assert_eq!(
        state.scope(),
        &Scope::Folder {
            account: PRIVAT.to_owned(),
            folder: "Sent".to_owned()
        }
    );
}

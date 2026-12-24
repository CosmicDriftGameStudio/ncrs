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
    run_send, sending, start_files, ComposeMessage, ComposePhase, Job, Message, Mode, Scope,
};

use ncrs_ui_kit::page::keys::PageKey;

use common::{answer, key, read_current, send, tab_on, Fake, INBOX, PRIVAT};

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
    assert_eq!(form.to.len(), 1);
    assert_eq!(form.to[0].address, "kontakt@example.test");
    assert_eq!(form.subject, format!("Re: {subject}"));
    assert_eq!(form.account, PRIVAT);
}

#[test]
fn escape_on_an_untouched_form_closes_it_and_on_a_typed_one_asks() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    read_current(&mut state, &fake, &ctx);
    send(&mut state, Message::Reply, &ctx);
    key(&mut state, PageKey::Escape, &ctx);
    assert!(state.compose().is_none());
    assert_eq!(state.mode, Mode::List);
    send(&mut state, Message::Reply, &ctx);
    type_into(
        &mut state,
        ComposeMessage::Input(ncrs_mail_view::ComposeField::Subject, "x".to_owned()),
        &ctx,
    );
    key(&mut state, PageKey::Escape, &ctx);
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

    // Files for another mail while the sent one is on show: closing that form leads to the list.
    let _next = start_files(&mut state, vec![a_file()], &ctx);
    type_into(&mut state, ComposeMessage::Discard, &ctx);
    assert!(state.compose().is_none());
    assert_eq!(state.mode, Mode::List);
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
fn a_saved_draft_is_what_the_next_save_or_send_of_the_form_replaces() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    let _focus = start_files(&mut state, vec![a_file()], &ctx);
    type_into(
        &mut state,
        ComposeMessage::Input(ncrs_mail_view::ComposeField::To, "a@b.example".to_owned()),
        &ctx,
    );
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

    type_into(&mut state, ComposeMessage::Send, &ctx);
    let outgoing = sending(&state).unwrap();
    assert_eq!(outgoing.replaces_draft, Some(common::a_draft(1)));

    *fake.send_failure.lock().unwrap() = Some(SendFailure::TooLarge);
    let finished = run_send(fake.as_ref(), &outgoing, |_, _| {});
    send(&mut state, finished, &ctx);
    assert_eq!(state.compose().unwrap().draft, Some(common::a_draft(1)));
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
        replaces_draft: None,
    };
    let revision = state.compose().unwrap().revision;
    let form_id = state.compose().unwrap().form_id;
    let actions = answer(
        &mut state,
        Job::Draft {
            outgoing,
            then_close: true,
            revision,
            form_id,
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
        .iter()
        .any(|recipient| recipient.address == "kanzlei@lange.example"));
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
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    send(&mut state, Message::Reply, &ctx);
    let pressed = ncrs_mail_view::mail_key(
        &keys,
        &iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter),
        command,
        state.key_mode(),
        false,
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
    assert_eq!(state.compose().unwrap().drafts_hint(), "");
    assert_eq!(state.compose().unwrap().key_hint(), "");
    assert!(!state.compose().unwrap().is_open_for_edits());
    type_into(
        &mut state,
        ComposeMessage::Input(ncrs_mail_view::ComposeField::Subject, "changed".to_owned()),
        &ctx,
    );
    assert_eq!(state.compose().unwrap().subject, subject);
    let attached = state.compose().unwrap().attachments.len();
    type_into(&mut state, ComposeMessage::RemoveAttachment(0), &ctx);
    assert_eq!(state.compose().unwrap().attachments.len(), attached);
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

fn failed_reply(fake: &Arc<Fake>) -> (ncrs_mail_view::State, ncrs_mail_view::Ctx) {
    *fake.send_failure.lock().unwrap() = Some(SendFailure::TooLarge);
    let (mut state, ctx) = tab_on(privat_inbox(), fake);
    read_current(&mut state, fake, &ctx);
    send(&mut state, Message::Reply, &ctx);
    type_into(
        &mut state,
        ComposeMessage::Edited(iced::widget::text_editor::Action::Edit(
            iced::widget::text_editor::Edit::Paste(Arc::new("Vielen Dank, passt.".to_owned())),
        )),
        &ctx,
    );
    type_into(&mut state, ComposeMessage::Send, &ctx);
    let outgoing = sending(&state).unwrap();
    let finished = run_send(fake.as_ref(), &outgoing, |_, _| {});
    send(&mut state, finished, &ctx);
    assert!(
        matches!(state.compose().unwrap().phase, ComposePhase::NotSent { .. }),
        "a failed send stays open as not sent"
    );
    key(&mut state, PageKey::Escape, &ctx);
    (state, ctx)
}

#[test]
fn a_reply_that_failed_to_send_stays_in_the_outbox_and_the_mail_shows_the_box() {
    let fake = Arc::new(Fake::crowded());
    let (state, _ctx) = failed_reply(&fake);
    assert!(state.compose().is_none());
    assert_eq!(state.outbox.len(), 1);
    let words = ncrs_mail_view::outbox_words(&state, ncrs_i18n::Language::German).unwrap();
    assert!(words.headline.starts_with("Nicht gesendet: "));
    assert!(words.headline.contains("Entwurf bleibt"));
    assert!(words.reply_line.starts_with("Deine Antwort an "));
}

#[test]
fn send_again_from_the_box_sends_the_answer_and_empties_the_outbox() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = failed_reply(&fake);
    *fake.send_failure.lock().unwrap() = None;
    send(&mut state, Message::OutboxResend, &ctx);
    assert!(state.outbox.is_empty());
    assert!(state.compose().unwrap().is_sending());
    let outgoing = sending(&state).unwrap();
    assert!(outgoing.text.starts_with("Vielen Dank, passt."));
    let finished = run_send(fake.as_ref(), &outgoing, |_, _| {});
    send(&mut state, finished, &ctx);
    assert!(state.compose().unwrap().is_sent());
    assert!(state.outbox.is_empty());
    assert_eq!(fake.sent.lock().unwrap().len(), 1);
}

#[test]
fn open_draft_from_the_box_opens_the_form_with_the_text() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = failed_reply(&fake);
    send(&mut state, Message::OutboxOpenDraft, &ctx);
    let form = state.compose().unwrap();
    assert_eq!(state.mode, Mode::Compose);
    assert!(matches!(form.phase, ComposePhase::Editing));
    assert_eq!(form.text(), "Vielen Dank, passt.");
    assert!(state.outbox.is_empty());
}

#[test]
fn a_comma_or_enter_makes_a_chip_and_backspace_in_the_empty_input_takes_the_last_one_back() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    let _focus = start_files(&mut state, vec![a_file()], &ctx);
    let to = ncrs_mail_view::ComposeField::To;
    type_into(
        &mut state,
        ComposeMessage::Input(
            to,
            "Steuerbüro Lange <kanzlei@lange.example>, b@c.example, Mei".to_owned(),
        ),
        &ctx,
    );
    let with_chips = state.compose().unwrap();
    assert_eq!(with_chips.to.len(), 2);
    assert_eq!(with_chips.to[0].name.as_deref(), Some("Steuerbüro Lange"));
    assert_eq!(with_chips.to_input, "Mei");

    type_into(
        &mut state,
        ComposeMessage::Input(to, "d@e.example".to_owned()),
        &ctx,
    );
    type_into(&mut state, ComposeMessage::Submitted(to), &ctx);
    let with_three = state.compose().unwrap();
    assert_eq!(with_three.to.len(), 3);
    assert!(with_three.to_input.is_empty());

    type_into(&mut state, ComposeMessage::Input(to, String::new()), &ctx);
    let with_two = state.compose().unwrap();
    assert_eq!(
        with_two.to.len(),
        2,
        "Backspace in the empty input removes the last chip"
    );
    assert_eq!(with_two.to[1].address, "b@c.example");

    type_into(&mut state, ComposeMessage::RemoveRecipient(0), &ctx);
    assert_eq!(state.compose().unwrap().to.len(), 1);
}

#[test]
fn the_chips_and_the_typed_rest_all_go_out() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    let _focus = start_files(&mut state, vec![a_file()], &ctx);
    let to = ncrs_mail_view::ComposeField::To;
    type_into(
        &mut state,
        ComposeMessage::Input(to, "a@b.example, c@d.example".to_owned()),
        &ctx,
    );
    type_into(&mut state, ComposeMessage::Send, &ctx);
    let outgoing = sending(&state).unwrap();
    let addresses: Vec<&str> = outgoing
        .to
        .iter()
        .map(|recipient| recipient.address.as_str())
        .collect();
    assert_eq!(addresses, ["a@b.example", "c@d.example"]);
}

fn another_file() -> std::path::PathBuf {
    let path = std::env::temp_dir().join("ncrs-compose-test-anlage.txt");
    std::fs::write(&path, "Anlage").unwrap();
    path
}

#[test]
fn a_file_added_while_the_draft_is_saved_is_not_taken_as_saved() {
    let added = [
        ComposeMessage::AttachmentPicked(Some(another_file())),
        ComposeMessage::AttachFiles(vec![another_file()]),
    ];
    let by_mail = None;
    for message in added.into_iter().map(Some).chain([by_mail]) {
        let fake = Arc::new(Fake::crowded());
        let (mut state, ctx) = tab_on(privat_inbox(), &fake);
        let _focus = start_files(&mut state, vec![a_file()], &ctx);
        let revision = state.compose().unwrap().revision;
        let form_id = state.compose().unwrap().form_id;
        match message.clone() {
            Some(sent) => type_into(&mut state, sent, &ctx),
            None => drop(start_files(&mut state, vec![another_file()], &ctx)),
        }
        type_into(
            &mut state,
            ComposeMessage::DraftSaved {
                result: Ok(common::a_draft(1)),
                then_close: true,
                revision,
                form_id,
            },
            &ctx,
        );
        key(&mut state, PageKey::Escape, &ctx);
        let form = state.compose();
        assert!(
            form.is_some_and(|open| open.ask.is_some() && open.attachments.len() == 2),
            "Esc has to ask, added by {message:?}"
        );
    }
}

#[test]
fn nothing_changes_recipients_or_attachments_once_the_send_has_started() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    let _focus = start_files(&mut state, vec![a_file()], &ctx);
    type_into(
        &mut state,
        ComposeMessage::Input(ncrs_mail_view::ComposeField::To, "a@b.example".to_owned()),
        &ctx,
    );
    type_into(
        &mut state,
        ComposeMessage::Submitted(ncrs_mail_view::ComposeField::To),
        &ctx,
    );
    type_into(
        &mut state,
        ComposeMessage::Input(
            ncrs_mail_view::ComposeField::To,
            "kanzlei@lange.ex".to_owned(),
        ),
        &ctx,
    );
    answer(
        &mut state,
        Job::Suggest("kanzlei@lange.ex".to_owned()),
        &fake,
        &ctx,
    );
    assert_eq!(state.compose().unwrap().suggestions.len(), 1);
    type_into(&mut state, ComposeMessage::Send, &ctx);
    assert!(state.compose().unwrap().is_sending());

    type_into(&mut state, ComposeMessage::SuggestionPicked(0), &ctx);
    type_into(
        &mut state,
        ComposeMessage::Submitted(ncrs_mail_view::ComposeField::To),
        &ctx,
    );
    type_into(
        &mut state,
        ComposeMessage::AttachmentPicked(Some(another_file())),
        &ctx,
    );

    let form = state.compose().unwrap();
    assert_eq!(form.to.len(), 1, "recipients of the mail on its way");
    assert_eq!(form.attachments.len(), 1, "files of the mail on its way");
}

#[test]
fn files_sent_while_a_mail_goes_out_wait_and_a_sent_mail_makes_room_for_a_new_form() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    let _focus = start_files(&mut state, vec![a_file()], &ctx);
    type_into(
        &mut state,
        ComposeMessage::Input(ncrs_mail_view::ComposeField::To, "a@b.example".to_owned()),
        &ctx,
    );
    type_into(&mut state, ComposeMessage::Send, &ctx);
    let _refused = start_files(&mut state, vec![another_file()], &ctx);
    assert_eq!(state.compose().unwrap().attachments.len(), 1);
    assert!(state.notice().is_some(), "the refusal is said");

    let outgoing = sending(&state).unwrap();
    let finished = run_send(fake.as_ref(), &outgoing, |_, _| {});
    send(&mut state, finished, &ctx);
    assert!(state.compose().unwrap().is_sent());
    let _fresh = start_files(&mut state, vec![another_file()], &ctx);
    let form = state.compose().unwrap();
    assert!(!form.is_sent());
    assert!(form.to.is_empty());
    assert_eq!(form.attachments.len(), 1);
}

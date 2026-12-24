//! What the mail tab shows about Hermes' work and what it lets the user take back: the state
//! line, undo of delete and move, "Einsortieren…", images per sender, the sender in trouble,
//! files from the other panel.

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

use ncrs_mail_view::{
    Action, ComposeMessage, Job, MailEvent, Message, PickerPurpose, RowEntry, Scope, SourceError,
};

use ncrs_ui_kit::format::clock_minutes;
use ncrs_ui_kit::page::keys::PageKey;

use common::{
    answer, go_to, key, now, pick_entry, send, tab_on, Call, Fake, DOWN, INBOX, PRIVAT, TAB,
};

fn privat_inbox() -> Scope {
    Scope::Folder {
        account: PRIVAT.to_owned(),
        folder: INBOX.to_owned(),
    }
}

#[test]
fn a_filed_mail_shows_when_how_and_by_which_rule_it_was_filed() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    go_to(&mut state, 12, &fake, &ctx);
    let line = state.shown.state_line.clone();
    assert!(
        line.contains(&format!(" {}", clock_minutes(Some(now())))),
        "{line}"
    );
    assert!(
        line.contains("automatisch") && line.contains("Regel Stadtwerke"),
        "{line}"
    );
    assert!(state.shown.recognized_line.contains("Rechnung"));
    assert!(state.shown.attachment_targets[0].starts_with("Abgelegt → "));
}

#[test]
fn undo_after_a_delete_puts_the_mail_back_from_the_trash() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    go_to(&mut state, 5, &fake, &ctx);
    let mail = state.current().unwrap().reference();
    send(&mut state, Message::Delete, &ctx);
    key(&mut state, TAB, &ctx);
    send(&mut state, Message::ConfirmAccept, &ctx);
    answer(&mut state, Job::Delete(mail.clone()), &fake, &ctx);
    assert!(state.notice().unwrap().contains("Papierkorb"));
    let undo = state.undo.clone().unwrap();
    assert_eq!(undo.mails, vec![mail.clone()]);
    send(&mut state, Message::Undo, &ctx);
    assert!(state.undo.is_none());
    answer(
        &mut state,
        Job::Restore(mail.clone(), undo.now_in),
        &fake,
        &ctx,
    );
    assert_eq!(fake.calls().last(), Some(&Call::Restore(mail, None)));
    assert_eq!(state.notice(), Some("Zurückgelegt"));
}

#[test]
fn filing_marked_mails_moves_all_of_them_to_the_chosen_folder() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    go_to(&mut state, 2, &fake, &ctx);
    key(&mut state, PageKey::Space, &ctx);
    key(&mut state, DOWN, &ctx);
    key(&mut state, PageKey::Space, &ctx);
    key(&mut state, PageKey::Menu, &ctx);
    pick_entry(&mut state, RowEntry::File, &ctx);
    send(&mut state, Message::MenuChoice(1), &ctx);
    let mails = match &state.move_picker().unwrap().purpose {
        PickerPurpose::Move(mails) => mails.clone(),
        other => panic!("{other:?}"),
    };
    assert!(!mails.is_empty());
    send(
        &mut state,
        Message::MenuPicked("Rechnungen".to_owned()),
        &ctx,
    );
    for mail in &mails {
        answer(
            &mut state,
            Job::Move(mail.clone(), "Rechnungen".to_owned()),
            &fake,
            &ctx,
        );
    }
    let moved: Vec<_> = fake
        .calls()
        .into_iter()
        .filter(|call| matches!(call, Call::Move(_, folder) if folder == "Rechnungen"))
        .collect();
    assert_eq!(moved.len(), mails.len());
    assert!(state.notice().unwrap().starts_with("2 einsortiert"));
}

#[test]
fn allowing_images_always_remembers_the_sender_and_asks_the_app_to_write_it() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    go_to(&mut state, 1, &fake, &ctx);
    let actions = send(&mut state, Message::LoadImagesAlways, &ctx);
    assert_eq!(
        actions,
        vec![Action::AllowImagesFrom("kontakt@example.test".to_owned())]
    );
    assert_eq!(state.images_always, vec!["kontakt@example.test".to_owned()]);
}

#[test]
fn an_account_in_trouble_cannot_be_chosen_as_sender() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    send(
        &mut state,
        Message::Event(MailEvent::Failed {
            account: common::GMAIL.to_owned(),
            error: SourceError::PasswordRejected,
        }),
        &ctx,
    );
    send(&mut state, Message::Reply, &ctx);
    send(
        &mut state,
        Message::Compose(ComposeMessage::FromChosen(common::GMAIL.to_owned())),
        &ctx,
    );
    assert_eq!(state.compose().unwrap().account, PRIVAT);
}

#[test]
fn files_from_the_other_panel_are_attached_to_the_open_form() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    send(&mut state, Message::Reply, &ctx);
    let path = std::env::temp_dir().join("ncrs-attach-from-panel.txt");
    std::fs::write(&path, "Beleg").unwrap();
    send(
        &mut state,
        Message::Compose(ComposeMessage::AttachFiles(vec![path.clone()])),
        &ctx,
    );
    assert_eq!(state.compose().unwrap().attachments.len(), 1);
    assert_eq!(state.compose().unwrap().attachments[0].path, path);
}

#[test]
fn a_file_attached_with_f5_says_so_and_takes_the_folder_the_index_names() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    send(&mut state, Message::Reply, &ctx);
    let path = std::env::temp_dir().join("ncrs-attach-f5-note.txt");
    std::fs::write(&path, "Beleg").unwrap();
    send(
        &mut state,
        Message::Compose(ComposeMessage::AttachFiles(vec![path.clone()])),
        &ctx,
    );
    assert!(state.compose().unwrap().attachments[0].by_f5);
    assert_eq!(state.compose().unwrap().attachments[0].filed_in, None);
    send(
        &mut state,
        Message::Compose(ComposeMessage::FiledIn(vec![(
            path,
            "Rechnungen".to_owned(),
        )])),
        &ctx,
    );
    assert_eq!(
        state.compose().unwrap().attachments[0].filed_in.as_deref(),
        Some("Rechnungen")
    );
}

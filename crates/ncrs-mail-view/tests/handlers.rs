//! The mail tab driven by hand against a source without a server: cursor, reading big, the
//! delete question, mails the server lost, accounts in trouble.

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
    open_reading, run_job, Action, Failure, Job, MailRef, Message, RowEntry, Scope, SourceError,
};

use common::{
    all_inboxes, answer, ctx_of, go_to, id, index_of, read_current, send, tab_on, Call, Fake,
    FIRMA, GMAIL, INBOX, PRIVAT,
};

fn privat_inbox() -> Scope {
    Scope::Folder {
        account: PRIVAT.to_owned(),
        folder: INBOX.to_owned(),
    }
}

#[test]
fn all_inboxes_merges_the_inboxes_newest_first() {
    let fake = Arc::new(Fake::crowded());
    let (state, _) = all_inboxes(&fake);
    assert_eq!(state.items().len(), 45 + 18 + 5);
    let dates: Vec<_> = state.items().iter().map(|mail| mail.sent_at).collect();
    assert!(dates.windows(2).all(|pair| pair.first() >= pair.last()));
    assert!(state.items().iter().any(|mail| mail.account == GMAIL));
}

#[test]
fn cursor_moves_reads_the_mail_and_stops_at_the_ends() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    assert_eq!(state.cursor(), 0);
    send(&mut state, Message::Up, &ctx);
    assert_eq!(state.cursor(), 0);
    send(&mut state, Message::Down, &ctx);
    send(&mut state, Message::Down, &ctx);
    assert_eq!(state.cursor(), 2);
    send(&mut state, Message::Last, &ctx);
    assert_eq!(state.cursor(), 44);
    send(&mut state, Message::Down, &ctx);
    assert_eq!(state.cursor(), 44);
    send(&mut state, Message::First, &ctx);
    assert_eq!(state.cursor(), 0);
}

#[test]
fn enter_and_double_click_ask_the_app_for_the_big_tab() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    let first = state.current().unwrap().reference();
    assert_eq!(
        send(&mut state, Message::Enter, &ctx),
        vec![Action::OpenBig(first)]
    );
    let third = state.items()[2].reference();
    assert_eq!(
        send(&mut state, Message::RowOpened(2), &ctx),
        vec![Action::OpenBig(third)]
    );
}

#[test]
fn reading_big_goes_to_the_next_and_the_previous_mail() {
    let fake = Arc::new(Fake::crowded());
    let ctx = ctx_of(&fake);
    let (mut state, _task) = open_reading(
        MailRef {
            id: id(2),
            account: PRIVAT.to_owned(),
            folder: INBOX.to_owned(),
        },
        &ctx,
    );
    answer(&mut state, Job::Boxes, &fake, &ctx);
    let list = ncrs_mail_view::list_job(&state);
    answer(&mut state, list, &fake, &ctx);
    assert!(state.is_reading());
    let start = index_of(&state, 2);
    assert_eq!(state.cursor(), start);
    send(&mut state, Message::NextMail, &ctx);
    assert_eq!(state.cursor(), start + 1);
    send(&mut state, Message::PreviousMail, &ctx);
    send(&mut state, Message::PreviousMail, &ctx);
    assert_eq!(state.cursor(), start - 1);
}

#[test]
fn delete_asks_first_and_cancel_leaves_everything() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    send(&mut state, Message::Delete, &ctx);
    let ask = state.confirm().unwrap();
    assert_eq!(ask.account_label, "Privat");
    send(&mut state, Message::ConfirmCancel, &ctx);
    assert!(state.confirm().is_none());
    send(&mut state, Message::Delete, &ctx);
    send(&mut state, Message::ConfirmEnter, &ctx);
    assert!(
        state.confirm().is_none(),
        "Enter on the default button cancels"
    );
    assert!(fake.calls().is_empty());
    assert_eq!(state.items().len(), 45);
}

#[test]
fn delete_confirmed_calls_the_source_and_drops_the_row() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    go_to(&mut state, 5, &fake, &ctx);
    let mail = state.current().unwrap().reference();
    send(&mut state, Message::Delete, &ctx);
    send(&mut state, Message::ConfirmSwitchFocus, &ctx);
    send(&mut state, Message::ConfirmAccept, &ctx);
    assert!(state.confirm().is_none());
    answer(&mut state, Job::Delete(mail.clone()), &fake, &ctx);
    assert_eq!(fake.calls(), vec![Call::Delete(mail)]);
    assert!(state.items().iter().all(|item| item.id != id(5)));
    assert_eq!(state.items().len(), 44);
}

#[test]
fn a_mail_the_server_lost_cannot_be_deleted_but_stays_readable() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    go_to(&mut state, 40, &fake, &ctx);
    assert!(state.current().unwrap().gone_since.is_some());
    assert!(state.body().is_some());
    send(&mut state, Message::Delete, &ctx);
    assert!(state.confirm().is_none());
    assert_eq!(
        state.failure(),
        Some(&Failure::Source(SourceError::NotFound))
    );
    send(&mut state, Message::ReadStored, &ctx);
    assert!(fake
        .calls()
        .iter()
        .all(|call| !matches!(call, Call::Delete(_))));
}

#[test]
fn an_account_that_cannot_be_reached_says_so_instead_of_queueing() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(
        Scope::Folder {
            account: FIRMA.to_owned(),
            folder: INBOX.to_owned(),
        },
        &fake,
    );
    assert!(state.trouble().is_some());
    send(&mut state, Message::Delete, &ctx);
    assert!(state.confirm().is_none());
    assert_eq!(
        state.failure(),
        Some(&Failure::Offline {
            account_label: "Firma".to_owned()
        })
    );
    send(&mut state, Message::Move, &ctx);
    assert!(state.move_picker().is_none());
}

#[test]
fn a_rejected_password_leads_to_the_accounts_page() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    assert!(state.trouble().is_none());
    let mail = state.current().unwrap().reference();
    send(
        &mut state,
        Message::Finished {
            mail,
            what: ncrs_mail_view::Done::Deleted,
            result: Err(SourceError::PasswordRejected),
        },
        &ctx,
    );
    let (account, _) = state.trouble().unwrap();
    assert_eq!(account, PRIVAT);
    assert_eq!(
        send(&mut state, Message::OpenAccounts, &ctx),
        vec![Action::OpenAccounts {
            account: Some(PRIVAT.to_owned())
        }]
    );
}

#[test]
fn hermes_names_the_mail_under_the_cursor() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    read_current(&mut state, &fake, &ctx);
    let mail = state.current().unwrap().reference();
    assert_eq!(
        send(&mut state, Message::AskHermes, &ctx),
        vec![Action::AskHermes(Some(mail))]
    );
}

#[test]
fn save_attachments_hands_the_parts_to_the_app() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    go_to(&mut state, 8, &fake, &ctx);
    let actions = send(&mut state, Message::SaveAttachments, &ctx);
    match actions.as_slice() {
        [Action::SaveAttachments { parts, .. }] => assert_eq!(parts.len(), 2),
        other => panic!("expected one save action, got {other:?}"),
    }
}

#[test]
fn run_job_reports_what_the_source_said() {
    let fake = Fake::crowded();
    let missing = run_job(&fake, Job::Body(id(9_999)));
    assert!(matches!(
        missing,
        Message::BodyLoaded {
            result: Err(SourceError::NotFound),
            ..
        }
    ));
}

#[test]
fn the_row_menu_walks_with_the_arrows_and_asks_the_delete_question() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    send(&mut state, Message::OpenMenuKey, &ctx);
    assert_eq!(state.row_menu().unwrap().cursor, 0);
    send(&mut state, Message::MenuDown, &ctx);
    send(&mut state, Message::MenuDown, &ctx);
    assert_eq!(state.row_menu().unwrap().cursor, 2);
    send(&mut state, Message::MenuEnter, &ctx);
    assert!(state.row_menu().is_none());
    assert!(state.confirm().is_some());
}

#[test]
fn a_right_click_puts_the_cursor_on_the_row_and_opens_its_menu() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    send(&mut state, Message::OpenMenuAt(3), &ctx);
    assert_eq!(state.cursor(), 3);
    assert!(state.row_menu().is_some());
}

#[test]
fn escape_closes_the_row_menu_before_the_tab() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    send(&mut state, Message::OpenMenuKey, &ctx);
    assert_eq!(send(&mut state, Message::Escape, &ctx), vec![]);
    assert!(state.row_menu().is_none());
    assert_eq!(
        send(&mut state, Message::Escape, &ctx),
        vec![Action::Closed]
    );
}

#[test]
fn the_entries_of_the_row_menu_run_the_commands_of_the_tab() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    let mail = state.current().unwrap().reference();
    send(&mut state, Message::OpenMenuKey, &ctx);
    assert_eq!(
        send(&mut state, Message::RowMenuPicked(RowEntry::Read), &ctx),
        vec![Action::OpenBig(mail.clone())]
    );
    send(&mut state, Message::OpenMenuKey, &ctx);
    assert_eq!(
        send(
            &mut state,
            Message::RowMenuPicked(RowEntry::RuleFromMail),
            &ctx
        ),
        vec![Action::RuleFromMail(mail)]
    );
    send(&mut state, Message::OpenMenuKey, &ctx);
    send(&mut state, Message::RowMenuPicked(RowEntry::Move), &ctx);
    assert!(state.move_picker().is_some());
}

#[test]
fn a_keychain_refusal_stops_the_account_with_a_box_and_try_again_starts_the_watch_over() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    send(
        &mut state,
        Message::Event(ncrs_mail_view::MailEvent::Failed {
            account: PRIVAT.to_owned(),
            error: SourceError::KeychainRefused,
        }),
        &ctx,
    );
    let (account, stopped) = state.trouble().unwrap();
    assert_eq!(account, PRIVAT);
    assert!(matches!(
        stopped,
        ncrs_mail_view::AccountState::KeychainRefused { .. }
    ));
    assert!(state.failure().is_none());
    let before = state.watch_round;
    send(&mut state, Message::Retry, &ctx);
    assert_eq!(state.watch_round, before + 1);
    assert!(state.trouble().is_none());
}

#[test]
fn saved_attachments_say_the_file_and_the_folder_and_several_say_how_many() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    let folder = std::path::PathBuf::from("/tmp/Downloads");
    send(
        &mut state,
        Message::Saved(Ok(vec![folder.join("Vertrag-Test.txt")])),
        &ctx,
    );
    assert_eq!(state.notice(), Some("Saved Vertrag-Test.txt to Downloads"));
    send(
        &mut state,
        Message::Saved(Ok(vec![folder.join("a.pdf"), folder.join("b.pdf")])),
        &ctx,
    );
    assert_eq!(state.notice(), Some("Saved 2 files to Downloads"));
    send(&mut state, Message::Down, &ctx);
    assert_eq!(state.notice(), None);
}

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    clippy::indexing_slicing,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod common;
mod sync_fixture;

use ncrs_config::config::MailKind;
use ncrs_index::MailHeader;
use ncrs_intake::TextChain;

use common::fake_mail;
use sync_fixture::{account, fixture, folder, Fixture};

fn mail_with_references(message_id: &str, references: Option<&str>) -> Vec<u8> {
    let header = references.map_or_else(String::new, |ids| {
        format!("In-Reply-To: <b@x>\r\nReferences: {ids}\r\n")
    });
    format!(
        "From: Ada <ada@example.org>\r\nTo: anna@example.org\r\nSubject: Re: Rent\r\n\
         Message-ID: <{message_id}>\r\n{header}Date: Mon, 20 Jul 2026 10:00:00 +0000\r\n\
         Content-Type: text/plain; charset=utf-8\r\n\r\nbody\r\n"
    )
    .into_bytes()
}

fn mail_with_in_reply_to(message_id: &str, in_reply_to: &str) -> Vec<u8> {
    format!(
        "From: Ada <ada@example.org>\r\nTo: anna@example.org\r\nSubject: Re: Rent\r\n\
         Message-ID: <{message_id}>\r\nIn-Reply-To: {in_reply_to}\r\n\
         Date: Mon, 20 Jul 2026 10:00:00 +0000\r\n\
         Content-Type: text/plain; charset=utf-8\r\n\r\nbody\r\n"
    )
    .into_bytes()
}

fn header_with(fixture: &Fixture, message_id: &str) -> MailHeader {
    fixture
        .index
        .mails_in("anna", "INBOX")
        .unwrap()
        .into_iter()
        .find(|entry| entry.header.message_id.as_deref() == Some(message_id))
        .unwrap()
        .header
}

#[tokio::test]
async fn a_new_mail_keeps_its_references_chain_and_a_mail_without_one_keeps_an_empty_chain() {
    let mut fixture = fixture(TextChain::new()).await;
    fixture.server.set_folder(
        "INBOX",
        folder(
            7,
            vec![
                fake_mail(1, &mail_with_references("m3@x", Some("<a@x> <b@x>"))),
                fake_mail(2, &mail_with_references("m4@x", None)),
            ],
        ),
    );

    fixture.sync(&account(MailKind::Imap, false), "INBOX").await;

    assert_eq!(
        header_with(&fixture, "m3@x").references,
        Some(vec!["a@x".to_owned(), "b@x".to_owned()])
    );
    assert_eq!(header_with(&fixture, "m4@x").references, Some(Vec::new()));
    let log = fixture.server.take_log();
    assert!(
        log.iter().all(|command| !command.contains("HEADER.FIELDS")),
        "new mails bring the chain with their body: {log:?}"
    );
}

#[tokio::test]
async fn a_mail_indexed_before_the_chain_was_kept_gets_it_from_its_header_alone_and_only_once() {
    let mut fixture = fixture(TextChain::new()).await;
    fixture.server.set_folder(
        "INBOX",
        folder(
            7,
            vec![
                fake_mail(1, &mail_with_references("m3@x", Some("<a@x>\r\n <b@x>"))),
                fake_mail(2, &mail_with_references("m4@x", None)),
            ],
        ),
    );
    let imap = account(MailKind::Imap, false);
    fixture.sync(&imap, "INBOX").await;
    fixture.index.forget_mail_references().unwrap();
    assert_eq!(header_with(&fixture, "m3@x").references, None);
    fixture.server.take_log();

    let report = fixture.sync(&imap, "INBOX").await;

    assert!(!report.changed());
    assert_eq!(
        header_with(&fixture, "m3@x").references,
        Some(vec!["a@x".to_owned(), "b@x".to_owned()])
    );
    assert_eq!(header_with(&fixture, "m4@x").references, Some(Vec::new()));
    let log = fixture.server.take_log();
    assert!(
        log.iter().any(|command| command
            == "UID FETCH 1,2 (UID BODY.PEEK[HEADER.FIELDS (REFERENCES IN-REPLY-TO)])"),
        "{log:?}"
    );
    assert!(
        log.iter().all(|command| !command.contains("BODY.PEEK[]")),
        "{log:?}"
    );

    fixture.sync(&imap, "INBOX").await;

    let third = fixture.server.take_log();
    assert!(
        third.iter().all(|command| !command.contains("BODY.PEEK")),
        "{third:?}"
    );
}

#[tokio::test]
async fn a_single_in_reply_to_id_is_the_chain_when_there_is_no_references_header() {
    let mut fixture = fixture(TextChain::new()).await;
    fixture.server.set_folder(
        "INBOX",
        folder(
            7,
            vec![
                fake_mail(1, &mail_with_in_reply_to("m5@x", "<p@x>")),
                fake_mail(2, &mail_with_in_reply_to("m6@x", "<p@x> <q@x>")),
            ],
        ),
    );
    let imap = account(MailKind::Imap, false);

    fixture.sync(&imap, "INBOX").await;

    assert_eq!(
        header_with(&fixture, "m5@x").references,
        Some(vec!["p@x".to_owned()])
    );
    assert_eq!(header_with(&fixture, "m6@x").references, Some(Vec::new()));

    fixture.index.forget_mail_references().unwrap();
    fixture.sync(&imap, "INBOX").await;

    assert_eq!(
        header_with(&fixture, "m5@x").references,
        Some(vec!["p@x".to_owned()])
    );
    assert_eq!(header_with(&fixture, "m6@x").references, Some(Vec::new()));
}

#[tokio::test]
async fn a_server_that_refuses_the_header_fetch_does_not_fail_the_sync() {
    let mut fixture = fixture(TextChain::new()).await;
    fixture.server.set_folder(
        "INBOX",
        folder(
            7,
            vec![fake_mail(1, &mail_with_references("m3@x", Some("<a@x>")))],
        ),
    );
    let imap = account(MailKind::Imap, false);
    fixture.sync(&imap, "INBOX").await;
    fixture.index.forget_mail_references().unwrap();
    fixture.server.refuse_header_fetch(true);

    let report = fixture.sync(&imap, "INBOX").await;

    assert!(report.references_failed);
    assert_eq!(header_with(&fixture, "m3@x").references, None);
    assert_eq!(fixture.index.mails_in("anna", "INBOX").unwrap().len(), 1);
}

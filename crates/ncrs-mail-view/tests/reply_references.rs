//! A reply to a mail the index holds carries the References chain the sync stored, so it lands in
//! the thread at the recipient. The tab runs on the live source over a real index.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

use std::sync::Arc;

use chrono::{TimeZone as _, Utc};
use ncrs_config::config::{MailAccount, MailKind, MailSecurity, MailServer, MailSince};
use ncrs_i18n::Language;
use ncrs_index::{ContentHash, InMemoryKeyStore, Index, MailPlace, NewMail};
use ncrs_intake::TextChain;
use ncrs_mail::InMemoryMailSecrets;
use ncrs_mail_view::{
    list_job, open, run_job, sending, update, ComposeMessage, Ctx, Job, LiveSource, MailSource,
    Message, Scope,
};

fn account() -> MailAccount {
    MailAccount {
        id: "privat".to_owned(),
        name: "Privat".to_owned(),
        address: "privat@example.test".to_owned(),
        user: "privat@example.test".to_owned(),
        kind: MailKind::Imap,
        imap: MailServer {
            host: "imap.example.test".to_owned(),
            port: 993,
            security: MailSecurity::Tls,
        },
        smtp: None,
        folders: vec!["INBOX".to_owned()],
        since: MailSince::All,
        skip_attachments: false,
        learn: true,
        paused: false,
    }
}

fn mail_with_chain() -> NewMail {
    NewMail {
        hash: ContentHash([3; 32]),
        place: MailPlace {
            account: "privat".to_owned(),
            folder: "INBOX".to_owned(),
            uidvalidity: 1,
            uid: 10,
        },
        message_id: Some("m3@x".to_owned()),
        references: vec!["m1@x".to_owned(), "m2@x".to_owned()],
        sender: "Stadtwerke <kontakt@example.test>".to_owned(),
        recipients: "privat@example.test".to_owned(),
        subject: "Rechnung".to_owned(),
        sent_at: Some(Utc.with_ymd_and_hms(2026, 11, 3, 8, 0, 0).unwrap()),
        flags: String::new(),
        received_at: Utc.with_ymd_and_hms(2026, 11, 20, 8, 0, 0).unwrap(),
        text: "Abbuchung am 05.12.".to_owned(),
    }
}

fn run(state: &mut ncrs_mail_view::State, job: Job, source: &dyn MailSource, ctx: &Ctx) {
    let message = run_job(source, job);
    let _ = update(state, message, ctx);
}

#[test]
fn a_reply_carries_the_chain_of_the_mail_it_answers_and_the_mail_itself() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("index.db");
    let mut index = Index::create_plain(&path).unwrap();
    let id = index.insert_mail(&mail_with_chain()).unwrap().id;
    drop(index);
    let live = Arc::new(LiveSource::new(
        vec![account()],
        path,
        Arc::new(InMemoryKeyStore::empty()),
        Arc::new(InMemoryMailSecrets::new()),
        Arc::new(TextChain::new()),
    ));

    let body = live.read(id).unwrap();
    assert_eq!(body.message_id.as_deref(), Some("m3@x"));
    assert_eq!(body.references, ["m1@x", "m2@x"]);

    let source: Arc<dyn MailSource> = Arc::clone(&live) as Arc<dyn MailSource>;
    let ctx = Ctx::new(Language::German, Arc::clone(&source));
    let (mut state, _task) = open(
        Scope::Folder {
            account: "privat".to_owned(),
            folder: "INBOX".to_owned(),
        },
        &ctx,
    );
    run(&mut state, Job::Boxes, source.as_ref(), &ctx);
    let job = list_job(&state);
    run(&mut state, job, source.as_ref(), &ctx);
    run(&mut state, Job::Body(id), source.as_ref(), &ctx);

    let _ = update(&mut state, Message::Reply, &ctx);
    let _ = update(&mut state, Message::Compose(ComposeMessage::Send), &ctx);

    let outgoing = sending(&state).unwrap();
    assert_eq!(outgoing.in_reply_to.as_deref(), Some("m3@x"));
    assert_eq!(outgoing.references, ["m1@x", "m2@x", "m3@x"]);
}

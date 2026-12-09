#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod common;

use std::time::Duration;

use ncrs_config::config::{MailAccount, MailKind, MailSecurity, MailServer, MailSince};
use ncrs_index::MailPlace;
use ncrs_mail::{mark_seen, move_to, open_session_plain, Credential, ImapSession};

use common::{fake_mail, FakeFolder, FakeImap};

const WAIT: Duration = Duration::from_secs(30);

fn account() -> MailAccount {
    MailAccount {
        id: "anna".to_owned(),
        name: "Anna".to_owned(),
        address: "anna@example.org".to_owned(),
        user: "anna.login".to_owned(),
        kind: MailKind::Imap,
        imap: MailServer {
            host: "127.0.0.1".to_owned(),
            port: 143,
            security: MailSecurity::Tls,
        },
        smtp: None,
        folders: Vec::new(),
        since: MailSince::All,
        skip_attachments: false,
        learn: true,
        paused: false,
    }
}

/// A server whose INBOX has the validity 7, and a session on it.
async fn server_and_session() -> (FakeImap, ImapSession) {
    let server = FakeImap::start().await;
    server.set_folder(
        "INBOX",
        FakeFolder {
            validity: 7,
            mails: vec![fake_mail(3, b"Subject: x\r\n\r\nbody\r\n")],
        },
    );
    let session = open_session_plain(
        server.address(),
        &account(),
        &Credential::AppPassword("pw"),
        WAIT,
    )
    .await
    .unwrap();
    (server, session)
}

fn place(validity: u32) -> MailPlace {
    MailPlace {
        account: "anna".to_owned(),
        folder: "INBOX".to_owned(),
        uidvalidity: validity,
        uid: 3,
    }
}

fn changes_a_mail(command: &str) -> bool {
    ["UID STORE", "UID COPY", "UID MOVE"]
        .iter()
        .any(|prefix| command.starts_with(prefix))
}

#[tokio::test]
async fn marking_seen_in_a_renumbered_folder_touches_no_mail() {
    let (server, mut session) = server_and_session().await;

    let result = mark_seen(&mut session, &place(6)).await;

    assert!(result.is_err());
    assert!(!server.take_log().iter().any(|line| changes_a_mail(line)));
}

#[tokio::test]
async fn moving_from_a_renumbered_folder_touches_no_mail() {
    let (server, mut session) = server_and_session().await;

    let result = move_to(&mut session, &place(6), "Archive").await;

    assert!(result.is_err());
    assert!(!server.take_log().iter().any(|line| changes_a_mail(line)));
}

#[tokio::test]
async fn an_action_in_an_unchanged_folder_reaches_the_mail() {
    let (server, mut session) = server_and_session().await;

    let _answer = mark_seen(&mut session, &place(7)).await;

    assert!(server.take_log().iter().any(|line| changes_a_mail(line)));
}

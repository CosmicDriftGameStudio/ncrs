#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    clippy::indexing_slicing,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

use std::net::SocketAddr;
use std::time::Duration;

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::net::tcp::OwnedReadHalf;
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

use ncrs_config::config::{MailAccount, MailKind, MailSecurity, MailServer, MailSince};
use ncrs_mail::{test_connection_plain, ConnectionInfo, Credential, FolderName, MailError};

const WAIT: Duration = Duration::from_secs(30);

enum Step {
    Send(String),
    /// A tagged command that starts with this text; its tag goes into `{tag}`.
    Command(String),
    /// A line without a tag: the answer to a challenge.
    Line(String),
    Close,
}

fn send(text: &str) -> Step {
    Step::Send(text.to_owned())
}

fn command(text: &str) -> Step {
    Step::Command(text.to_owned())
}

fn line(text: &str) -> Step {
    Step::Line(text.to_owned())
}

/// A server that accepts one connection and plays `script` line by line.
async fn fake_imap(script: Vec<Step>) -> (SocketAddr, JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let task = tokio::spawn(async move {
        let (stream, _peer) = listener.accept().await.unwrap();
        let (read, mut write) = stream.into_split();
        let mut lines = BufReader::new(read);
        let mut tag = String::new();
        for step in script {
            match step {
                Step::Send(text) => {
                    write
                        .write_all(text.replace("{tag}", &tag).as_bytes())
                        .await
                        .unwrap();
                }
                Step::Command(expected) => {
                    let received = read_line(&mut lines).await;
                    let (sent_tag, rest) = received.split_once(' ').unwrap();
                    assert!(rest.starts_with(&expected), "wanted {expected}, got {rest}");
                    tag = sent_tag.to_owned();
                }
                Step::Line(expected) => {
                    assert_eq!(
                        read_line(&mut lines).await,
                        expected,
                        "the client answered a challenge wrongly"
                    );
                }
                Step::Close => return,
            }
        }
    });
    (address, task)
}

async fn read_line(lines: &mut BufReader<OwnedReadHalf>) -> String {
    let mut text = String::new();
    lines.read_line(&mut text).await.unwrap();
    text.trim_end_matches(['\r', '\n']).to_owned()
}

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

fn listing_and_logout() -> Vec<Step> {
    vec![
        command("LIST \"\" *"),
        send("* LIST (\\HasNoChildren) \"/\" \"INBOX\"\r\n* LIST (\\HasNoChildren) \"/\" \"Entw&APw-rfe\"\r\n* LIST (\\Noselect \\HasChildren) \"/\" \"[Gmail]\"\r\n{tag} OK LIST done\r\n"),
        command("LOGOUT"),
        send("* BYE bye\r\n{tag} OK LOGOUT completed\r\n"),
    ]
}

fn xoauth2_line(token: &str) -> String {
    STANDARD.encode(format!(
        "user=anna@example.org\x01auth=Bearer {token}\x01\x01"
    ))
}

#[tokio::test]
async fn a_password_login_lists_the_selectable_folders() {
    let mut script = vec![
        send("* OK IMAP ready\r\n"),
        command("LOGIN \"anna.login\" \"app-pw\""),
        send("{tag} OK LOGIN completed\r\n"),
    ];
    script.extend(listing_and_logout());
    let (address, server) = fake_imap(script).await;
    let info = test_connection_plain(
        address,
        &account(),
        &Credential::AppPassword("app-pw"),
        WAIT,
    )
    .await
    .unwrap();
    assert_eq!(
        info,
        ConnectionInfo {
            folders: vec![
                FolderName::from_raw("INBOX"),
                FolderName::from_raw("Entw&APw-rfe")
            ]
        }
    );
    server.await.unwrap();
}

#[tokio::test]
async fn a_rejected_password_is_told_apart() {
    let (address, server) = fake_imap(vec![
        send("* OK IMAP ready\r\n"),
        command("LOGIN"),
        send("{tag} NO [AUTHENTICATIONFAILED] Invalid credentials\r\n"),
    ])
    .await;
    let outcome =
        test_connection_plain(address, &account(), &Credential::AppPassword("wrong"), WAIT).await;
    match outcome.unwrap_err() {
        MailError::PasswordRejected(detail) => {
            assert!(detail.said.contains("AUTHENTICATIONFAILED"), "{detail:?}");
            assert!(!detail.said.contains("wrong"), "{detail:?}");
        }
        other => panic!("{other:?}"),
    }
    server.await.unwrap();
}

#[tokio::test]
async fn xoauth2_signs_in_with_the_access_token() {
    let mut script = vec![
        send("* OK IMAP ready\r\n"),
        command("AUTHENTICATE XOAUTH2"),
        send("+ \r\n"),
        line(&xoauth2_line("tok")),
        send("{tag} OK AUTHENTICATE completed\r\n"),
    ];
    script.extend(listing_and_logout());
    let (address, server) = fake_imap(script).await;
    let info = test_connection_plain(address, &account(), &Credential::AccessToken("tok"), WAIT)
        .await
        .unwrap();
    let shown: Vec<&str> = info
        .folders
        .iter()
        .map(|folder| folder.display.as_str())
        .collect();
    assert_eq!(shown, ["INBOX", "Entwürfe"]);
    server.await.unwrap();
}

#[tokio::test]
async fn a_refused_access_token_means_the_login_expired() {
    let (address, server) = fake_imap(vec![
        send("* OK IMAP ready\r\n"),
        command("AUTHENTICATE XOAUTH2"),
        send("+ \r\n"),
        line(&xoauth2_line("old")),
        send("+ eyJzdGF0dXMiOiI0MDEifQ==\r\n"),
        line(""),
        send("{tag} NO AUTHENTICATE failed.\r\n"),
    ])
    .await;
    let outcome =
        test_connection_plain(address, &account(), &Credential::AccessToken("old"), WAIT).await;
    assert_eq!(outcome.unwrap_err(), MailError::LoginExpired);
    server.await.unwrap();
}

#[tokio::test]
async fn a_closed_port_is_told_apart_as_refused() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);
    let outcome =
        test_connection_plain(address, &account(), &Credential::AppPassword("pw"), WAIT).await;
    assert!(matches!(outcome, Err(MailError::Refused(_))), "{outcome:?}");
}

#[tokio::test]
async fn a_name_that_does_not_exist_is_told_apart_as_not_found() {
    let mut gone = account();
    gone.imap.host = "no-such-host.invalid".to_owned();
    let outcome = ncrs_mail::test_connection(&gone, &Credential::AppPassword("pw")).await;
    match outcome.unwrap_err() {
        MailError::HostNotFound(detail) => assert_eq!(detail.server, "no-such-host.invalid:143"),
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn a_connection_that_drops_during_the_login_is_unreachable() {
    let (address, server) = fake_imap(vec![
        send("* OK IMAP ready\r\n"),
        command("LOGIN"),
        Step::Close,
    ])
    .await;
    let outcome =
        test_connection_plain(address, &account(), &Credential::AppPassword("pw"), WAIT).await;
    assert!(
        matches!(outcome, Err(MailError::Unreachable(_))),
        "{outcome:?}"
    );
    server.await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_server_that_never_greets_times_out() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let silent = tokio::spawn(async move {
        let _held = listener.accept().await;
        std::future::pending::<()>().await;
    });
    let outcome = test_connection_plain(
        address,
        &account(),
        &Credential::AppPassword("pw"),
        Duration::from_secs(20),
    )
    .await;
    assert_eq!(outcome.unwrap_err(), MailError::TimedOut);
    silent.abort();
}

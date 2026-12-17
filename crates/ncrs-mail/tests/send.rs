#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    clippy::indexing_slicing,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

//! Sending against a fake SMTP server and a fake IMAP server that only knows the folders and APPEND.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use tempfile::TempDir;
use tokio::io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::net::{TcpListener, TcpStream};

use ncrs_config::config::{MailAccount, MailKind, MailSecurity, MailServer, MailSince};
use ncrs_mail::{
    send_plain, test_send_login_plain, Address, Credential, DraftRef, MailError, NotSent, Outgoing,
    SendFailure, Sent,
};

#[derive(Default)]
struct SmtpLog {
    rcpt: Vec<String>,
    data: Vec<String>,
}

struct FakeSmtp {
    address: SocketAddr,
    log: Arc<Mutex<SmtpLog>>,
}

/// What the server answers to the sign-in and to the end of the data.
#[derive(Clone, Copy)]
struct SmtpMode {
    auth_reply: &'static str,
    data_reply: &'static str,
}

const ACCEPTING: SmtpMode = SmtpMode {
    auth_reply: "235 2.7.0 welcome",
    data_reply: "250 2.0.0 queued",
};

impl FakeSmtp {
    async fn start(mode: SmtpMode) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let log = Arc::new(Mutex::new(SmtpLog::default()));
        let shared = Arc::clone(&log);
        tokio::spawn(async move {
            loop {
                let Ok((stream, _peer)) = listener.accept().await else {
                    return;
                };
                tokio::spawn(serve_smtp(stream, mode, Arc::clone(&shared)));
            }
        });
        Self { address, log }
    }
}

async fn serve_smtp(stream: TcpStream, mode: SmtpMode, log: Arc<Mutex<SmtpLog>>) {
    let (read, mut write) = stream.into_split();
    let mut lines = BufReader::new(read);
    if write.write_all(b"220 stub ready\r\n").await.is_err() {
        return;
    }
    loop {
        let mut line = String::new();
        if matches!(lines.read_line(&mut line).await, Ok(0) | Err(_)) {
            return;
        }
        let command = line.trim_end().to_owned();
        let upper = command.to_uppercase();
        let answer: String = if upper.starts_with("EHLO") {
            "250-stub\r\n250 AUTH PLAIN LOGIN\r\n".to_owned()
        } else if upper.starts_with("AUTH") {
            format!("{}\r\n", mode.auth_reply)
        } else if upper.starts_with("RCPT TO") {
            log.lock().unwrap().rcpt.push(command.clone());
            "250 ok\r\n".to_owned()
        } else if upper.starts_with("DATA") {
            if write.write_all(b"354 go on\r\n").await.is_err() {
                return;
            }
            let mut body = String::new();
            loop {
                let mut data_line = String::new();
                if matches!(lines.read_line(&mut data_line).await, Ok(0) | Err(_)) {
                    return;
                }
                if data_line == ".\r\n" {
                    break;
                }
                body.push_str(&data_line);
            }
            log.lock().unwrap().data.push(body);
            format!("{}\r\n", mode.data_reply)
        } else if upper.starts_with("QUIT") {
            let _said = write.write_all(b"221 bye\r\n").await;
            return;
        } else {
            "250 ok\r\n".to_owned()
        };
        if write.write_all(answer.as_bytes()).await.is_err() {
            return;
        }
    }
}

/// The folder and the raw mail of each APPEND.
type Appended = Arc<Mutex<Vec<(String, Vec<u8>)>>>;

type Commands = Arc<Mutex<Vec<String>>>;

struct FakeImap {
    address: SocketAddr,
    appended: Appended,
    /// The commands after the sign-in, as the server read them.
    commands: Commands,
}

impl FakeImap {
    async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let appended = Arc::new(Mutex::new(Vec::new()));
        let shared = Arc::clone(&appended);
        let commands: Commands = Arc::new(Mutex::new(Vec::new()));
        let shared_commands = Arc::clone(&commands);
        tokio::spawn(async move {
            loop {
                let Ok((stream, _peer)) = listener.accept().await else {
                    return;
                };
                tokio::spawn(serve_imap(
                    stream,
                    Arc::clone(&shared),
                    Arc::clone(&shared_commands),
                ));
            }
        });
        Self {
            address,
            appended,
            commands,
        }
    }

    fn commands_starting(&self, prefix: &str) -> Vec<String> {
        self.commands
            .lock()
            .unwrap()
            .iter()
            .filter(|line| line.starts_with(prefix))
            .cloned()
            .collect()
    }

    fn appended_to(&self, folder: &str) -> Vec<Vec<u8>> {
        self.appended
            .lock()
            .unwrap()
            .iter()
            .filter(|(name, _raw)| name == folder)
            .map(|(_name, raw)| raw.clone())
            .collect()
    }

    fn appended_count(&self) -> usize {
        self.appended.lock().unwrap().len()
    }
}

async fn serve_imap(stream: TcpStream, appended: Appended, commands: Commands) {
    let (read, mut write) = stream.into_split();
    let mut lines = BufReader::new(read);
    if write.write_all(b"* OK IMAP ready\r\n").await.is_err() {
        return;
    }
    loop {
        let mut raw_line = String::new();
        if matches!(lines.read_line(&mut raw_line).await, Ok(0) | Err(_)) {
            return;
        }
        let line = raw_line.trim_end_matches(['\r', '\n']).to_owned();
        let (tag, command) = line.split_once(' ').unwrap();
        commands.lock().unwrap().push(command.to_owned());
        if command.starts_with("LOGIN") {
            write
                .write_all(format!("{tag} OK LOGIN completed\r\n").as_bytes())
                .await
                .unwrap();
        } else if command.starts_with("LIST") {
            let answer = format!(
                "* LIST () \"/\" \"INBOX\"\r\n* LIST (\\Sent) \"/\" \"Sent\"\r\n\
                 * LIST (\\Drafts) \"/\" \"Drafts\"\r\n{tag} OK done\r\n"
            );
            write.write_all(answer.as_bytes()).await.unwrap();
        } else if command.starts_with("APPEND") {
            let folder = command.split('"').nth(1).unwrap().to_owned();
            let size: usize = command
                .rsplit('{')
                .next()
                .unwrap()
                .trim_end_matches('}')
                .parse()
                .unwrap();
            write.write_all(b"+ go ahead\r\n").await.unwrap();
            let mut raw: Vec<u8> = vec![0; size];
            lines.read_exact(&mut raw).await.unwrap();
            let mut rest = String::new();
            lines.read_line(&mut rest).await.unwrap();
            appended.lock().unwrap().push((folder, raw));
            write
                .write_all(format!("{tag} OK APPEND completed\r\n").as_bytes())
                .await
                .unwrap();
        } else if command.starts_with("CAPABILITY") {
            write
                .write_all(
                    format!("* CAPABILITY IMAP4rev1 UIDPLUS\r\n{tag} OK done\r\n").as_bytes(),
                )
                .await
                .unwrap();
        } else if command.starts_with("SELECT") {
            write
                .write_all(
                    format!("* 1 EXISTS\r\n* OK [UIDVALIDITY 1] valid\r\n{tag} OK [READ-WRITE] done\r\n")
                        .as_bytes(),
                )
                .await
                .unwrap();
        } else if command.starts_with("UID SEARCH") {
            write
                .write_all(format!("* SEARCH 5\r\n{tag} OK done\r\n").as_bytes())
                .await
                .unwrap();
        } else if command.starts_with("UID STORE") || command.starts_with("UID EXPUNGE") {
            write
                .write_all(format!("{tag} OK done\r\n").as_bytes())
                .await
                .unwrap();
        } else if command.starts_with("LOGOUT") {
            write
                .write_all(format!("* BYE bye\r\n{tag} OK LOGOUT completed\r\n").as_bytes())
                .await
                .unwrap();
            return;
        } else {
            write
                .write_all(format!("{tag} BAD unknown command\r\n").as_bytes())
                .await
                .unwrap();
        }
    }
}

fn account(kind: MailKind) -> MailAccount {
    let server = MailServer {
        host: "127.0.0.1".to_owned(),
        port: 143,
        security: MailSecurity::Tls,
    };
    MailAccount {
        id: "anna".to_owned(),
        name: "Anna Beispiel".to_owned(),
        address: "anna@example.org".to_owned(),
        user: "anna.login".to_owned(),
        kind,
        imap: server.clone(),
        smtp: Some(server),
        folders: Vec::new(),
        since: MailSince::All,
        skip_attachments: false,
        learn: true,
        paused: false,
    }
}

fn person(name: &str, address: &str) -> Address {
    Address {
        name: Some(name.to_owned()),
        address: address.to_owned(),
    }
}

fn outgoing(attachment: std::path::PathBuf) -> Outgoing {
    Outgoing {
        account: "anna".to_owned(),
        to: vec![person("Steuerbüro Lange", "lange@example.org")],
        cc: vec![person("Bob", "bob@example.org")],
        bcc: vec![Address {
            name: None,
            address: "hidden@example.org".to_owned(),
        }],
        subject: "Re: Rechnung".to_owned(),
        text: "Anbei die Rechnung.\r\n\r\n> Danke".to_owned(),
        attachments: vec![attachment],
        in_reply_to: Some("orig@example.org".to_owned()),
        references: vec![
            "first@example.org".to_owned(),
            "orig@example.org".to_owned(),
        ],
        replaces_draft: None,
    }
}

struct Run {
    result: Result<Sent, NotSent>,
    progress: Vec<(u64, u64)>,
    smtp: FakeSmtp,
    imap: FakeImap,
    _dir: TempDir,
}

async fn run(kind: MailKind, mode: SmtpMode) -> Run {
    run_replacing(kind, mode, None).await
}

async fn run_replacing(kind: MailKind, mode: SmtpMode, replaces: Option<DraftRef>) -> Run {
    let dir = TempDir::new().unwrap();
    let file = dir.path().join("Rechnung.pdf");
    std::fs::write(&file, b"%PDF-1.4 fake").unwrap();
    let smtp = FakeSmtp::start(mode).await;
    let imap = FakeImap::start().await;
    let mut progress = Vec::new();
    let result = send_plain(
        smtp.address,
        imap.address,
        &account(kind),
        &Credential::AppPassword("pw"),
        &Outgoing {
            replaces_draft: replaces,
            ..outgoing(file)
        },
        |done, total| progress.push((done, total)),
    )
    .await;
    Run {
        result,
        progress,
        smtp,
        imap,
        _dir: dir,
    }
}

#[tokio::test]
async fn a_sent_mail_reaches_the_server_complete_and_is_filed_in_sent() {
    let run = run(MailKind::Imap, ACCEPTING).await;

    let sent = run.result.unwrap();
    assert_eq!(sent.sent_folder.as_deref(), Some("Sent"));
    assert_eq!(run.imap.appended_to("Sent").len(), 1);
    assert_eq!(run.imap.appended_count(), 1);
    let log = run.smtp.log.lock().unwrap();
    let recipients = log.rcpt.join("\n");
    for wanted in ["lange@example.org", "bob@example.org", "hidden@example.org"] {
        assert!(recipients.contains(wanted), "{recipients}");
    }
    let message = &log.data[0];
    for wanted in [
        "From: \"Anna Beispiel\" <anna@example.org>",
        "Subject: Re: Rechnung",
        "In-Reply-To: <orig@example.org>",
        "References: <first@example.org> <orig@example.org>",
        "application/pdf",
        "Rechnung.pdf",
        "Message-ID: <",
        "@example.org>",
    ] {
        assert!(
            message.contains(wanted),
            "{wanted} is missing in\n{message}"
        );
    }
    assert!(!message.contains("hidden@example.org"));
    let total = u64::try_from(run.imap.appended_to("Sent")[0].len()).unwrap();
    assert_eq!(run.progress.first(), Some(&(0, total)));
    assert_eq!(run.progress.last(), Some(&(total, total)));
}

#[tokio::test]
async fn a_server_that_finds_the_mail_too_large_leaves_the_draft_behind() {
    let run = run(
        MailKind::Imap,
        SmtpMode {
            auth_reply: ACCEPTING.auth_reply,
            data_reply: "552 5.3.4 message size exceeds limit",
        },
    )
    .await;

    let not_sent = run.result.unwrap_err();
    assert_eq!(not_sent.failure, SendFailure::TooLarge);
    assert_eq!(
        not_sent.draft.map(|draft| draft.folder).as_deref(),
        Some("Drafts")
    );
    assert_eq!(run.imap.appended_to("Drafts").len(), 1);
    assert!(run.imap.appended_to("Sent").is_empty());
}

#[tokio::test]
async fn a_rejected_password_is_named_and_the_draft_stays() {
    let run = run(
        MailKind::Imap,
        SmtpMode {
            auth_reply: "535 5.7.8 authentication failed",
            data_reply: ACCEPTING.data_reply,
        },
    )
    .await;

    let not_sent = run.result.unwrap_err();
    assert_eq!(not_sent.failure, SendFailure::PasswordRejected);
    assert_eq!(
        not_sent.draft.map(|draft| draft.folder).as_deref(),
        Some("Drafts")
    );
    assert_eq!(run.imap.appended_to("Drafts").len(), 1);
    assert!(run.smtp.log.lock().unwrap().data.is_empty());
}

fn earlier_draft() -> DraftRef {
    DraftRef {
        folder: "Drafts".to_owned(),
        message_id: "old@example.org".to_owned(),
    }
}

#[tokio::test]
async fn a_failed_send_replaces_the_draft_of_the_earlier_try() {
    let run = run_replacing(
        MailKind::Imap,
        SmtpMode {
            auth_reply: "535 5.7.8 authentication failed",
            data_reply: ACCEPTING.data_reply,
        },
        Some(earlier_draft()),
    )
    .await;

    let not_sent = run.result.unwrap_err();
    let kept = not_sent.draft.expect("the new draft");
    assert_ne!(kept.message_id, "old@example.org");
    assert_eq!(run.imap.appended_to("Drafts").len(), 1);
    assert_eq!(
        run.imap.commands_starting("UID SEARCH"),
        vec!["UID SEARCH HEADER Message-ID \"old@example.org\"".to_owned()]
    );
    assert_eq!(
        run.imap.commands_starting("UID STORE"),
        vec!["UID STORE 5 +FLAGS (\\Deleted)".to_owned()]
    );
}

#[tokio::test]
async fn a_sent_mail_removes_the_draft_of_the_earlier_try() {
    let run = run_replacing(MailKind::Imap, ACCEPTING, Some(earlier_draft())).await;

    run.result.unwrap();
    assert!(run.imap.appended_to("Drafts").is_empty());
    assert_eq!(
        run.imap.commands_starting("UID STORE"),
        vec!["UID STORE 5 +FLAGS (\\Deleted)".to_owned()]
    );
}

#[tokio::test]
async fn a_first_failed_send_deletes_nothing() {
    let run = run(
        MailKind::Imap,
        SmtpMode {
            auth_reply: "535 5.7.8 authentication failed",
            data_reply: ACCEPTING.data_reply,
        },
    )
    .await;

    run.result.unwrap_err();
    assert!(run.imap.commands_starting("UID STORE").is_empty());
}

#[tokio::test]
async fn gmail_files_a_sent_mail_itself() {
    let run = run(MailKind::Gmail, ACCEPTING).await;

    assert_eq!(run.result.unwrap().sent_folder, None);
    assert_eq!(run.imap.appended_count(), 0);
}

#[tokio::test]
async fn the_login_check_signs_in_without_sending() {
    let smtp = FakeSmtp::start(ACCEPTING).await;
    test_send_login_plain(
        smtp.address,
        &account(MailKind::Imap),
        &Credential::AppPassword("pw"),
        std::time::Duration::from_secs(30),
    )
    .await
    .unwrap();
    let log = smtp.log.lock().unwrap();
    assert!(log.rcpt.is_empty() && log.data.is_empty());
}

#[tokio::test]
async fn the_login_check_names_a_refused_password() {
    let smtp = FakeSmtp::start(SmtpMode {
        auth_reply: "535 5.7.8 authentication failed",
        data_reply: ACCEPTING.data_reply,
    })
    .await;
    let outcome = test_send_login_plain(
        smtp.address,
        &account(MailKind::Imap),
        &Credential::AppPassword("pw"),
        std::time::Duration::from_secs(30),
    )
    .await;
    match outcome.unwrap_err() {
        MailError::PasswordRejected(detail) => {
            assert!(detail.said.contains("authentication failed"), "{detail:?}");
        }
        other => panic!("{other:?}"),
    }
}

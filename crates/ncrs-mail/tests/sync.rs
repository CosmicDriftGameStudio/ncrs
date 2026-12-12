#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    clippy::indexing_slicing,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod common;

use std::fs::File;
use std::io::Read as _;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use chrono::{DateTime, TimeZone as _, Utc};
use tempfile::TempDir;
use tokio::sync::watch;

use futures_util::StreamExt as _;
use ncrs_config::config::{MailAccount, MailKind, MailSecurity, MailServer, MailSince};
use ncrs_index::{DocumentId, Index, MailHeader};
use ncrs_intake::{Extracted, TextChain, TextError, TextSource};
use ncrs_mail::{
    open_session_plain, sync_folder_at, watch_plain, Credential, InMemoryMailSecrets, MailError,
    MailSecrets as _, Progress, RunOptions, SecretKind, StopSignal, SyncEvent, SyncReport, SILENCE,
};

use common::{fake_mail, FakeFolder, FakeImap, FakeMail};

const WAIT: Duration = Duration::from_secs(30);
const ALL_MAIL: &str = "[Gmail]/All Mail";

/// Reads the `.pdf` attachments of the tests: the bytes are the text, unless they say the file is
/// encrypted.
#[derive(Debug)]
struct StubPdfReader;

impl TextSource for StubPdfReader {
    fn extract(&self, path: &Path) -> Result<Extracted, TextError> {
        let file = File::open(path).map_err(|error| TextError::Io {
            path: path.to_path_buf(),
            reason: error.to_string(),
        })?;
        self.extract_open(path, &file)
    }

    fn extract_open(&self, path: &Path, file: &File) -> Result<Extracted, TextError> {
        if path.extension().and_then(|extension| extension.to_str()) != Some("pdf") {
            return Ok(Extracted::NotApplicable);
        }
        let mut text = String::new();
        (&*file)
            .read_to_string(&mut text)
            .map_err(|error| TextError::Io {
                path: path.to_path_buf(),
                reason: error.to_string(),
            })?;
        if text.contains("ENCRYPTED") {
            return Err(TextError::Unreadable {
                path: path.to_path_buf(),
                reason: "a password is needed".to_owned(),
            });
        }
        Ok(Extracted::Text(text))
    }
}

fn the_time() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 8, 1, 12, 0, 0).unwrap()
}

fn account(kind: MailKind, skip_attachments: bool) -> MailAccount {
    MailAccount {
        id: "anna".to_owned(),
        name: "Anna".to_owned(),
        address: "anna@example.org".to_owned(),
        user: "anna.login".to_owned(),
        kind,
        imap: MailServer {
            host: "127.0.0.1".to_owned(),
            port: 143,
            security: MailSecurity::Tls,
        },
        smtp: None,
        folders: Vec::new(),
        since: MailSince::All,
        skip_attachments,
        learn: true,
        paused: false,
    }
}

struct Fixture {
    _dir: TempDir,
    index: Index,
    server: FakeImap,
    chain: Arc<TextChain>,
    stop_sender: watch::Sender<bool>,
    stop: StopSignal,
}

async fn fixture() -> Fixture {
    let dir = TempDir::new().unwrap();
    let index = Index::create_plain(&dir.path().join("index.db")).unwrap();
    let (stop_sender, stop) = watch::channel(false);
    Fixture {
        _dir: dir,
        index,
        server: FakeImap::start().await,
        chain: Arc::new(TextChain::new().with_source(StubPdfReader)),
        stop_sender,
        stop,
    }
}

impl Fixture {
    async fn sync(&mut self, account: &MailAccount, folder: &str) -> SyncReport {
        let mut session = open_session_plain(
            self.server.address(),
            account,
            &Credential::AppPassword("pw"),
            WAIT,
        )
        .await
        .unwrap();
        let mut options = RunOptions {
            now: the_time(),
            silence: SILENCE,
            system_labels: None,
            on_progress: &mut |_progress: Progress| {},
        };
        sync_folder_at(
            &mut session,
            account,
            folder,
            &mut self.index,
            &self.chain,
            &self.stop,
            &mut options,
        )
        .await
        .unwrap()
    }

    fn only_mail(&self, folder: &str) -> DocumentId {
        let found = self.index.mails_in("anna", folder).unwrap();
        assert_eq!(found.len(), 1, "one mail expected in {folder}");
        found[0].header.id
    }
}

fn plain_mail(message_id: &str, subject: &str, body: &str) -> Vec<u8> {
    format!(
        "From: Ada <ada@example.org>\r\nTo: anna@example.org\r\nSubject: {subject}\r\n\
         Message-ID: <{message_id}>\r\nDate: Mon, 20 Jul 2026 10:00:00 +0000\r\n\
         Content-Type: text/plain; charset=utf-8\r\n\r\n{body}\r\n"
    )
    .into_bytes()
}

fn mail_with_attachment(message_id: &str, file_name: &str, content: &[u8]) -> Vec<u8> {
    format!(
        "From: Ada <ada@example.org>\r\nTo: anna@example.org\r\nSubject: With {file_name}\r\n\
         Message-ID: <{message_id}>\r\nDate: Mon, 20 Jul 2026 10:00:00 +0000\r\n\
         MIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=\"b1\"\r\n\r\n\
         --b1\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nSee the attachment.\r\n\
         --b1\r\nContent-Type: application/pdf; name=\"{file_name}\"\r\n\
         Content-Disposition: attachment; filename=\"{file_name}\"\r\n\
         Content-Transfer-Encoding: base64\r\n\r\n{}\r\n--b1--\r\n",
        STANDARD.encode(content)
    )
    .into_bytes()
}

fn folder(validity: u32, mails: Vec<FakeMail>) -> FakeFolder {
    FakeFolder { validity, mails }
}

#[tokio::test]
async fn a_new_mail_comes_in_and_is_never_marked_as_read() {
    let mut fixture = fixture().await;
    fixture.server.set_folder(
        "INBOX",
        folder(
            7,
            vec![fake_mail(
                1,
                &plain_mail("m1@example.org", "Rent", "Please pay the rent"),
            )],
        ),
    );

    let report = fixture.sync(&account(MailKind::Imap, false), "INBOX").await;

    assert_eq!(report.added, 1);
    let id = fixture.only_mail("INBOX");
    let header = &fixture.index.mails_in("anna", "INBOX").unwrap()[0].header;
    assert_eq!(header.subject, "Rent");
    assert_eq!(header.sender, "Ada <ada@example.org>");
    assert_eq!(header.flags, "\\Seen");
    assert_eq!(header.message_id.as_deref(), Some("m1@example.org"));
    let text = fixture.index.document_text(id).unwrap().unwrap();
    assert!(text.contains("Please pay the rent"));
    let log = fixture.server.take_log();
    assert!(log.iter().any(|command| command.contains("BODY.PEEK[]")));
    assert!(log.iter().all(|command| !command.contains("STORE")));
    assert!(log
        .iter()
        .all(|command| !command.contains("BODY[]") || command.contains("PEEK")));
}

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
    let mut fixture = fixture().await;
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
    let mut fixture = fixture().await;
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
    let mut fixture = fixture().await;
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
    let mut fixture = fixture().await;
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

#[tokio::test]
async fn a_second_run_fetches_nothing_twice_and_a_later_mail_only_once() {
    let mut fixture = fixture().await;
    let first = fake_mail(1, &plain_mail("m1@example.org", "One", "first"));
    fixture
        .server
        .set_folder("INBOX", folder(7, vec![first.clone()]));
    let imap = account(MailKind::Imap, false);
    fixture.sync(&imap, "INBOX").await;
    fixture.server.take_log();

    let again = fixture.sync(&imap, "INBOX").await;

    assert!(!again.changed());
    let log = fixture.server.take_log();
    assert!(
        log.iter().all(|command| !command.contains("BODY.PEEK[]")),
        "{log:?}"
    );

    let second = fake_mail(2, &plain_mail("m2@example.org", "Two", "second"));
    fixture
        .server
        .set_folder("INBOX", folder(7, vec![first, second]));
    let later = fixture.sync(&imap, "INBOX").await;

    assert_eq!(later.added, 1);
    let later_log = fixture.server.take_log();
    assert!(later_log
        .iter()
        .any(|command| command == "UID FETCH 2 (UID INTERNALDATE BODY.PEEK[])"));
    assert_eq!(fixture.index.mails_in("anna", "INBOX").unwrap().len(), 2);
}

#[tokio::test]
async fn a_renumbered_folder_is_matched_again_without_a_second_document() {
    let mut fixture = fixture().await;
    let raw = plain_mail("m1@example.org", "Rent", "Please pay the rent");
    fixture
        .server
        .set_folder("INBOX", folder(7, vec![fake_mail(1, &raw)]));
    let imap = account(MailKind::Imap, false);
    fixture.sync(&imap, "INBOX").await;
    let id = fixture.only_mail("INBOX");

    fixture
        .server
        .set_folder("INBOX", folder(8, vec![fake_mail(4, &raw)]));
    let report = fixture.sync(&imap, "INBOX").await;

    assert!(report.uidvalidity_changed);
    assert_eq!(report.added, 0);
    assert_eq!(report.known, 1);
    assert_eq!(fixture.only_mail("INBOX"), id);
    let places = fixture.index.mail_places(id).unwrap();
    assert_eq!(places.len(), 1);
    assert_eq!((places[0].uidvalidity, places[0].uid), (8, 4));
    let state = fixture
        .index
        .mail_sync_state("anna", "INBOX")
        .unwrap()
        .unwrap();
    assert_eq!((state.uidvalidity, state.last_uid), (8, 4));
    assert_eq!(report.gone, 0);
}

#[tokio::test]
async fn a_gmail_mail_with_two_labels_is_one_document_with_a_place_per_label() {
    let mut fixture = fixture().await;
    let mut labelled = fake_mail(5, &plain_mail("g1@example.org", "Invoice", "Invoice 4711"));
    labelled.labels = vec!["\\Inbox".to_owned(), "Rechnungen".to_owned()];
    fixture
        .server
        .set_folder(ALL_MAIL, folder(3, vec![labelled.clone()]));
    let gmail = account(MailKind::Gmail, false);

    let report = fixture.sync(&gmail, ALL_MAIL).await;

    assert_eq!(report.added, 1);
    let id = fixture.only_mail(ALL_MAIL);
    assert_eq!(fixture.only_mail("INBOX"), id);
    assert_eq!(fixture.only_mail("Rechnungen"), id);
    let folders: Vec<String> = fixture
        .index
        .mail_places(id)
        .unwrap()
        .into_iter()
        .map(|place| place.folder)
        .collect();
    assert_eq!(folders, ["INBOX", "Rechnungen", ALL_MAIL]);

    labelled.labels = vec!["\\Inbox".to_owned()];
    fixture
        .server
        .set_folder(ALL_MAIL, folder(3, vec![labelled]));
    let relabelled = fixture.sync(&gmail, ALL_MAIL).await;

    assert!(!relabelled.changed());
    assert!(fixture
        .index
        .mails_in("anna", "Rechnungen")
        .unwrap()
        .is_empty());
    assert_eq!(fixture.only_mail("INBOX"), id);
}

#[tokio::test]
async fn a_mail_that_vanishes_is_marked_gone_and_its_text_stays() {
    let mut fixture = fixture().await;
    fixture.server.set_folder(
        "INBOX",
        folder(
            7,
            vec![
                fake_mail(
                    1,
                    &plain_mail("m1@example.org", "Rent", "Please pay the rent"),
                ),
                fake_mail(2, &plain_mail("m2@example.org", "Stays", "still here")),
            ],
        ),
    );
    let imap = account(MailKind::Imap, false);
    fixture.sync(&imap, "INBOX").await;

    fixture.server.set_folder(
        "INBOX",
        folder(
            7,
            vec![fake_mail(
                2,
                &plain_mail("m2@example.org", "Stays", "still here"),
            )],
        ),
    );
    let report = fixture.sync(&imap, "INBOX").await;

    assert_eq!(report.gone, 1);
    let lost = fixture
        .index
        .mail_by_message_id("anna", "m1@example.org")
        .unwrap()
        .unwrap();
    assert_eq!(lost.gone_since, Some(the_time()));
    let text = fixture.index.document_text(lost.id).unwrap().unwrap();
    assert!(text.contains("Please pay the rent"));
    let kept = fixture
        .index
        .mail_by_message_id("anna", "m2@example.org")
        .unwrap()
        .unwrap();
    assert_eq!(kept.gone_since, None);
}

#[tokio::test]
async fn a_pdf_attachment_gives_its_text_and_the_same_one_in_another_mail_is_one_document() {
    let mut fixture = fixture().await;
    let pdf = b"%PDF-stub the rent is due";
    fixture.server.set_folder(
        "INBOX",
        folder(
            7,
            vec![
                fake_mail(1, &mail_with_attachment("a1@example.org", "rent.pdf", pdf)),
                fake_mail(2, &mail_with_attachment("a2@example.org", "again.pdf", pdf)),
            ],
        ),
    );

    let report = fixture.sync(&account(MailKind::Imap, false), "INBOX").await;

    assert_eq!(report.added, 2);
    assert!(report.attachment_failures.is_empty());
    let first = fixture
        .index
        .mail_by_message_id("anna", "a1@example.org")
        .unwrap()
        .unwrap();
    let second = fixture
        .index
        .mail_by_message_id("anna", "a2@example.org")
        .unwrap()
        .unwrap();
    let first_attachment = fixture.index.attachments_of(first.id).unwrap();
    let second_attachment = fixture.index.attachments_of(second.id).unwrap();
    assert_eq!(first_attachment.len(), 1);
    assert_eq!(first_attachment[0].file_name, "rent.pdf");
    assert_eq!(first_attachment[0].document, second_attachment[0].document);
    let text = fixture
        .index
        .document_text(first_attachment[0].document)
        .unwrap()
        .unwrap();
    assert!(text.contains("the rent is due"));
}

#[tokio::test]
async fn an_attachment_that_cannot_be_read_is_reported_and_the_mail_is_in_anyway() {
    let mut fixture = fixture().await;
    fixture.server.set_folder(
        "INBOX",
        folder(
            7,
            vec![fake_mail(
                1,
                &mail_with_attachment("e1@example.org", "locked.pdf", b"%PDF ENCRYPTED"),
            )],
        ),
    );

    let report = fixture.sync(&account(MailKind::Imap, false), "INBOX").await;

    assert_eq!(report.added, 1);
    assert_eq!(report.attachment_failures.len(), 1);
    assert_eq!(report.attachment_failures[0].file_name, "locked.pdf");
    let id = fixture.only_mail("INBOX");
    let text = fixture.index.document_text(id).unwrap().unwrap();
    assert!(text.contains("See the attachment."));
    let attachments = fixture.index.attachments_of(id).unwrap();
    assert_eq!(attachments.len(), 1);
    let attachment_text = fixture
        .index
        .document_text(attachments[0].document)
        .unwrap()
        .unwrap_or_default();
    assert!(attachment_text.trim().is_empty());
}

#[tokio::test]
async fn an_account_that_skips_attachments_keeps_the_mail_and_no_attachment() {
    let mut fixture = fixture().await;
    fixture.server.set_folder(
        "INBOX",
        folder(
            7,
            vec![fake_mail(
                1,
                &mail_with_attachment("s1@example.org", "rent.pdf", b"%PDF-stub text"),
            )],
        ),
    );

    let report = fixture.sync(&account(MailKind::Imap, true), "INBOX").await;

    assert_eq!(report.added, 1);
    let id = fixture.only_mail("INBOX");
    assert!(fixture.index.attachments_of(id).unwrap().is_empty());
}

fn numbered_mails(count: u32) -> Vec<FakeMail> {
    (1..=count)
        .map(|uid| {
            fake_mail(
                uid,
                &plain_mail(
                    &format!("m{uid}@example.org"),
                    &format!("Mail {uid}"),
                    "text",
                ),
            )
        })
        .collect()
}

#[tokio::test]
async fn the_newest_mails_are_fetched_first() {
    let mut fixture = fixture().await;
    fixture
        .server
        .set_folder("INBOX", folder(7, numbered_mails(30)));

    fixture.sync(&account(MailKind::Imap, false), "INBOX").await;

    let fetched: Vec<String> = fixture
        .server
        .take_log()
        .into_iter()
        .filter(|command| command.contains("BODY.PEEK[]"))
        .filter_map(|command| {
            command
                .strip_prefix("UID FETCH ")
                .and_then(|rest| rest.split(' ').next())
                .map(str::to_owned)
        })
        .collect();
    assert_eq!(fetched.len(), 2);
    assert!(fetched[0].starts_with("30,29,"), "{fetched:?}");
    assert!(fetched[1].ends_with(",2,1"), "{fetched:?}");
}

#[tokio::test]
async fn an_interrupted_run_and_a_new_run_store_every_mail_exactly_once() {
    let mut fixture = fixture().await;
    fixture
        .server
        .set_folder("INBOX", folder(7, numbered_mails(30)));
    let imap = account(MailKind::Imap, false);
    let mut session = open_session_plain(
        fixture.server.address(),
        &imap,
        &Credential::AppPassword("pw"),
        WAIT,
    )
    .await
    .unwrap();
    let stopper = &fixture.stop_sender;
    let mut options = RunOptions {
        now: the_time(),
        silence: SILENCE,
        system_labels: None,
        on_progress: &mut |_progress: Progress| {
            stopper.send(true).unwrap();
        },
    };
    let interrupted = sync_folder_at(
        &mut session,
        &imap,
        "INBOX",
        &mut fixture.index,
        &fixture.chain,
        &fixture.stop,
        &mut options,
    )
    .await
    .unwrap();
    assert!(interrupted.interrupted);
    assert_eq!(fixture.index.mails_in("anna", "INBOX").unwrap().len(), 25);
    assert!(fixture
        .index
        .mail_sync_state("anna", "INBOX")
        .unwrap()
        .is_none());
    fixture.stop_sender.send(false).unwrap();

    let resumed = fixture.sync(&imap, "INBOX").await;

    assert_eq!(resumed.added, 5);
    let mut uids: Vec<u32> = fixture
        .index
        .mails_in("anna", "INBOX")
        .unwrap()
        .iter()
        .map(|entry| entry.place.uid)
        .collect();
    uids.sort_unstable();
    assert_eq!(uids, (1..=30).collect::<Vec<u32>>());
}

#[tokio::test]
async fn a_server_that_goes_silent_mid_fetch_ends_the_run_instead_of_hanging() {
    let mut fixture = fixture().await;
    fixture
        .server
        .set_folder("INBOX", folder(7, numbered_mails(5)));
    let imap = account(MailKind::Imap, false);
    fixture.server.go_silent_on_body_fetch(true);
    let mut session = open_session_plain(
        fixture.server.address(),
        &imap,
        &Credential::AppPassword("pw"),
        WAIT,
    )
    .await
    .unwrap();
    let mut options = RunOptions {
        now: the_time(),
        silence: Duration::from_millis(200),
        system_labels: None,
        on_progress: &mut |_progress: Progress| {},
    };
    let outcome = tokio::time::timeout(
        Duration::from_secs(10),
        sync_folder_at(
            &mut session,
            &imap,
            "INBOX",
            &mut fixture.index,
            &fixture.chain,
            &fixture.stop,
            &mut options,
        ),
    )
    .await
    .expect("the run must end by itself");
    assert!(matches!(outcome, Err(MailError::TimedOut)), "{outcome:?}");

    fixture.server.go_silent_on_body_fetch(false);
    fixture.sync(&imap, "INBOX").await;
    assert_eq!(fixture.index.mails_in("anna", "INBOX").unwrap().len(), 5);
}

#[tokio::test]
async fn a_mail_another_client_moved_to_another_folder_leaves_no_dead_place_behind() {
    let mut fixture = fixture().await;
    let raw = plain_mail("m1@example.org", "Rent", "Please pay the rent");
    fixture
        .server
        .set_folder("INBOX", folder(7, vec![fake_mail(1, &raw)]));
    fixture.server.set_folder("Archiv", folder(9, Vec::new()));
    let imap = account(MailKind::Imap, false);
    fixture.sync(&imap, "INBOX").await;
    let id = fixture.only_mail("INBOX");

    fixture.server.set_folder("INBOX", folder(7, Vec::new()));
    fixture
        .server
        .set_folder("Archiv", folder(9, vec![fake_mail(4, &raw)]));
    fixture.sync(&imap, "Archiv").await;
    let report = fixture.sync(&imap, "INBOX").await;

    assert_eq!(report.gone, 0);
    assert!(fixture.index.mails_in("anna", "INBOX").unwrap().is_empty());
    assert_eq!(fixture.only_mail("Archiv"), id);
    let places = fixture.index.mail_places(id).unwrap();
    assert_eq!(places.len(), 1);
    assert_eq!(places[0].folder, "Archiv");
    let header = &fixture.index.mails_in("anna", "Archiv").unwrap()[0].header;
    assert!(header.gone_since.is_none());
}

#[tokio::test]
async fn a_wider_since_reads_the_older_mails_that_the_first_run_left_out() {
    let mut fixture = fixture().await;
    fixture
        .server
        .set_folder("INBOX", folder(7, numbered_mails(2)));
    fixture.server.answer_search_with(vec![2]);
    let mut months = account(MailKind::Imap, false);
    months.since = MailSince::Months(1);

    let first = fixture.sync(&months, "INBOX").await;

    assert_eq!(first.added, 1);
    assert_eq!(fixture.index.mails_in("anna", "INBOX").unwrap().len(), 1);

    let everything = account(MailKind::Imap, false);
    let widened = fixture.sync(&everything, "INBOX").await;

    assert_eq!(widened.added, 1);
    assert_eq!(fixture.index.mails_in("anna", "INBOX").unwrap().len(), 2);
}

#[tokio::test]
async fn gmail_system_labels_become_the_folders_the_server_marked_for_them() {
    let mut fixture = fixture().await;
    let all_mail = "[Google Mail]/Alle Nachrichten";
    let sent = "[Google Mail]/Gesendet";
    fixture
        .server
        .set_listed(&[("\\All", all_mail), ("\\Sent", sent), ("", "INBOX")]);
    let mut labelled = fake_mail(5, &plain_mail("g1@example.org", "Reply", "Thanks"));
    labelled.labels = vec!["\\Sent".to_owned()];
    fixture
        .server
        .set_folder(all_mail, folder(3, vec![labelled]));

    fixture
        .sync(&account(MailKind::Gmail, false), all_mail)
        .await;

    let id = fixture.only_mail(all_mail);
    assert_eq!(fixture.only_mail(sent), id);
}

#[tokio::test]
async fn a_server_that_never_answers_examine_ends_the_run_with_a_timeout() {
    let mut fixture = fixture().await;
    fixture
        .server
        .set_folder("INBOX", folder(7, numbered_mails(1)));
    let imap = account(MailKind::Imap, false);
    let mut session = open_session_plain(
        fixture.server.address(),
        &imap,
        &Credential::AppPassword("pw"),
        WAIT,
    )
    .await
    .unwrap();
    fixture.server.go_silent_on_examine(true);
    let mut options = RunOptions {
        now: the_time(),
        silence: Duration::from_millis(200),
        system_labels: None,
        on_progress: &mut |_progress: Progress| {},
    };

    let outcome = tokio::time::timeout(
        Duration::from_secs(10),
        sync_folder_at(
            &mut session,
            &imap,
            "INBOX",
            &mut fixture.index,
            &fixture.chain,
            &fixture.stop,
            &mut options,
        ),
    )
    .await
    .expect("the run must end by itself");

    assert!(matches!(outcome, Err(MailError::TimedOut)), "{outcome:?}");
}

mod actions_validity {
    use ncrs_index::MailPlace;
    use ncrs_mail::{
        find_place_by_message_id, mark_seen, move_to, open_session_plain, Credential, ImapSession,
    };

    use super::{account, fake_mail, FakeFolder, FakeImap, MailKind, WAIT};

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
            &account(MailKind::Imap, false),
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

    #[tokio::test]
    async fn the_place_after_a_move_carries_the_validity_and_uid_of_the_new_folder() {
        let (server, mut session) = server_and_session().await;
        server.set_folder(
            "Archive",
            FakeFolder {
                validity: 9,
                mails: vec![fake_mail(12, b"Subject: x\r\n\r\nbody\r\n")],
            },
        );

        let found =
            find_place_by_message_id(&mut session, "anna", "Archive", "<1@example.org>").await;

        assert_eq!(
            found.unwrap(),
            Some(MailPlace {
                account: "anna".to_owned(),
                folder: "Archive".to_owned(),
                uidvalidity: 9,
                uid: 12,
            })
        );
    }

    #[tokio::test]
    async fn a_mail_the_folder_does_not_hold_has_no_place() {
        let (server, mut session) = server_and_session().await;
        server.set_folder(
            "Archive",
            FakeFolder {
                validity: 9,
                mails: Vec::new(),
            },
        );

        let found =
            find_place_by_message_id(&mut session, "anna", "Archive", "<1@example.org>").await;

        assert_eq!(found.unwrap(), None);
    }
}

/// The next event that says how the sync stands; the progress of a run is not one.
async fn next_verdict<S>(events: &mut std::pin::Pin<&mut S>, wait: Duration) -> Option<SyncEvent>
where
    S: futures_util::Stream<Item = SyncEvent>,
{
    tokio::time::timeout(wait, async {
        loop {
            match events.next().await? {
                SyncEvent::Progress { .. } | SyncEvent::Changed { .. } => {}
                other => return Some(other),
            }
        }
    })
    .await
    .ok()
    .flatten()
}

#[tokio::test]
async fn an_inbox_run_that_keeps_failing_is_not_started_again_at_once() {
    let imap = FakeImap::start().await;
    imap.set_listed(&[("\\HasNoChildren", "INBOX")]);
    imap.set_folder(
        "INBOX",
        FakeFolder {
            validity: 1,
            mails: vec![fake_mail(1, &plain_mail("one@example.org", "One", "first"))],
        },
    );
    imap.deliver_on_next_idle(fake_mail(
        2,
        &plain_mail("two@example.org", "Two", "second"),
    ));
    imap.omit_validity_after_delivery();
    let secrets = Arc::new(InMemoryMailSecrets::new());
    secrets
        .set("anna", SecretKind::AppPassword, "app password")
        .unwrap();
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("index.db");
    let (stop, signal) = watch::channel(false);
    let events = watch_plain(
        imap.address(),
        account(MailKind::Imap, false),
        secrets,
        Arc::new(TextChain::new()),
        move || Index::create_plain(&path),
        signal,
    );
    futures_util::pin_mut!(events);

    assert_eq!(
        next_verdict(&mut events, WAIT).await,
        Some(SyncEvent::Online)
    );
    let failed = next_verdict(&mut events, WAIT).await;
    assert!(matches!(failed, Some(SyncEvent::Failed(_))), "{failed:?}");
    let again = next_verdict(&mut events, Duration::from_millis(500)).await;
    assert_eq!(again, None, "the failing run was started again at once");

    stop.send(true).unwrap();
    let examines = imap
        .take_log()
        .iter()
        .filter(|command| command.starts_with("EXAMINE"))
        .count();
    assert!(examines <= 5, "{examines} EXAMINE commands");
}

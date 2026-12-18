#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a failing assertion is the signal"
)]

use std::sync::Arc;

use chrono::{TimeZone as _, Utc};
use ncrs_config::config::{MailAccount, MailKind, MailSecurity, MailServer, MailSince};
use ncrs_index::{ContentHash, InMemoryKeyStore, Index, MailPlace, NewMail};
use ncrs_intake::TextChain;
use ncrs_mail::InMemoryMailSecrets;

use super::LiveSource;
use crate::source::{MailRef, MailSource as _, SourceError};

fn account(id: &str) -> MailAccount {
    MailAccount {
        id: id.to_owned(),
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
        folders: vec!["INBOX".to_owned(), "Rechnungen".to_owned()],
        since: MailSince::All,
        skip_attachments: false,
        learn: true,
        paused: false,
    }
}

fn new_mail(seed: u8, folder: &str, uid: u32, flags: &str) -> NewMail {
    NewMail {
        hash: ContentHash([seed; 32]),
        place: MailPlace {
            account: "privat".to_owned(),
            folder: folder.to_owned(),
            uidvalidity: 1,
            uid,
        },
        message_id: Some(format!("<{seed}@example.test>")),
        references: Vec::new(),
        sender: "Stadtwerke <kontakt@example.test>".to_owned(),
        recipients: "privat@example.test".to_owned(),
        subject: format!("Rechnung {seed}"),
        sent_at: Some(
            Utc.with_ymd_and_hms(2026, 11, u32::from(seed), 8, 0, 0)
                .unwrap(),
        ),
        flags: flags.to_owned(),
        received_at: Utc.with_ymd_and_hms(2026, 11, 20, 8, 0, 0).unwrap(),
        text: "Abbuchung am 05.12.".to_owned(),
    }
}

struct Fixture {
    _dir: tempfile::TempDir,
    path: std::path::PathBuf,
    source: LiveSource,
    first: ncrs_index::DocumentId,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("index.db");
    let mut index = Index::create_plain(&path).unwrap();
    let first = index.insert_mail(&new_mail(1, "INBOX", 10, "")).unwrap().id;
    index
        .insert_mail(&new_mail(2, "INBOX", 11, "\\Seen \\Answered"))
        .unwrap();
    let gone = index.insert_mail(&new_mail(3, "INBOX", 12, "")).unwrap().id;
    index.mark_gone(gone, Utc::now()).unwrap();
    index
        .insert_mail(&new_mail(4, "Rechnungen", 1, "\\Seen"))
        .unwrap();
    drop(index);
    let source = LiveSource::new(
        vec![account("privat")],
        path.clone(),
        Arc::new(InMemoryKeyStore::empty()),
        Arc::new(InMemoryMailSecrets::new()),
        Arc::new(TextChain::new()),
    );
    Fixture {
        _dir: dir,
        path,
        source,
        first,
    }
}

#[test]
fn mailboxes_count_the_mails_the_server_still_has() {
    let fixture = fixture();
    let boxes = fixture.source.mailboxes().unwrap();
    assert_eq!(boxes.len(), 2);
    let inbox = &boxes[0];
    assert!(inbox.is_inbox);
    assert_eq!((inbox.total, inbox.unread), (2, 1));
    assert_eq!(boxes[1].folder_label, "Rechnungen");
    assert_eq!((boxes[1].total, boxes[1].unread), (1, 0));
}

#[test]
fn the_list_carries_flags_and_the_gone_mail() {
    let fixture = fixture();
    let items = fixture.source.list("privat", "INBOX").unwrap();
    assert_eq!(items.len(), 3);
    assert!(items[0].unread && !items[0].answered);
    assert!(!items[1].unread && items[1].answered);
    assert!(items[2].gone_since.is_some());
    assert_eq!(
        fixture.source.list("nobody", "INBOX"),
        Err(SourceError::NotFound)
    );
}

#[test]
fn reading_gives_the_text_without_the_search_lines() {
    let fixture = fixture();
    let body = fixture.source.read(fixture.first).unwrap();
    assert_eq!(body.text, "Abbuchung am 05.12.");
    assert_eq!(body.from, "Stadtwerke <kontakt@example.test>");
    assert_eq!(body.to, "privat@example.test");
}

#[test]
fn a_mail_without_a_place_can_still_be_read() {
    let fixture = fixture();
    let index = Index::open(&fixture.path, &InMemoryKeyStore::empty()).unwrap();
    let place = index.mail_places(fixture.first).unwrap().remove(0);
    index.remove_location(fixture.first, &place).unwrap();
    drop(index);
    assert_eq!(
        fixture.source.read(fixture.first).unwrap().text,
        "Abbuchung am 05.12."
    );
}

#[test]
fn a_send_that_fails_before_the_server_keeps_the_draft_it_would_replace() {
    let fixture = fixture();
    let draft = ncrs_mail::DraftRef {
        folder: "Drafts".to_owned(),
        message_id: "draft-1@example.test".to_owned(),
    };
    let outgoing = |account: &str| ncrs_mail::Outgoing {
        account: account.to_owned(),
        to: Vec::new(),
        cc: Vec::new(),
        bcc: Vec::new(),
        subject: String::new(),
        text: String::new(),
        attachments: Vec::new(),
        in_reply_to: None,
        references: Vec::new(),
        replaces_draft: Some(draft.clone()),
    };
    let mut progress = |_done: u64, _total: u64| {};
    // The account is not configured: the failure comes before any server is asked.
    let unknown = fixture
        .source
        .send(&outgoing("nobody"), &mut progress)
        .unwrap_err();
    assert_eq!(unknown.draft, Some(draft.clone()));
    // The account has no saved password.
    let no_secret = fixture
        .source
        .send(&outgoing("privat"), &mut progress)
        .unwrap_err();
    assert_eq!(no_secret.draft, Some(draft));
}

#[test]
fn an_action_without_a_secret_says_the_password_is_missing() {
    let fixture = fixture();
    let mail = MailRef {
        id: fixture.first,
        account: "privat".to_owned(),
        folder: "INBOX".to_owned(),
    };
    assert_eq!(
        fixture.source.delete(&mail),
        Err(SourceError::PasswordRejected)
    );
    let unknown = MailRef {
        account: "nobody".to_owned(),
        ..mail
    };
    assert_eq!(
        fixture.source.mark_seen(&unknown),
        Err(SourceError::NotFound)
    );
    assert_eq!(fixture.source.list("privat", "INBOX").unwrap().len(), 3);
}

fn gmail_account() -> MailAccount {
    MailAccount {
        kind: MailKind::Gmail,
        ..account("privat")
    }
}

fn progress_in(folder: &str) -> ncrs_mail::SyncEvent {
    ncrs_mail::SyncEvent::Progress {
        folder: folder.to_owned(),
        done: 3,
        total: 9,
    }
}

fn changed_in(folder: &str) -> ncrs_mail::SyncEvent {
    ncrs_mail::SyncEvent::Changed {
        folder: folder.to_owned(),
    }
}

#[test]
fn gmail_all_mail_progress_and_changes_are_told_as_the_inbox() {
    let gmail = gmail_account();
    assert_eq!(
        super::event_of(progress_in("[Gmail]/All Mail"), &gmail),
        crate::source::MailEvent::Progress(crate::source::SyncProgress {
            account: "privat".to_owned(),
            folder: "INBOX".to_owned(),
            done: 3,
            of: 9,
        })
    );
    assert_eq!(
        super::event_of(changed_in("[Gmail]/All Mail"), &gmail),
        crate::source::MailEvent::Changed {
            account: "privat".to_owned(),
            folder: "INBOX".to_owned(),
        }
    );
}

#[test]
fn an_imap_account_tells_the_folder_that_was_read() {
    let imap = account("privat");
    assert_eq!(
        super::event_of(changed_in("Rechnungen"), &imap),
        crate::source::MailEvent::Changed {
            account: "privat".to_owned(),
            folder: "Rechnungen".to_owned(),
        }
    );
    assert_eq!(
        super::event_of(ncrs_mail::SyncEvent::Online, &imap),
        crate::source::MailEvent::Online {
            account: "privat".to_owned()
        }
    );
}

#[test]
fn a_watch_without_a_saved_sign_in_fails_visibly_not_silently() {
    use iced::futures::StreamExt as _;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("index.db");
    Index::create_plain(&path).unwrap();
    let source = LiveSource::new(
        vec![MailAccount {
            kind: MailKind::Outlook,
            ..account("privat")
        }],
        path,
        Arc::new(InMemoryKeyStore::empty()),
        Arc::new(InMemoryMailSecrets::new()),
        Arc::new(TextChain::new()),
    );
    let first = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(async { source.watch("privat", "INBOX").next().await });
    assert_eq!(
        first,
        Some(crate::source::MailEvent::Failed {
            account: "privat".to_owned(),
            error: SourceError::SignInExpired,
        })
    );
}

#[test]
fn a_missing_index_is_told_apart_from_other_failures() {
    let dir = tempfile::tempdir().unwrap();
    let source = LiveSource::new(
        vec![account("privat")],
        dir.path().join("index.db"),
        Arc::new(InMemoryKeyStore::empty()),
        Arc::new(InMemoryMailSecrets::new()),
        Arc::new(TextChain::new()),
    );
    assert_eq!(source.mailboxes(), Err(SourceError::NoIndex));
    assert_eq!(source.address_suggestions("a"), Err(SourceError::NoIndex));
}

#[test]
fn a_mail_with_a_filed_attachment_says_where_the_file_lies() {
    use ncrs_index::{
        ContentHash, DocumentFields, DocumentSource, DocumentStatus, FieldOrigin, NewDocument,
    };

    let dir = tempfile::tempdir().unwrap();
    let mut index = Index::create_plain(&dir.path().join("index.db")).unwrap();
    let mail = index.insert_mail(&new_mail(1, "INBOX", 10, "")).unwrap().id;
    index.insert_mail(&new_mail(2, "INBOX", 11, "")).unwrap();
    let hash = ContentHash([9; 32]);
    index
        .link_attachment(mail, "2", "Rechnung.pdf", &hash, 10, "Rechnung")
        .unwrap();
    let file = index
        .insert_document(&NewDocument {
            hash,
            path: ncrs_ui_kit::snapshot_support::native_separators(
                "/Users/m/Documents/Rechnungen/2026/2026-11-21 Rechnung.pdf",
            )
            .into(),
            source: DocumentSource::Archive,
            received_at: Utc.with_ymd_and_hms(2026, 11, 21, 8, 0, 0).unwrap(),
            stamp: None,
        })
        .unwrap();
    index
        .set_document_status(file, DocumentStatus::Filed)
        .unwrap();
    index
        .set_document_fields(
            file,
            &DocumentFields {
                kind: Some("Rechnung".to_owned()),
                ..DocumentFields::default()
            },
            |_| FieldOrigin::Manual,
        )
        .unwrap();
    let items = super::reading::list(
        &account("privat"),
        "INBOX",
        &index,
        std::path::Path::new(&ncrs_ui_kit::snapshot_support::native_separators(
            "/Users/m",
        )),
        ncrs_i18n::Language::German,
    )
    .unwrap();
    let filed = items.iter().find(|item| item.id == mail).unwrap();
    assert_eq!(
        filed.status,
        Some(ncrs_ui_kit::hermes_state::HermesFileState::Filed)
    );
    assert_eq!(
        filed.detail,
        ncrs_ui_kit::snapshot_support::native_separators(
            "Erkannt: Rechnung \u{b7} \u{2192} ~/Documents/Rechnungen/2026/2026-11-21 R\u{2026}ung.pdf"
        )
    );
    let plain = items.iter().find(|item| item.id != mail).unwrap();
    assert_eq!((plain.status, plain.detail.as_str()), (None, ""));
}

#[test]
fn the_shared_folder_names_are_shown_in_the_words_of_the_language() {
    use crate::texts::folder_name_shown;
    assert_eq!(
        folder_name_shown("INBOX", ncrs_i18n::Language::German),
        "Posteingang"
    );
    assert_eq!(
        folder_name_shown("Drafts", ncrs_i18n::Language::German),
        "Entwürfe"
    );
    assert_eq!(
        folder_name_shown("INBOX", ncrs_i18n::Language::English),
        "Inbox"
    );
    assert_eq!(
        folder_name_shown("Rechnungen", ncrs_i18n::Language::German),
        "Rechnungen"
    );
}

#[test]
fn a_folder_named_in_the_config_by_its_shown_name_is_read_by_the_server_name() {
    let mut fixture = fixture();
    let index = Index::open(&fixture.path, &InMemoryKeyStore::empty()).unwrap();
    index
        .save_mail_server_folders(
            "privat",
            &[("INBOX.Drafts".to_owned(), "Entwürfe".to_owned())],
        )
        .unwrap();
    drop(index);
    let mut named = account("privat");
    named.folders = vec!["Entwürfe".to_owned()];
    fixture.source.accounts = vec![named];

    let boxes = fixture.source.mailboxes().unwrap();

    assert_eq!(boxes.len(), 1);
    assert_eq!(boxes[0].folder, "INBOX.Drafts");
}

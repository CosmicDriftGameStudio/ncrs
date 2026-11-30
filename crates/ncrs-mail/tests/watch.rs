#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    clippy::indexing_slicing,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

//! A sync that cannot even connect says why, instead of staying silent.

use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt as _;
use ncrs_config::config::{MailAccount, MailKind, MailSecurity, MailServer, MailSince};
use ncrs_index::{Index, IndexError};
use ncrs_intake::TextChain;
use ncrs_mail::{watch, InMemoryMailSecrets, MailError, SyncEvent};
use tempfile::TempDir;

const WAIT: Duration = Duration::from_secs(30);

fn outlook() -> MailAccount {
    MailAccount {
        id: "marc".to_owned(),
        name: "Marc".to_owned(),
        address: "marc@devlab.expert".to_owned(),
        user: "marc@devlab.expert".to_owned(),
        kind: MailKind::Outlook,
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

async fn first_event<F>(open_index: F) -> SyncEvent
where
    F: Fn() -> Result<Index, IndexError> + Send + Sync + 'static,
{
    let (_stop, signal) = tokio::sync::watch::channel(false);
    let events = watch(
        outlook(),
        Arc::new(InMemoryMailSecrets::new()),
        Arc::new(TextChain::new()),
        open_index,
        signal,
    );
    futures_util::pin_mut!(events);
    tokio::time::timeout(WAIT, events.next())
        .await
        .expect("an event within the wait")
        .expect("the stream gives an event")
}

#[tokio::test]
async fn an_outlook_account_without_a_saved_sign_in_fails_visibly() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("index.db");
    let event = first_event(move || Index::create_plain(&path)).await;
    assert_eq!(event, SyncEvent::Failed(MailError::LoginExpired));
}

#[tokio::test]
async fn an_index_that_does_not_open_is_reported() {
    let event = first_event(|| Err(IndexError::KeyMissing)).await;
    assert!(
        matches!(event, SyncEvent::Failed(MailError::Index(_))),
        "{event:?}"
    );
}

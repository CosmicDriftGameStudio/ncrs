#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a failing assertion is the signal"
)]

//! The fake server, index and account the sync tests start from. No blanket `dead_code` allowance:
//! every item here is used by both test binaries that include it.

use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, TimeZone as _, Utc};
use tempfile::TempDir;
use tokio::sync::watch;

use ncrs_config::config::{MailAccount, MailKind, MailSecurity, MailServer, MailSince};
use ncrs_index::Index;
use ncrs_intake::TextChain;
use ncrs_mail::{
    open_session_plain, sync_folder_at, Credential, Progress, RunOptions, StopSignal, SyncReport,
    SILENCE,
};

use crate::common::{FakeFolder, FakeImap, FakeMail};

pub const WAIT: Duration = Duration::from_secs(30);

pub fn the_time() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 8, 1, 12, 0, 0).unwrap()
}

pub fn account(kind: MailKind, skip_attachments: bool) -> MailAccount {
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

pub struct Fixture {
    pub _dir: TempDir,
    pub index: Index,
    pub server: FakeImap,
    pub chain: Arc<TextChain>,
    /// Keeps the stop signal open. Only the interruption test sends on it; it is named with a
    /// leading underscore because the other test binary never reads it.
    pub _stop_sender: watch::Sender<bool>,
    pub stop: StopSignal,
}

pub async fn fixture(chain: TextChain) -> Fixture {
    let dir = TempDir::new().unwrap();
    let index = Index::create_plain(&dir.path().join("index.db")).unwrap();
    let (_stop_sender, stop) = watch::channel(false);
    Fixture {
        _dir: dir,
        index,
        server: FakeImap::start().await,
        chain: Arc::new(chain),
        _stop_sender,
        stop,
    }
}

impl Fixture {
    pub async fn sync(&mut self, account: &MailAccount, folder: &str) -> SyncReport {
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
}

pub fn folder(validity: u32, mails: Vec<FakeMail>) -> FakeFolder {
    FakeFolder { validity, mails }
}

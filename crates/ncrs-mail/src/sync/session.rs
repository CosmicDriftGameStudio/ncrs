//! An IMAP connection that stays open: the same sign-in as the connection test.

use std::time::Duration;

use ncrs_config::config::MailAccount;

use crate::connect::{start_session, within, Credential};
use crate::error::MailError;
use crate::transport::{self, Transport};

use super::folder::SILENCE;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);

pub type ImapSession = async_imap::Session<Transport>;

pub async fn open_session(
    account: &MailAccount,
    credential: &Credential<'_>,
) -> Result<ImapSession, MailError> {
    within(CONNECT_TIMEOUT, async {
        let opened = transport::open(&account.imap).await?;
        start_session(opened, account, credential).await
    })
    .await
}

/// The same over a plain connection to `address`, for the tests' fake server.
#[cfg(feature = "test-support")]
pub async fn open_session_plain(
    address: std::net::SocketAddr,
    account: &MailAccount,
    credential: &Credential<'_>,
    timeout: Duration,
) -> Result<ImapSession, MailError> {
    within(timeout, async {
        let opened = transport::open_plain(address).await?;
        start_session(opened, account, credential).await
    })
    .await
}

/// Signs out; a server that does not answer is left behind, everything is in the index already.
pub async fn sign_out(mut session: ImapSession) {
    let _left = tokio::time::timeout(SILENCE, session.logout()).await;
}

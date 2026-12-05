//! Sending: the message is written once, handed to SMTP, and then filed in the Sent folder. A
//! mail that could not be sent is kept as a draft on the server, so nothing typed is lost.

use std::path::PathBuf;

use chrono::Utc;
use ncrs_config::config::{MailAccount, MailKind};

use crate::connect::Credential;
use crate::error::MailError;
use crate::sync::{append_draft, append_sent, ImapSession};

mod mime;
mod smtp;

/// One recipient: the name as the user saw it, if any, and the address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    pub name: Option<String>,
    pub address: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outgoing {
    /// `MailAccount.id`.
    pub account: String,
    pub to: Vec<Address>,
    pub cc: Vec<Address>,
    /// Only in the envelope, never in the message.
    pub bcc: Vec<Address>,
    pub subject: String,
    /// Plain text, already with the quote appended.
    pub text: String,
    pub attachments: Vec<PathBuf>,
    /// The Message-ID of the mail that is answered.
    pub in_reply_to: Option<String>,
    pub references: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SendFailure {
    PasswordRejected,
    SignInExpired,
    /// The host that did not answer.
    Unreachable(String),
    TooLarge,
    /// The server's own words.
    Rejected(String),
    /// The account of the mail is not set up (any more).
    AccountMissing,
    /// The document index does not exist yet.
    NoIndex,
    /// The call ended before it was answered.
    Interrupted,
    Other(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sent {
    /// Unix seconds.
    pub at: i64,
    /// `None`: the server files the mail itself (Gmail), or filing it failed.
    pub sent_folder: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotSent {
    pub failure: SendFailure,
    /// Where the draft now lies; `None` when it could not be saved either.
    pub draft_folder: Option<String>,
}

/// Where the connections go: the account's servers, or the tests' fake ones.
enum Servers {
    Live,
    #[cfg(feature = "test-support")]
    Plain {
        smtp: std::net::SocketAddr,
        imap: std::net::SocketAddr,
    },
}

impl Servers {
    fn smtp(
        &self,
        account: &MailAccount,
        credential: &Credential<'_>,
    ) -> Result<(smtp::Smtp, String), SendFailure> {
        match self {
            Self::Live => {
                let server = account.smtp.as_ref().ok_or_else(|| {
                    SendFailure::Other("the account has no outgoing server".to_owned())
                })?;
                let transport = smtp::connect_to(server, account, credential)?;
                Ok((transport, server.host.clone()))
            }
            #[cfg(feature = "test-support")]
            Self::Plain { smtp, .. } => Ok((
                smtp::connect_plain(*smtp, account, credential),
                smtp.ip().to_string(),
            )),
        }
    }

    async fn imap(
        &self,
        account: &MailAccount,
        credential: &Credential<'_>,
    ) -> Result<ImapSession, MailError> {
        match self {
            Self::Live => crate::sync::open_session(account, credential).await,
            #[cfg(feature = "test-support")]
            Self::Plain { imap, .. } => {
                crate::sync::open_session_plain(
                    *imap,
                    account,
                    credential,
                    std::time::Duration::from_secs(30),
                )
                .await
            }
        }
    }
}

/// Sends the mail; `progress` hears (bytes handed over, bytes in all). The sign-in comes from the
/// caller, who refreshed an Outlook token if it was due.
pub async fn send(
    config: &MailAccount,
    credential: &Credential<'_>,
    outgoing: &Outgoing,
    progress: impl FnMut(u64, u64) + Send,
) -> Result<Sent, NotSent> {
    send_through(&Servers::Live, config, credential, outgoing, progress).await
}

/// Saves the mail as a draft in the account's drafts folder; returns that folder.
pub async fn save_draft(
    config: &MailAccount,
    credential: &Credential<'_>,
    outgoing: &Outgoing,
) -> Result<String, MailError> {
    let raw = written(config, outgoing).await?;
    let mut session = Servers::Live.imap(config, credential).await?;
    let filed = append_draft(&mut session, &raw).await;
    let _signed_out = session.logout().await;
    filed
}

/// `send` over plain connections to fake servers, for the tests.
#[cfg(feature = "test-support")]
pub async fn send_plain(
    smtp: std::net::SocketAddr,
    imap: std::net::SocketAddr,
    config: &MailAccount,
    credential: &Credential<'_>,
    outgoing: &Outgoing,
    progress: impl FnMut(u64, u64) + Send,
) -> Result<Sent, NotSent> {
    send_through(
        &Servers::Plain { smtp, imap },
        config,
        credential,
        outgoing,
        progress,
    )
    .await
}

const LOGIN_CHECK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);

/// Connects to the outgoing server and signs in, without sending: "can this account send".
/// An account without an outgoing server passes, there is nothing to check.
pub async fn test_send_login(
    account: &MailAccount,
    credential: &Credential<'_>,
) -> Result<(), MailError> {
    let Some(server) = &account.smtp else {
        return Ok(());
    };
    let transport = smtp::connect_to(server, account, credential)
        .map_err(|failure| MailError::Protocol(format!("{failure:?}")))?;
    crate::connect::within(
        LOGIN_CHECK_TIMEOUT,
        smtp::check_login(&transport, &server.host, server.port, true),
    )
    .await
}

/// [`test_send_login`] against the tests' fake server.
#[cfg(feature = "test-support")]
pub async fn test_send_login_plain(
    address: std::net::SocketAddr,
    account: &MailAccount,
    credential: &Credential<'_>,
    timeout: std::time::Duration,
) -> Result<(), MailError> {
    let transport = smtp::connect_plain(address, account, credential);
    crate::connect::within(
        timeout,
        smtp::check_login(&transport, &address.ip().to_string(), address.port(), false),
    )
    .await
}

/// The message is written where reading attachments from disk may block.
async fn written(config: &MailAccount, outgoing: &Outgoing) -> Result<Vec<u8>, MailError> {
    let account = config.clone();
    let mail = outgoing.clone();
    let now = Utc::now().timestamp();
    tokio::task::spawn_blocking(move || mime::build(&account, &mail, now))
        .await
        .map_err(|error| MailError::Protocol(format!("writing the message failed: {error}")))?
}

async fn send_through(
    servers: &Servers,
    config: &MailAccount,
    credential: &Credential<'_>,
    outgoing: &Outgoing,
    mut progress: impl FnMut(u64, u64) + Send,
) -> Result<Sent, NotSent> {
    let raw = written(config, outgoing).await.map_err(|error| NotSent {
        failure: SendFailure::Other(error.to_string()),
        draft_folder: None,
    })?;
    let total = u64::try_from(raw.len()).unwrap_or(u64::MAX);
    progress(0, total);
    match deliver(servers, config, credential, outgoing, &raw).await {
        Ok(()) => {
            progress(total, total);
            Ok(Sent {
                at: Utc::now().timestamp(),
                sent_folder: file_as_sent(servers, config, credential, &raw).await,
            })
        }
        Err(failure) => Err(NotSent {
            failure,
            draft_folder: keep_as_draft(servers, config, credential, &raw).await,
        }),
    }
}

async fn deliver(
    servers: &Servers,
    config: &MailAccount,
    credential: &Credential<'_>,
    outgoing: &Outgoing,
    raw: &[u8],
) -> Result<(), SendFailure> {
    let envelope = smtp::envelope_of(config, outgoing)?;
    let (transport, host) = servers.smtp(config, credential)?;
    smtp::deliver(&transport, &envelope, raw, &host, credential).await
}

/// Gmail files what it sent by itself; for every other account the copy is appended.
async fn file_as_sent(
    servers: &Servers,
    config: &MailAccount,
    credential: &Credential<'_>,
    raw: &[u8],
) -> Option<String> {
    if config.kind == MailKind::Gmail {
        return None;
    }
    let mut session = servers.imap(config, credential).await.ok()?;
    let filed = append_sent(&mut session, raw).await.ok();
    let _signed_out = session.logout().await;
    filed
}

async fn keep_as_draft(
    servers: &Servers,
    config: &MailAccount,
    credential: &Credential<'_>,
    raw: &[u8],
) -> Option<String> {
    let mut session = servers.imap(config, credential).await.ok()?;
    let filed = append_draft(&mut session, raw).await.ok();
    let _signed_out = session.logout().await;
    filed
}

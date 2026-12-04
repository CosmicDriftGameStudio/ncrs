//! Signing in and listing the folders: what the account form needs to tell the
//! user that the account works.

use std::fmt;
use std::future::Future;
use std::time::Duration;

use async_imap::error::Error as ImapError;
use async_imap::types::NameAttribute;
use async_imap::{Authenticator, Client};
use futures_util::TryStreamExt as _;
use zeroize::Zeroizing;

use ncrs_config::config::MailAccount;

use crate::error::{Detail, MailError};
use crate::folder_name::FolderName;
use crate::transport::{self, Opened, Transport};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);

/// What the account signs in with.
pub enum Credential<'secret> {
    /// The app password of Gmail and of other IMAP accounts: `LOGIN`.
    AppPassword(&'secret str),
    /// The access token of Outlook: `AUTHENTICATE XOAUTH2`.
    AccessToken(&'secret str),
}

impl fmt::Debug for Credential<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AppPassword(_) => f.write_str("Credential::AppPassword(..)"),
            Self::AccessToken(_) => f.write_str("Credential::AccessToken(..)"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionInfo {
    /// The folders the user can choose from, as the server names them.
    pub folders: Vec<FolderName>,
}

/// Connects, signs in, lists the folders and signs out.
pub async fn test_connection(
    account: &MailAccount,
    credential: &Credential<'_>,
) -> Result<ConnectionInfo, MailError> {
    within(CONNECT_TIMEOUT, async {
        let opened = transport::open(&account.imap).await?;
        list_folders(opened, account, credential).await
    })
    .await
}

/// The same over a plain connection to `address`, for the tests' fake server.
#[cfg(feature = "test-support")]
pub async fn test_connection_plain(
    address: std::net::SocketAddr,
    account: &MailAccount,
    credential: &Credential<'_>,
    timeout: Duration,
) -> Result<ConnectionInfo, MailError> {
    within(timeout, async {
        let opened = transport::open_plain(address).await?;
        list_folders(opened, account, credential).await
    })
    .await
}

pub async fn within<T>(
    timeout: Duration,
    work: impl Future<Output = Result<T, MailError>>,
) -> Result<T, MailError> {
    tokio::time::timeout(timeout, work)
        .await
        .unwrap_or(Err(MailError::TimedOut))
}

/// Reads the greeting if it is still to be read and signs in.
pub async fn start_session(
    opened: Opened,
    account: &MailAccount,
    credential: &Credential<'_>,
) -> Result<async_imap::Session<Transport>, MailError> {
    let mut client = Client::new(opened.transport);
    if !opened.greeting_read {
        match client.read_response().await {
            Ok(Some(_greeting)) => {}
            Ok(None) => {
                return Err(MailError::Unreachable(
                    Detail::said("the server closed the connection")
                        .at(&account.imap.host, account.imap.port),
                ))
            }
            Err(error) => return Err(MailError::Unreachable(Detail::said(&error.to_string()))),
        }
    }
    sign_in(client, account, credential).await
}

async fn list_folders(
    opened: Opened,
    account: &MailAccount,
    credential: &Credential<'_>,
) -> Result<ConnectionInfo, MailError> {
    let mut session = start_session(opened, account, credential).await?;
    let names: Vec<FolderName> = {
        let stream = session
            .list(Some(""), Some("*"))
            .await
            .map_err(protocol_error)?;
        let listed: Vec<_> = stream.try_collect().await.map_err(protocol_error)?;
        listed
            .iter()
            .filter(|name| !name.attributes().contains(&NameAttribute::NoSelect))
            .map(|name| FolderName::from_raw(name.name()))
            .collect()
    };
    // The server may drop the line first; the folders are already read.
    let _signed_out = session.logout().await;
    Ok(ConnectionInfo { folders: names })
}

async fn sign_in(
    client: Client<Transport>,
    account: &MailAccount,
    credential: &Credential<'_>,
) -> Result<async_imap::Session<Transport>, MailError> {
    match credential {
        Credential::AppPassword(password) => client
            .login(&account.user, password)
            .await
            .map_err(|(error, _client)| sign_in_error(error, account, MailError::PasswordRejected)),
        Credential::AccessToken(token) => client
            .authenticate(
                "XOAUTH2",
                Xoauth2 {
                    initial: Some(Zeroizing::new(format!(
                        "user={}\x01auth=Bearer {token}\x01\x01",
                        account.address
                    ))),
                },
            )
            .await
            .map_err(|(error, _client)| {
                sign_in_error(error, account, |_said| MailError::LoginExpired)
            }),
    }
}

/// Answers the server's first challenge with the token. A second challenge
/// carries the reason for a refusal and is answered with an empty line, as
/// XOAUTH2 asks, so the server ends with its `NO`.
struct Xoauth2 {
    initial: Option<Zeroizing<String>>,
}

impl Authenticator for Xoauth2 {
    type Response = Zeroizing<String>;

    fn process(&mut self, _challenge: &[u8]) -> Self::Response {
        self.initial
            .take()
            .unwrap_or_else(|| Zeroizing::new(String::new()))
    }
}

/// A refusal keeps the server's own words for the details of the dialog.
fn sign_in_error(
    error: ImapError,
    account: &MailAccount,
    when_refused: impl FnOnce(Detail) -> MailError,
) -> MailError {
    let server = |said: &str| Detail::said(said).at(&account.imap.host, account.imap.port);
    match error {
        ImapError::No(said) => when_refused(server(&said)),
        ImapError::Validate(_) => when_refused(server("")),
        other => protocol_error(other),
    }
}

pub fn protocol_error(error: ImapError) -> MailError {
    match error {
        ImapError::Io(io_error) => MailError::Unreachable(Detail::said(&io_error.to_string())),
        ImapError::ConnectionLost => {
            MailError::Unreachable(Detail::said("the connection was lost"))
        }
        other => MailError::Protocol(other.to_string()),
    }
}

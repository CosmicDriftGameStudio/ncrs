//! The SMTP side: the connection per `MailSecurity`, the sign-in and what a refusal means.

use std::time::Duration;

use lettre::address::{Address as SmtpAddress, Envelope};
use lettre::transport::smtp::authentication::{Credentials, Mechanism};
use lettre::transport::smtp::client::{Tls, TlsParameters};
use lettre::transport::smtp::Error as SmtpError;
use lettre::{AsyncSmtpTransport, AsyncTransport as _, Tokio1Executor};

use ncrs_config::config::{MailAccount, MailSecurity, MailServer};

use crate::connect::Credential;
use crate::error::{Detail, MailError};

use super::{Outgoing, SendFailure};

pub(in crate::send) type Smtp = AsyncSmtpTransport<Tokio1Executor>;

const COMMAND_TIMEOUT: Duration = Duration::from_secs(60);

fn signed_in(
    builder: lettre::transport::smtp::AsyncSmtpTransportBuilder,
    account: &MailAccount,
    credential: &Credential<'_>,
) -> lettre::transport::smtp::AsyncSmtpTransportBuilder {
    match credential {
        Credential::AppPassword(password) => builder
            .credentials(Credentials::new(
                account.user.clone(),
                (*password).to_owned(),
            ))
            .authentication(vec![Mechanism::Plain, Mechanism::Login]),
        Credential::AccessToken(token) => builder
            .credentials(Credentials::new(
                account.address.clone(),
                (*token).to_owned(),
            ))
            .authentication(vec![Mechanism::Xoauth2]),
    }
}

/// TLS from the first byte (465) or STARTTLS (587), as the account says.
pub(in crate::send) fn connect_to(
    server: &MailServer,
    account: &MailAccount,
    credential: &Credential<'_>,
) -> Result<Smtp, SendFailure> {
    let parameters = TlsParameters::new(server.host.clone())
        .map_err(|error| SendFailure::Other(format!("TLS: {error}")))?;
    let tls = match server.security {
        MailSecurity::Tls => Tls::Wrapper(parameters),
        MailSecurity::StartTls => Tls::Required(parameters),
    };
    let builder = AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(server.host.clone())
        .port(server.port)
        .tls(tls)
        .timeout(Some(COMMAND_TIMEOUT));
    Ok(signed_in(builder, account, credential).build())
}

/// A plain connection to the fake server of the tests.
#[cfg(feature = "test-support")]
pub(in crate::send) fn connect_plain(
    address: std::net::SocketAddr,
    account: &MailAccount,
    credential: &Credential<'_>,
) -> Smtp {
    let builder = AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(address.ip().to_string())
        .port(address.port())
        .tls(Tls::None)
        .timeout(Some(COMMAND_TIMEOUT));
    signed_in(builder, account, credential).build()
}

/// Connects, upgrades, signs in and says goodbye; nothing is sent. The name and the port are
/// tried first, so a name that is unknown is told apart from a port that is closed.
pub(in crate::send) async fn check_login(
    smtp: &Smtp,
    host: &str,
    port: u16,
    probe: bool,
) -> Result<(), MailError> {
    if probe {
        drop(crate::transport::connect_tcp(host, port).await?);
    }
    let server = format!("{host}:{port}");
    match smtp.test_connection().await {
        Ok(_connected) => Ok(()),
        Err(error) if error.is_timeout() => Err(MailError::TimedOut),
        Err(error) => {
            let detail = Detail::new(server, &error.to_string());
            Err(match error.status().map(u16::from) {
                Some(534 | 535) => MailError::PasswordRejected(detail),
                _ if error.is_tls() => MailError::Protocol(format!("TLS: {}", detail.said)),
                Some(_) => MailError::Protocol(detail.said),
                None if error.is_response() || error.is_client() => {
                    MailError::Protocol(detail.said)
                }
                None => MailError::Unreachable(detail),
            })
        }
    }
}

fn smtp_address(address: &str) -> Result<SmtpAddress, SendFailure> {
    address
        .parse::<SmtpAddress>()
        .map_err(|_invalid| SendFailure::Other(format!("not an address: {address}")))
}

/// From is the account's address; every To, Cc and Bcc address is a recipient of the envelope.
pub(in crate::send) fn envelope_of(
    account: &MailAccount,
    outgoing: &Outgoing,
) -> Result<Envelope, SendFailure> {
    let recipients = outgoing
        .to
        .iter()
        .chain(&outgoing.cc)
        .chain(&outgoing.bcc)
        .map(|entry| smtp_address(&entry.address))
        .collect::<Result<Vec<_>, _>>()?;
    if recipients.is_empty() {
        return Err(SendFailure::Other("the mail has no recipient".to_owned()));
    }
    Envelope::new(Some(smtp_address(&account.address)?), recipients)
        .map_err(|error| SendFailure::Other(error.to_string()))
}

pub(in crate::send) async fn deliver(
    smtp: &Smtp,
    envelope: &Envelope,
    raw: &[u8],
    host: &str,
    credential: &Credential<'_>,
) -> Result<(), SendFailure> {
    smtp.send_raw(envelope, raw)
        .await
        .map(|_accepted| ())
        .map_err(|error| {
            failure_of(
                &error,
                host,
                matches!(credential, Credential::AccessToken(_)),
            )
        })
}

fn failure_of(error: &SmtpError, host: &str, signed_in_by_token: bool) -> SendFailure {
    let text = error.to_string();
    match error.status().map(u16::from) {
        Some(535) if signed_in_by_token => SendFailure::SignInExpired,
        Some(535) => SendFailure::PasswordRejected,
        Some(552) => SendFailure::TooLarge,
        Some(code) if (500..600).contains(&code) => {
            if text.to_lowercase().contains("size") {
                SendFailure::TooLarge
            } else {
                SendFailure::Rejected(text)
            }
        }
        Some(_transient) => SendFailure::Other(text),
        None if error.is_response() || error.is_client() || error.is_tls() => {
            SendFailure::Other(text)
        }
        None => SendFailure::Unreachable(host.to_owned()),
    }
}

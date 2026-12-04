use std::fmt;

const LONGEST_SAID: usize = 200;

/// Where an error happened and what the other side said, for the "Details" of the dialog.
/// What was said is shortened and holds no control characters; no secret is sent in a way a
/// server could repeat.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Detail {
    /// `host:port`; empty when the error did not come from one server.
    pub server: String,
    pub said: String,
}

impl Detail {
    pub fn new(server: impl Into<String>, said: &str) -> Self {
        let cleaned: String = said
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .take(LONGEST_SAID)
            .collect();
        Self {
            server: server.into(),
            said: cleaned.trim().to_owned(),
        }
    }

    /// What was said, without a server.
    pub fn said(said: &str) -> Self {
        Self::new(String::new(), said)
    }

    /// The same words for the server `host` on `port`.
    pub fn at(self, host: &str, port: u16) -> Self {
        Self {
            server: format!("{host}:{port}"),
            ..self
        }
    }
}

/// What can go wrong with signing in and connecting. The texts are for logs;
/// the UI words come from the kind. Nothing in here holds a secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MailError {
    /// The server refused the user name or app password.
    PasswordRejected(Detail),
    /// The name of the server is unknown (DNS).
    HostNotFound(Detail),
    /// The server is there and takes no connection on this port.
    Refused(Detail),
    /// No other connection: the network is out or the connection dropped.
    Unreachable(Detail),
    /// The user closed the sign-in before it finished.
    LoginCancelled,
    /// The provider or the user refused access in the browser.
    AccessDenied,
    TimedOut,
    /// The saved sign-in no longer works; the user signs in again.
    LoginExpired,
    /// This build has no client ID for the provider.
    NotConfigured,
    /// The other side said something unexpected.
    Protocol(String),
    /// The system keychain failed.
    Keychain(String),
    /// The index could not be read or written.
    Index(String),
}

impl fmt::Display for MailError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PasswordRejected(_) => f.write_str("the server rejected the password"),
            Self::HostNotFound(_) => f.write_str("the server name is not known"),
            Self::Refused(_) => f.write_str("the server refused the connection"),
            Self::Unreachable(_) => f.write_str("the server cannot be reached"),
            Self::LoginCancelled => f.write_str("the sign-in was cancelled"),
            Self::AccessDenied => f.write_str("access was denied"),
            Self::TimedOut => f.write_str("the server did not answer in time"),
            Self::LoginExpired => f.write_str("the sign-in has expired"),
            Self::NotConfigured => f.write_str("this build is not set up for the provider"),
            Self::Protocol(reason) => write!(f, "unexpected answer: {reason}"),
            Self::Keychain(reason) => write!(f, "keychain: {reason}"),
            Self::Index(reason) => write!(f, "index: {reason}"),
        }
    }
}

impl std::error::Error for MailError {}

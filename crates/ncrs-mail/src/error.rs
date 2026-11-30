use std::fmt;

/// What can go wrong with signing in and connecting. The texts are for logs;
/// the UI words come from the kind. Nothing in here holds a secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MailError {
    /// The server refused the user name or app password.
    PasswordRejected,
    /// No connection: DNS, TCP or the connection dropped.
    Unreachable,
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
            Self::PasswordRejected => f.write_str("the server rejected the password"),
            Self::Unreachable => f.write_str("the server cannot be reached"),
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

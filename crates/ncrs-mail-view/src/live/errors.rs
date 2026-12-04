//! What the mail backend says, in the words the tab knows.

use ncrs_config::config::MailAccount;
use ncrs_mail::MailError;

use crate::source::SourceError;

pub fn source_error(error: &MailError, account: &MailAccount) -> SourceError {
    match error {
        MailError::PasswordRejected(_) => SourceError::PasswordRejected,
        MailError::LoginExpired | MailError::AccessDenied | MailError::NotConfigured => {
            SourceError::SignInExpired
        }
        MailError::Unreachable(_)
        | MailError::HostNotFound(_)
        | MailError::Refused(_)
        | MailError::TimedOut => SourceError::Unreachable {
            host: account.imap.host.clone(),
        },
        MailError::Keychain(_) => SourceError::KeychainRefused,
        MailError::LoginCancelled | MailError::Protocol(_) | MailError::Index(_) => {
            SourceError::Failed(error.to_string())
        }
    }
}

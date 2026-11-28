//! Mail accounts without UI: signing in with an app password or, for Outlook, OAuth2 in the
//! browser; reading and syncing mailboxes over IMAP; sending over SMTP. Secrets live in the
//! system keychain, never in the config.

pub mod connect;
pub mod error;
pub mod folder_name;
pub mod loopback;
pub mod oauth;
pub mod pkce;
mod query;
pub mod random;
pub mod secrets;
pub mod token;
mod transport;

#[cfg(feature = "test-support")]
pub use connect::test_connection_plain;
pub use connect::{test_connection, ConnectionInfo, Credential};
pub use error::MailError;
pub use folder_name::{decode_mailbox_name, FolderName};
pub use loopback::LoopbackListener;
pub use oauth::{OAuthClient, Redirect, SignIn, MICROSOFT_CLIENT_ID, OUTLOOK_SCOPES};
pub use pkce::{challenge_for, random_state, Pkce};
pub use random::{RandomSource, SystemRandom};
pub use secrets::{InMemoryMailSecrets, KeyringMailSecrets, MailSecrets, SecretKind};
pub use token::{parse_token_response, TokenSet};

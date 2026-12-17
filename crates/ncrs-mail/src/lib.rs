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
mod send;
pub mod sync;
pub mod token;
mod transport;

#[cfg(feature = "test-support")]
pub use connect::test_connection_plain;
pub use connect::{test_connection, ConnectionInfo, Credential};
pub use error::{Detail, MailError};
pub use folder_name::FolderName;
pub use loopback::LoopbackListener;
pub use oauth::{OAuthClient, Redirect, SignIn, MICROSOFT_CLIENT_ID, OUTLOOK_SCOPES};
pub use pkce::{challenge_for, random_state, Pkce};
pub use random::{RandomSource, SystemRandom};
pub use secrets::{InMemoryMailSecrets, KeyringMailSecrets, MailSecrets, SecretKind};
pub use send::{save_draft, send, test_send_login, Address, NotSent, Outgoing, SendFailure, Sent};
#[cfg(feature = "test-support")]
pub use send::{send_plain, test_send_login_plain};
pub use sync::{
    append_draft, append_sent, delete_by_message_id, fetch_attachment, find_place_by_message_id,
    find_special_folder, find_uid_by_message_id, list_selectable, mark_seen, move_leaving_label,
    move_to, open_session, replace_draft, restore, sign_out, sync_folder, sync_folder_at, to_trash,
    trash_folder, watch, AttachmentFailure, DraftRef, ImapSession, Progress, RunOptions,
    SpecialFolder, StopSignal, SyncEvent, SyncReport, SILENCE,
};
#[cfg(feature = "test-support")]
pub use sync::{open_session_plain, watch_plain};
pub use token::{parse_token_response, TokenSet};
pub use transport::Transport;

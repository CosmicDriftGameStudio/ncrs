//! The sync of the mailboxes. It runs whether or not the Mail tab is open: one connection for
//! each account that is not paused, as soon as the index exists. The tab does not watch folders
//! itself; it takes the events this sync sends.

use std::hash::{Hash, Hasher};
use std::sync::Arc;

use iced::futures::stream::BoxStream;
use iced::futures::StreamExt as _;
use iced::Subscription;
use ncrs_config::config::MailAccount;
use ncrs_i18n::Msg;

use crate::source::{MailEvent, MailSource, SourceError};

/// Which sync runs. A new generation ends the connection of the account and makes a new one:
/// the accounts changed, the index was made, or the person asked to try again.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SyncKey {
    pub account: String,
    pub generation: u64,
}

/// The syncs that should run: every account that is not paused, once there is an index to read
/// into.
pub fn sync_keys(accounts: &[MailAccount], index_exists: bool, generation: u64) -> Vec<SyncKey> {
    if !index_exists {
        return Vec::new();
    }
    accounts
        .iter()
        .filter(|account| !account.paused)
        .map(|account| SyncKey {
            account: account.id.clone(),
            generation,
        })
        .collect()
}

#[derive(Clone)]
struct Sync {
    key: SyncKey,
    source: Arc<dyn MailSource>,
}

impl Hash for Sync {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.key.hash(state);
    }
}

fn sync_stream(sync: &Sync) -> BoxStream<'static, MailEvent> {
    // The folder is only a hint: the sync of an account reads all its folders over one connection.
    sync.source.watch(&sync.key.account, "").boxed()
}

pub fn sync(keys: Vec<SyncKey>, source: &Arc<dyn MailSource>) -> Subscription<MailEvent> {
    Subscription::batch(keys.into_iter().map(|key| {
        Subscription::run_with(
            Sync {
                key,
                source: Arc::clone(source),
            },
            sync_stream,
        )
    }))
}

/// The word of the status bar for a failed account: "Passwort abgelehnt", "Anmeldung abgelaufen".
pub fn failure_word(error: &SourceError) -> Msg {
    match error {
        SourceError::PasswordRejected => Msg::MailViewStatePassword,
        SourceError::SignInExpired => Msg::MailViewStateSignIn,
        SourceError::Unreachable { .. } => Msg::MailViewStateUnreachable,
        SourceError::KeychainRefused => Msg::MailViewStateKeychain,
        SourceError::NotFound
        | SourceError::NoIndex
        | SourceError::Failed(_)
        | SourceError::Interrupted => Msg::MailViewStateSyncFailing,
    }
}

/// What the app keeps of the events while no tab is open: the failure of an account until it
/// is online again.
pub fn keep_failures(failures: &mut Vec<(String, SourceError)>, event: &MailEvent) {
    match event {
        MailEvent::Failed { account, error } => {
            failures.retain(|(kept, _)| kept != account);
            failures.push((account.clone(), error.clone()));
        }
        MailEvent::Online { account } => failures.retain(|(kept, _)| kept != account),
        MailEvent::Progress(_) | MailEvent::Changed { .. } => {}
    }
}

#[cfg(test)]
mod tests {
    use ncrs_config::config::{MailKind, MailSecurity, MailServer, MailSince};

    use super::*;

    fn account(id: &str, paused: bool) -> MailAccount {
        MailAccount {
            id: id.to_owned(),
            name: id.to_owned(),
            address: format!("{id}@example.test"),
            user: format!("{id}@example.test"),
            kind: MailKind::Outlook,
            imap: MailServer {
                host: String::new(),
                port: 993,
                security: MailSecurity::Tls,
            },
            smtp: None,
            folders: Vec::new(),
            since: MailSince::All,
            skip_attachments: false,
            learn: true,
            paused,
        }
    }

    fn key(account: &str, generation: u64) -> SyncKey {
        SyncKey {
            account: account.to_owned(),
            generation,
        }
    }

    #[test]
    fn every_account_that_is_not_paused_syncs_once_there_is_an_index() {
        let accounts = [account("a", false), account("b", true), account("c", false)];
        assert_eq!(
            sync_keys(&accounts, true, 3),
            vec![key("a", 3), key("c", 3)]
        );
        assert!(sync_keys(&accounts, false, 3).is_empty());
    }

    #[test]
    fn a_new_generation_is_a_new_sync() {
        let accounts = [account("a", false)];
        assert_ne!(sync_keys(&accounts, true, 1), sync_keys(&accounts, true, 2));
    }

    #[test]
    fn a_failure_is_kept_until_the_account_is_online_again() {
        let mut failures = Vec::new();
        let failed = |error| MailEvent::Failed {
            account: "a".to_owned(),
            error,
        };
        keep_failures(&mut failures, &failed(SourceError::SignInExpired));
        keep_failures(&mut failures, &failed(SourceError::PasswordRejected));
        assert_eq!(
            failures,
            vec![("a".to_owned(), SourceError::PasswordRejected)]
        );
        keep_failures(
            &mut failures,
            &MailEvent::Online {
                account: "b".to_owned(),
            },
        );
        assert_eq!(failures.len(), 1);
        keep_failures(
            &mut failures,
            &MailEvent::Online {
                account: "a".to_owned(),
            },
        );
        assert!(failures.is_empty());
    }
}

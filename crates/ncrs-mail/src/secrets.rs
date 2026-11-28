//! The secrets of a mail account, one keychain entry per account and kind. A
//! secret is only ever written to the keychain, never to a file or a log. The
//! calls block; run them on the blocking pool.

use std::collections::HashMap;
use std::fmt;
use std::sync::Mutex;

use zeroize::Zeroizing;

use crate::error::MailError;

const SERVICE: &str = "ncrs-mail";
const APP_STORE_SERVICE: &str = "ncrs-appstore-mail";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SecretKind {
    AppPassword,
    RefreshToken,
}

impl SecretKind {
    fn key(self) -> &'static str {
        match self {
            Self::AppPassword => "app-password",
            Self::RefreshToken => "refresh-token",
        }
    }
}

/// Where the secrets are kept. A trait so tests never reach the real keychain.
pub trait MailSecrets: Send + Sync + fmt::Debug {
    fn get(
        &self,
        account_id: &str,
        kind: SecretKind,
    ) -> Result<Option<Zeroizing<String>>, MailError>;
    fn set(&self, account_id: &str, kind: SecretKind, secret: &str) -> Result<(), MailError>;
    /// Removes the entry; none there is not an error.
    fn forget(&self, account_id: &str, kind: SecretKind) -> Result<(), MailError>;
}

/// The operating system's credential store.
#[derive(Debug)]
pub struct KeyringMailSecrets {
    service: String,
}

impl KeyringMailSecrets {
    /// The App Store build keeps its entries apart from those of an installed ncrs.
    pub fn new() -> Self {
        Self::with_service(if cfg!(feature = "sandbox") {
            APP_STORE_SERVICE
        } else {
            SERVICE
        })
    }

    pub fn with_service(service: &str) -> Self {
        Self {
            service: service.to_owned(),
        }
    }

    fn entry(&self, account_id: &str, kind: SecretKind) -> Result<keyring::Entry, MailError> {
        ncrs_config::config::forbid_user_machine_in_tests("the system keychain for mail secrets");
        keyring::Entry::new(&self.service, &format!("{account_id}:{}", kind.key()))
            .map_err(keychain_error)
    }
}

impl Default for KeyringMailSecrets {
    fn default() -> Self {
        Self::new()
    }
}

fn keychain_error(error: keyring::Error) -> MailError {
    MailError::Keychain(error.to_string())
}

impl MailSecrets for KeyringMailSecrets {
    fn get(
        &self,
        account_id: &str,
        kind: SecretKind,
    ) -> Result<Option<Zeroizing<String>>, MailError> {
        match self.entry(account_id, kind)?.get_secret() {
            Ok(stored) => {
                let wiped = Zeroizing::new(stored);
                let text = std::str::from_utf8(&wiped)
                    .map_err(|_not_text| MailError::Keychain("the entry is not text".to_owned()))?;
                Ok(Some(Zeroizing::new(text.to_owned())))
            }
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(keychain_error(error)),
        }
    }

    fn set(&self, account_id: &str, kind: SecretKind, secret: &str) -> Result<(), MailError> {
        self.entry(account_id, kind)?
            .set_secret(secret.as_bytes())
            .map_err(keychain_error)
    }

    fn forget(&self, account_id: &str, kind: SecretKind) -> Result<(), MailError> {
        match self.entry(account_id, kind)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(keychain_error(error)),
        }
    }
}

/// Keeps the secrets in memory; for tests and for builds without a keychain.
#[derive(Default)]
pub struct InMemoryMailSecrets {
    entries: Mutex<HashMap<(String, SecretKind), Zeroizing<String>>>,
}

impl fmt::Debug for InMemoryMailSecrets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InMemoryMailSecrets")
            .finish_non_exhaustive()
    }
}

impl InMemoryMailSecrets {
    pub fn new() -> Self {
        Self::default()
    }
}

impl MailSecrets for InMemoryMailSecrets {
    fn get(
        &self,
        account_id: &str,
        kind: SecretKind,
    ) -> Result<Option<Zeroizing<String>>, MailError> {
        let entries = self
            .entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Ok(entries
            .get(&(account_id.to_owned(), kind))
            .map(|secret| Zeroizing::new(secret.to_string())))
    }

    fn set(&self, account_id: &str, kind: SecretKind, secret: &str) -> Result<(), MailError> {
        self.entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(
                (account_id.to_owned(), kind),
                Zeroizing::new(secret.to_owned()),
            );
        Ok(())
    }

    fn forget(&self, account_id: &str, kind: SecretKind) -> Result<(), MailError> {
        self.entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&(account_id.to_owned(), kind));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_is_kept_per_account_and_kind() {
        let secrets = InMemoryMailSecrets::new();
        secrets.set("anna", SecretKind::AppPassword, "pw").unwrap();
        secrets.set("anna", SecretKind::RefreshToken, "rt").unwrap();
        assert_eq!(
            secrets
                .get("anna", SecretKind::AppPassword)
                .unwrap()
                .as_deref()
                .map(String::as_str),
            Some("pw")
        );
        assert!(secrets
            .get("bert", SecretKind::AppPassword)
            .unwrap()
            .is_none());
        secrets.forget("anna", SecretKind::AppPassword).unwrap();
        secrets.forget("anna", SecretKind::AppPassword).unwrap();
        assert!(secrets
            .get("anna", SecretKind::AppPassword)
            .unwrap()
            .is_none());
        assert!(secrets
            .get("anna", SecretKind::RefreshToken)
            .unwrap()
            .is_some());
    }

    #[test]
    #[should_panic(expected = "reaches the user's config")]
    fn the_keychain_is_off_limits_in_tests() {
        let _ignored = KeyringMailSecrets::new().get("anna", SecretKind::AppPassword);
    }
}

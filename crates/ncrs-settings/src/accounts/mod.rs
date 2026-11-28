//! The mailbox dialog of the Accounts page: what is typed, the folders the
//! server listed and where the check or the browser sign-in stands. The state
//! has no widgets and no network; the view is [`view`], the real work is in
//! [`jobs`]. Passwords and tokens are [`Secret`]s: nothing here prints them.

pub mod app_scheme;
pub mod jobs;
pub mod view;

use std::sync::Arc;

use ncrs_ai::Secret;
use ncrs_config::config::{MailAccount, MailKind, MailSecurity, MailServer, MailSince};
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_mail::{FolderName, MailError};
use tokio::sync::Notify;

pub use jobs::{CheckJob, Login, OutlookJob, OutlookTokens};

/// A text field of the dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountField {
    Name,
    Address,
    User,
    Host,
    Port,
    Password,
}

/// Everything the dialog sends.
#[derive(Debug, Clone, PartialEq)]
pub enum AccountsMessage {
    Add(MailKind),
    Edit(String),
    Close,
    Typed(AccountField, String),
    Security(MailSecurity),
    Since(MailSince),
    ToggleFolder(usize),
    ToggleAttachments,
    OpenGoogle,
    Check,
    SignIn,
    CancelWait,
    Checked {
        generation: u64,
        result: Result<Vec<FolderName>, MailError>,
    },
    SignedIn {
        generation: u64,
        result: Result<OutlookTokens, MailError>,
    },
    Save,
    AskRemove(String),
    CancelRemove,
    ConfirmRemove,
}

/// The months each segment of the period choice stands for.
pub const SINCE_CHOICES: [MailSince; 4] = [
    MailSince::Months(6),
    MailSince::Months(12),
    MailSince::Months(24),
    MailSince::All,
];

/// Where Google makes an app password.
pub const GOOGLE_APP_PASSWORDS_URL: &str = "https://myaccount.google.com/apppasswords";

const DEFAULT_IMAP_PORT: &str = "993";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Checking,
    SigningIn,
}

/// One folder of the server and whether it is read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderChoice {
    pub raw: String,
    pub display: String,
    pub on: bool,
}

/// The way to end the wait for the browser. Equal when it is the same one.
#[derive(Debug, Clone)]
pub struct WaitHandle(pub Arc<Notify>);

impl PartialEq for WaitHandle {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AccountCard {
    /// The account that is changed; none for a new one.
    pub editing: Option<MailAccount>,
    pub kind: MailKind,
    pub name: String,
    pub address: String,
    pub user: String,
    pub host: String,
    pub port: String,
    pub security: MailSecurity,
    pub password: Secret,
    /// The sign-in of Outlook, kept here until the account is saved.
    pub refresh_token: Option<Secret>,
    /// What the server listed, after a check; none before.
    pub folders: Option<Vec<FolderChoice>>,
    pub since: MailSince,
    pub skip_attachments: bool,
    pub phase: Phase,
    pub error: Option<MailError>,
    /// The write of the config failed: the words for it.
    pub write_note: Option<String>,
    /// An answer of an earlier check or sign-in carries an older number.
    pub generation: u64,
    pub wait: WaitHandle,
}

impl AccountCard {
    pub fn new(kind: MailKind) -> Self {
        Self {
            editing: None,
            kind,
            name: String::new(),
            address: String::new(),
            user: String::new(),
            host: String::new(),
            port: DEFAULT_IMAP_PORT.to_owned(),
            security: MailSecurity::Tls,
            password: Secret::new(String::new()),
            refresh_token: None,
            folders: None,
            since: MailSince::default(),
            skip_attachments: false,
            phase: Phase::Idle,
            error: None,
            write_note: None,
            generation: 0,
            wait: WaitHandle(Arc::new(Notify::new())),
        }
    }

    /// The dialog of an account that is saved already.
    pub fn editing(account: &MailAccount) -> Self {
        let own_server = account.kind == MailKind::Imap;
        Self {
            editing: Some(account.clone()),
            name: account.name.clone(),
            address: account.address.clone(),
            user: if account.user == account.address {
                String::new()
            } else {
                account.user.clone()
            },
            host: if own_server {
                account.imap.host.clone()
            } else {
                String::new()
            },
            port: account.imap.port.to_string(),
            security: account.imap.security,
            since: account.since,
            skip_attachments: account.skip_attachments,
            ..Self::new(account.kind)
        }
    }

    pub fn is_busy(&self) -> bool {
        self.phase != Phase::Idle
    }

    fn uses_password(&self) -> bool {
        self.kind != MailKind::Outlook
    }

    pub fn password_typed(&self) -> bool {
        !self.password.expose().is_empty()
    }

    /// The account as the fields say it, with `id`. None while a needed field
    /// is empty or the port is no number.
    pub fn account(&self, id: &str) -> Option<MailAccount> {
        let address = self.address.trim();
        if address.is_empty() {
            return None;
        }
        let (imap, smtp) = match self.kind.preset() {
            Some((imap, smtp)) => (imap, Some(smtp)),
            None => (
                MailServer {
                    host: self.host.trim().to_owned(),
                    port: self.port.trim().parse().ok()?,
                    security: self.security,
                },
                self.editing.as_ref().and_then(|saved| saved.smtp.clone()),
            ),
        };
        if imap.host.is_empty() {
            return None;
        }
        let name = self.name.trim();
        let user = self.user.trim();
        let folders = match &self.folders {
            Some(listed) if listed.iter().all(|folder| folder.on) => Vec::new(),
            Some(listed) => listed
                .iter()
                .filter(|folder| folder.on)
                .map(|folder| folder.raw.clone())
                .collect(),
            None => self
                .editing
                .as_ref()
                .map(|saved| saved.folders.clone())
                .unwrap_or_default(),
        };
        Some(MailAccount {
            id: id.to_owned(),
            name: non_empty(name, address),
            address: address.to_owned(),
            user: non_empty(user, address),
            kind: self.kind,
            imap,
            smtp,
            folders,
            since: self.since,
            skip_attachments: self.skip_attachments,
        })
    }

    /// A check can start: the fields make an account and there is a password
    /// to sign in with, typed or saved.
    pub fn can_check(&self) -> bool {
        !self.is_busy()
            && self.account("check").is_some()
            && self.uses_password()
            && (self.password_typed() || self.editing.is_some())
    }

    pub fn can_sign_in(&self) -> bool {
        !self.is_busy() && self.kind == MailKind::Outlook && self.account("check").is_some()
    }

    /// Saving needs a working login: the check passed, or the account was
    /// saved before. With the folder list shown, one folder is needed.
    pub fn can_save(&self) -> bool {
        if self.is_busy() || self.account("save").is_none() {
            return false;
        }
        if self
            .folders
            .as_ref()
            .is_some_and(|listed| !listed.iter().any(|folder| folder.on))
        {
            return false;
        }
        self.editing.is_some() || self.folders.is_some()
    }

    pub fn nothing_chosen(&self) -> bool {
        self.folders
            .as_ref()
            .is_some_and(|listed| !listed.iter().any(|folder| folder.on))
    }

    /// The server's list: the folders the account reads are ticked, all of
    /// them when it reads all.
    pub fn list_folders(&mut self, listed: Vec<FolderName>) {
        let kept: &[String] = self
            .editing
            .as_ref()
            .map_or(&[], |saved| saved.folders.as_slice());
        self.folders = Some(
            listed
                .into_iter()
                .map(|folder| FolderChoice {
                    on: kept.is_empty() || kept.contains(&folder.raw),
                    raw: folder.raw,
                    display: folder.display,
                })
                .collect(),
        );
    }

    /// Ends the wait for the browser, if there is one, and drops its answer.
    pub fn cancel_wait(&mut self) {
        if self.phase == Phase::SigningIn {
            self.wait.0.notify_one();
        }
        if self.is_busy() {
            self.generation = self.generation.wrapping_add(1);
            self.phase = Phase::Idle;
        }
    }

    pub fn set_field(&mut self, field: AccountField, text: String) {
        match field {
            AccountField::Name => self.name = text,
            AccountField::Address => self.address = text,
            AccountField::User => self.user = text,
            AccountField::Host => self.host = text,
            AccountField::Port => self.port = text,
            AccountField::Password => self.password = Secret::new(text),
        }
    }

    pub fn field(&self, field: AccountField) -> &str {
        match field {
            AccountField::Name => &self.name,
            AccountField::Address => &self.address,
            AccountField::User => &self.user,
            AccountField::Host => &self.host,
            AccountField::Port => &self.port,
            AccountField::Password => self.password.expose(),
        }
    }
}

/// The accounts as the file says them.
pub fn saved_accounts(state: &crate::settings::SettingsState) -> Vec<MailAccount> {
    state
        .file
        .as_ref()
        .map(|config| config.mail_accounts.clone())
        .unwrap_or_default()
}

fn non_empty(text: &str, fallback: &str) -> String {
    if text.is_empty() {
        fallback.to_owned()
    } else {
        text.to_owned()
    }
}

/// The words for a failure in the dialog. `host` is the server the check went to.
pub fn error_text(error: &MailError, host: &str, lang: Language) -> String {
    let with = |msg: Msg, key: &str, value: &str| fill_template(lang.text(msg), &[(key, value)]);
    match error {
        MailError::PasswordRejected => {
            with(Msg::SettingsAccountsErrorPasswordRejected, "{host}", host)
        }
        MailError::Unreachable => with(Msg::SettingsAccountsErrorUnreachable, "{host}", host),
        MailError::LoginCancelled => lang.text(Msg::SettingsAccountsErrorCancelled).to_owned(),
        MailError::AccessDenied => lang.text(Msg::SettingsAccountsErrorDenied).to_owned(),
        MailError::TimedOut => lang.text(Msg::SettingsAccountsErrorTimedOut).to_owned(),
        MailError::LoginExpired => lang.text(Msg::SettingsAccountsErrorExpired).to_owned(),
        MailError::NotConfigured => lang
            .text(Msg::SettingsAccountsErrorNotConfigured)
            .to_owned(),
        MailError::Protocol(detail) => with(Msg::SettingsAccountsErrorProtocol, "{detail}", detail),
        MailError::Keychain(detail) => with(Msg::SettingsAccountsErrorKeychain, "{detail}", detail),
        MailError::Index(_) => lang.text(Msg::SettingsAccountsErrorIndex).to_owned(),
    }
}

#[cfg(test)]
mod tests;

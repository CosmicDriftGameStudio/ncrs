//! The mailbox dialog of the Accounts page: what is typed, the folders the
//! server listed and where the check or the browser sign-in stands. The state
//! has no widgets and no network; the view is [`view`], the real work is in
//! [`jobs`]. Passwords and tokens are [`Secret`]s: nothing here prints them.

pub mod app_scheme;
pub mod connect_view;
pub mod imap_view;
pub mod jobs;
pub mod view;

use std::sync::{Arc, Mutex};

use ncrs_ai::Secret;
use ncrs_config::config::{
    domain_of, MailAccount, MailKind, MailProvider, MailSecurity, MailServer, MailSince,
};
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
    SmtpHost,
    SmtpPort,
    Password,
}

/// Everything the dialog sends.
#[derive(Debug, Clone, PartialEq)]
pub enum AccountsMessage {
    Add(MailKind),
    /// Opens or closes the menu of the button "Add" under the table of mailboxes.
    ToggleAddMenu,
    /// Unfolds or folds the folder list of the chosen mailbox.
    ToggleFolders,
    /// Unfolds or folds "More about this account".
    ToggleMore,
    Edit(String),
    Close,
    Typed(AccountField, String),
    Security(MailSecurity),
    SmtpSecurity(MailSecurity),
    Since(MailSince),
    ToggleFolder(usize),
    ToggleAttachments,
    OpenGoogle,
    Check,
    Connect,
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
    /// Puts the address of the browser sign-in on the clipboard.
    CopyLink,
    /// After connecting: shows the settings of the new account.
    OpenAccount(String),
    /// A row of the table of mailboxes.
    Select(String),
    TogglePause(String),
    OpenInPanel(String),
    ShowSuggestions(String),
    /// The folders an account reads, set from its row; an empty list reads all.
    SetFolders(String, Vec<String>),
    /// The same, from the grid: asks first when a folder that leaves holds mails of the index.
    AskFolders(String, Vec<String>),
    /// "Aus dem Index nehmen": the folders go, and their mails with them.
    ConfirmLeaveFolders,
    /// How far back an account reads, set from its row.
    SetSince(String, MailSince),
    /// Whether an account leaves the attachments out of the index, set from its row.
    SetSkipAttachments(String, bool),
    /// Whether Hermes proposes rules from the mail of an account, set from its row.
    SetLearn(String, bool),
    /// A letter typed into the repair row of an account whose sign-in fails.
    RepairTyped(String, String),
    /// The provider list of an IMAP mailbox: a provider fills the servers in, none means the
    /// servers are typed.
    Provider(Option<MailProvider>),
    /// Opens or closes "Enter servers myself".
    ToggleServers,
    /// Opens or closes the "Details" of a failure.
    ToggleDetails,
    /// "Enter password again": empties the field and puts the cursor in it.
    ReenterPassword,
    /// Puts a ready question for the IT department on the clipboard.
    CopyItQuestion,
    /// Opens the site of the provider in the browser.
    OpenProvider,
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
const DEFAULT_SMTP_PORT: &str = "465";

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

/// The address of the browser sign-in, set by the job once it is known. It
/// carries a one-time state, so it is never printed.
#[derive(Clone, Default)]
pub struct SignInLink(pub Arc<Mutex<Option<String>>>);

impl SignInLink {
    pub fn get(&self) -> Option<String> {
        self.0.lock().ok()?.clone()
    }
}

impl std::fmt::Debug for SignInLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SignInLink(..)")
    }
}

impl PartialEq for SignInLink {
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
    /// The provider the servers come from; none for a server typed by hand.
    pub provider: Option<MailProvider>,
    /// The provider was chosen from the list or a server was typed: the address no longer
    /// decides.
    pub provider_locked: bool,
    /// "Enter servers myself" is open.
    pub servers_open: bool,
    /// The person opened or closed it: it no longer follows the address.
    pub servers_toggled: bool,
    /// The "Details" of the failure are open.
    pub details_open: bool,
    /// Empty: the outgoing server is the incoming one.
    pub smtp_host: String,
    pub smtp_port: String,
    pub smtp_security: MailSecurity,
    pub password: Secret,
    /// The sign-in of Outlook, kept here until the account is saved.
    pub refresh_token: Option<Secret>,
    /// The address Microsoft named in the browser sign-in; it can differ from the typed one.
    pub signed_in_address: Option<String>,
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
    pub link: SignInLink,
    /// Set by Save for a new account: the id the write is for.
    pub announce: Option<String>,
    /// The account is saved and its first sync starts.
    pub connected: bool,
    /// A saved Outlook account signed in again: the new sign-in is saved by itself.
    pub signed_in_again: bool,
    /// "Verbinden" of a new mailbox with a password: the check that follows saves it too.
    pub connect_after_check: bool,
    /// The card is the repair row in the details of the account, not a dialog.
    pub inline: bool,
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
            provider: None,
            provider_locked: false,
            servers_open: false,
            servers_toggled: false,
            details_open: false,
            smtp_host: String::new(),
            smtp_port: DEFAULT_SMTP_PORT.to_owned(),
            smtp_security: MailSecurity::Tls,
            password: Secret::new(String::new()),
            refresh_token: None,
            signed_in_address: None,
            folders: None,
            since: MailSince::default(),
            skip_attachments: false,
            phase: Phase::Idle,
            error: None,
            write_note: None,
            generation: 0,
            wait: WaitHandle(Arc::new(Notify::new())),
            link: SignInLink::default(),
            announce: None,
            connected: false,
            connect_after_check: false,
            signed_in_again: false,
            inline: false,
        }
    }

    /// The dialog of an account that is saved already.
    pub fn editing(account: &MailAccount) -> Self {
        let own_server = account.kind == MailKind::Imap;
        let provider = MailProvider::for_imap_host(&account.imap.host).filter(|_| own_server);
        Self {
            provider,
            provider_locked: true,
            servers_open: own_server && provider.is_none(),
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
            ..Self::with_smtp_of(Self::new(account.kind), account)
        }
    }

    /// The outgoing server of a saved IMAP account; a saved account without
    /// one keeps the defaults, so saving it again gives it a server.
    fn with_smtp_of(card: Self, account: &MailAccount) -> Self {
        let Some(smtp) = account
            .smtp
            .as_ref()
            .filter(|_| account.kind == MailKind::Imap)
        else {
            return card;
        };
        Self {
            smtp_host: if smtp.host == account.imap.host {
                String::new()
            } else {
                smtp.host.clone()
            },
            smtp_port: smtp.port.to_string(),
            smtp_security: smtp.security,
            ..card
        }
    }

    /// Takes the servers of `provider`; without one the servers a provider filled in are emptied,
    /// to be typed.
    pub fn choose_provider(&mut self, provider: Option<MailProvider>) {
        match provider {
            Some(known) => {
                let (imap, smtp) = known.servers();
                self.smtp_host = if smtp.host == imap.host {
                    String::new()
                } else {
                    smtp.host
                };
                self.smtp_port = smtp.port.to_string();
                self.smtp_security = smtp.security;
                self.host = imap.host;
                self.port = imap.port.to_string();
                self.security = imap.security;
            }
            None if self.provider.is_some() => {
                self.host.clear();
                self.port = DEFAULT_IMAP_PORT.to_owned();
                self.security = MailSecurity::Tls;
                self.smtp_host.clear();
                self.smtp_port = DEFAULT_SMTP_PORT.to_owned();
                self.smtp_security = MailSecurity::Tls;
            }
            None => {}
        }
        self.provider = provider;
    }

    /// A new IMAP mailbox follows the address to its provider until the person chooses one or
    /// types a server. A domain no provider has opens "Enter servers myself" by itself.
    fn follow_address(&mut self) {
        if self.kind != MailKind::Imap || self.editing.is_some() || self.provider_locked {
            return;
        }
        let found = MailProvider::for_address(&self.address);
        if found != self.provider {
            self.choose_provider(found);
        }
        if !self.servers_toggled {
            self.servers_open = found.is_none() && domain_of(&self.address).is_some();
        }
    }

    /// The domain of the typed address, once it is complete.
    pub fn address_domain(&self) -> Option<String> {
        domain_of(&self.address)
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
            None => {
                let imap = MailServer {
                    host: self.host.trim().to_owned(),
                    port: self.port.trim().parse().ok()?,
                    security: self.security,
                };
                let smtp_host = match self.smtp_host.trim() {
                    "" => imap.host.clone(),
                    own => own.to_owned(),
                };
                let smtp = MailServer {
                    host: smtp_host,
                    port: self.smtp_port.trim().parse().ok()?,
                    security: self.smtp_security,
                };
                (imap, Some(smtp))
            }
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
            learn: self.editing.as_ref().is_none_or(|saved| saved.learn),
            paused: self.editing.as_ref().is_some_and(|saved| saved.paused),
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
        if matches!(
            field,
            AccountField::Host
                | AccountField::Port
                | AccountField::SmtpHost
                | AccountField::SmtpPort
        ) {
            self.provider_locked = true;
        }
        match field {
            AccountField::Name => self.name = text,
            AccountField::Address => {
                self.address = text;
                self.follow_address();
            }
            AccountField::User => self.user = text,
            AccountField::Host => self.host = text,
            AccountField::Port => self.port = text,
            AccountField::SmtpHost => self.smtp_host = text,
            AccountField::SmtpPort => self.smtp_port = text,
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
            AccountField::SmtpHost => &self.smtp_host,
            AccountField::SmtpPort => &self.smtp_port,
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
        MailError::PasswordRejected(_) => {
            with(Msg::SettingsAccountsErrorPasswordRejected, "{host}", host)
        }
        MailError::Unreachable(_) | MailError::HostNotFound(_) | MailError::Refused(_) => {
            with(Msg::SettingsAccountsErrorUnreachable, "{host}", host)
        }
        MailError::LoginCancelled => lang.text(Msg::SettingsAccountsErrorCancelled).to_owned(),
        MailError::AccessDenied => lang.text(Msg::SettingsAccountsErrorDenied).to_owned(),
        MailError::TimedOut => lang.text(Msg::SettingsAccountsErrorTimedOut).to_owned(),
        MailError::LoginExpired => lang.text(Msg::SettingsAccountsErrorExpired).to_owned(),
        MailError::NotConfigured => lang
            .text(Msg::SettingsAccountsErrorNotConfigured)
            .to_owned(),
        MailError::Protocol(detail) => with(Msg::SettingsAccountsErrorProtocol, "{detail}", detail),
        MailError::Keychain(detail) if detail.trim().is_empty() => lang
            .text(Msg::SettingsAccountsErrorKeychainPlain)
            .to_owned(),
        MailError::Keychain(detail) => with(Msg::SettingsAccountsErrorKeychain, "{detail}", detail),
        MailError::Index(_) => lang.text(Msg::SettingsAccountsErrorIndex).to_owned(),
    }
}

#[cfg(test)]
mod tests;

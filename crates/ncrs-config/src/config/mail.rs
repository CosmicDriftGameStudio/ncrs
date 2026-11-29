//! `[[mail.account]]`: the mail accounts as the file names them, and as `load` checks them.
//!
//! The passwords and tokens are not part of it: they live in the keychain under the account's id.

use super::*;

const LONGEST_ID: usize = 64;
const DEFAULT_MONTHS: u32 = 24;
const MONTHS_PER_YEAR: u32 = 12;
const KEY_ALL: &str = "all";

/// What the user sees and the config says: `[mail]`, unchecked.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MailSection {
    #[serde(default)]
    pub account: Vec<MailAccountSection>,
    /// Senders whose mails may load remote images without asking, as their address.
    #[serde(default)]
    pub images_always: Vec<String>,
}

const IMAGES_ALWAYS_KEY: &str = "images_always";

/// `source` with `sender` among the senders `[mail] images_always` lets load remote images;
/// the text is unchanged when the sender is there already.
pub fn with_images_allowed(
    source: &str,
    path: &Path,
    sender: &str,
) -> Result<String, FilingWriteError> {
    let mut document = parse_document(source, path)?;
    let mail = sub_table(document.as_table_mut(), "mail", true)
        .ok_or_else(|| not_a_table(path, "mail"))?;
    let mut senders: Vec<String> = mail
        .get(IMAGES_ALWAYS_KEY)
        .and_then(toml_edit::Item::as_array)
        .map(|array| {
            array
                .iter()
                .filter_map(|value| value.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    if !senders.iter().any(|known| known == sender) {
        senders.push(sender.to_owned());
    }
    let array: toml_edit::Array = senders.iter().map(String::as_str).collect();
    mail.insert(IMAGES_ALWAYS_KEY, toml_edit::value(array));
    Ok(document.to_string())
}

/// Lets mails of `sender` load remote images from now on; returns the config read back.
pub fn write_images_allowed(path: &Path, sender: &str) -> Result<Config, FilingWriteError> {
    write_edited(path, home_from_env().as_deref(), |source| {
        with_images_allowed(source, path, sender)
    })
}

/// One `[[mail.account]]` table, unchecked.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MailAccountSection {
    pub id: Spanned<String>,
    /// Without a name the address is shown.
    #[serde(default)]
    pub name: Option<Spanned<String>>,
    pub address: Spanned<String>,
    /// The name to sign in with; the address without the key.
    #[serde(default)]
    pub user: Option<Spanned<String>>,
    /// `outlook`, `gmail` or `imap`.
    pub kind: Spanned<String>,
    /// Needed for `imap`; for `outlook` and `gmail` it overrides the preset.
    #[serde(default)]
    pub imap: Option<MailServerSection>,
    #[serde(default)]
    pub smtp: Option<MailServerSection>,
    /// The folders to read; none listed means all of them.
    #[serde(default)]
    pub folders: Vec<String>,
    /// `all`, `<n>m` (months) or `<n>y` (years); two years without the key.
    #[serde(default)]
    pub since: Option<Spanned<String>>,
    #[serde(default)]
    pub skip_attachments: bool,
    /// Hermes proposes rules from the filed mail of this account; on without the key.
    #[serde(default = "learns_by_default")]
    pub learn: bool,
    /// The account is not synced while this is set.
    #[serde(default)]
    pub paused: bool,
}

fn learns_by_default() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MailServerSection {
    pub host: Spanned<String>,
    #[serde(default)]
    pub port: Option<Spanned<i64>>,
    /// `tls` or `starttls`; `tls` without the key.
    #[serde(default)]
    pub security: Option<Spanned<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MailKind {
    Outlook,
    Gmail,
    Imap,
}

impl MailKind {
    pub fn key(self) -> &'static str {
        match self {
            Self::Outlook => "outlook",
            Self::Gmail => "gmail",
            Self::Imap => "imap",
        }
    }

    pub fn from_key(text: &str) -> Option<Self> {
        [Self::Outlook, Self::Gmail, Self::Imap]
            .into_iter()
            .find(|kind| kind.key() == text.trim().to_ascii_lowercase())
    }

    /// The IMAP and SMTP server of the providers that have one fixed address.
    pub fn preset(self) -> Option<(MailServer, MailServer)> {
        let server = |host: &str, port, security| MailServer {
            host: host.to_owned(),
            port,
            security,
        };
        match self {
            Self::Gmail => Some((
                server("imap.gmail.com", 993, MailSecurity::Tls),
                server("smtp.gmail.com", 465, MailSecurity::Tls),
            )),
            Self::Outlook => Some((
                server("outlook.office365.com", 993, MailSecurity::Tls),
                server("smtp.office365.com", 587, MailSecurity::StartTls),
            )),
            Self::Imap => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MailSecurity {
    Tls,
    StartTls,
}

impl MailSecurity {
    pub fn key(self) -> &'static str {
        match self {
            Self::Tls => "tls",
            Self::StartTls => "starttls",
        }
    }

    fn from_key(text: &str) -> Option<Self> {
        [Self::Tls, Self::StartTls]
            .into_iter()
            .find(|security| security.key() == text.trim().to_ascii_lowercase())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailServer {
    pub host: String,
    pub port: u16,
    pub security: MailSecurity,
}

/// How far back the sync reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MailSince {
    All,
    Months(u32),
}

impl Default for MailSince {
    fn default() -> Self {
        Self::Months(DEFAULT_MONTHS)
    }
}

impl MailSince {
    /// The text the file holds: whole years as `<n>y`, else `<n>m`.
    pub fn key(self) -> String {
        match self {
            Self::All => KEY_ALL.to_owned(),
            Self::Months(months) if months % MONTHS_PER_YEAR == 0 => {
                format!("{}y", months.div_euclid(MONTHS_PER_YEAR))
            }
            Self::Months(months) => format!("{months}m"),
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        let text = key.trim().to_ascii_lowercase();
        if text == KEY_ALL {
            return Some(Self::All);
        }
        let (unit_at, unit) = text.char_indices().last()?;
        let count: u32 = text
            .get(..unit_at)?
            .parse()
            .ok()
            .filter(|count| *count > 0)?;
        match unit {
            'm' => Some(Self::Months(count)),
            'y' => count.checked_mul(MONTHS_PER_YEAR).map(Self::Months),
            _ => None,
        }
    }
}

/// A mail account as `load` checked it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailAccount {
    /// Stable; names the keychain entries of the account.
    pub id: String,
    pub name: String,
    pub address: String,
    /// What `LOGIN` sends as the user name; the address unless the file says otherwise.
    pub user: String,
    pub kind: MailKind,
    pub imap: MailServer,
    pub smtp: Option<MailServer>,
    pub folders: Vec<String>,
    pub since: MailSince,
    pub skip_attachments: bool,
    /// Hermes may propose rules from the filed mail of this account.
    pub learn: bool,
    /// The sync of this account is held; nothing is read until it is off.
    pub paused: bool,
}

/// An id for a new account: the address in the letters an id may hold, made
/// unique among `taken` with a number.
pub fn derive_mail_account_id(address: &str, taken: &[&str]) -> String {
    let letters: String = address
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| if is_id_char(c) { c } else { '-' })
        .take(LONGEST_ID - 4)
        .collect();
    let base = if letters.is_empty() {
        "account".to_owned()
    } else {
        letters
    };
    let mut candidate = base.clone();
    let mut number = 2;
    while taken.contains(&candidate.as_str()) {
        candidate = format!("{base}-{number}");
        number += 1;
    }
    candidate
}

fn is_id_char(c: char) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '@' | '-')
}

fn problem(span: Range<usize>, reason: impl Into<String>) -> FilingError {
    FilingError {
        span,
        reason: reason.into(),
    }
}

/// Checks the `[[mail.account]]` entries as text; nothing is looked up or opened.
pub fn resolve_mail_accounts(section: &MailSection) -> Result<Vec<MailAccount>, FilingError> {
    let mut accounts: Vec<MailAccount> = Vec::new();
    for entry in &section.account {
        let account = resolve_account(entry)?;
        if accounts.iter().any(|known| known.id == account.id) {
            return Err(problem(
                entry.id.span(),
                format!("the account id \"{}\" is used twice", account.id),
            ));
        }
        accounts.push(account);
    }
    Ok(accounts)
}

fn resolve_account(entry: &MailAccountSection) -> Result<MailAccount, FilingError> {
    let id = entry.id.get_ref().trim();
    if id.is_empty() || id.chars().count() > LONGEST_ID || !id.chars().all(is_id_char) {
        return Err(problem(
            entry.id.span(),
            format!(
                "id must be 1 to {LONGEST_ID} characters out of a-z, 0-9, `.`, `_`, `@` and `-`"
            ),
        ));
    }
    let address = entry.address.get_ref().trim();
    if !address_is_plausible(address) {
        return Err(problem(
            entry.address.span(),
            "address must look like name@domain, without spaces",
        ));
    }
    let kind = MailKind::from_key(entry.kind.get_ref()).ok_or_else(|| {
        problem(
            entry.kind.span(),
            format!(
                "kind \"{}\" is unknown; use outlook, gmail or imap",
                entry.kind.get_ref()
            ),
        )
    })?;
    let preset = kind.preset();
    let imap = match (&entry.imap, &preset) {
        (Some(own), _) => resolve_server(own, ServerRole::Imap)?,
        (None, Some((imap, _))) => imap.clone(),
        (None, None) => {
            return Err(problem(
                entry.kind.span(),
                "an imap account needs a [mail.account.imap] table with host",
            ))
        }
    };
    let smtp = match (&entry.smtp, &preset) {
        (Some(own), _) => Some(resolve_server(own, ServerRole::Smtp)?),
        (None, Some((_, smtp))) => Some(smtp.clone()),
        (None, None) => None,
    };
    let since = match &entry.since {
        None => MailSince::default(),
        Some(text) => MailSince::from_key(text.get_ref()).ok_or_else(|| {
            problem(
                text.span(),
                "since must be all, or a number with m (months) or y (years), like 6m or 2y",
            )
        })?,
    };
    let user = match &entry.user {
        None => address.to_owned(),
        Some(text) => {
            let user = text.get_ref().trim();
            if user.is_empty() || user.chars().any(char::is_control) {
                return Err(problem(
                    text.span(),
                    "user must not be empty and must not contain control characters",
                ));
            }
            user.to_owned()
        }
    };
    let name = entry
        .name
        .as_ref()
        .map(|name| name.get_ref().trim())
        .filter(|name| !name.is_empty())
        .unwrap_or(address);
    Ok(MailAccount {
        id: id.to_owned(),
        name: name.to_owned(),
        address: address.to_owned(),
        user,
        kind,
        imap,
        smtp,
        folders: entry
            .folders
            .iter()
            .map(|folder| folder.trim().to_owned())
            .filter(|folder| !folder.is_empty())
            .collect(),
        since,
        skip_attachments: entry.skip_attachments,
        learn: entry.learn,
        paused: entry.paused,
    })
}

fn address_is_plausible(address: &str) -> bool {
    let Some((local, domain)) = address.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && !domain.is_empty()
        && !domain.contains('@')
        && !address.chars().any(|c| c.is_whitespace() || c.is_control())
}

#[derive(Clone, Copy)]
enum ServerRole {
    Imap,
    Smtp,
}

fn resolve_server(
    section: &MailServerSection,
    role: ServerRole,
) -> Result<MailServer, FilingError> {
    let host = section.host.get_ref().trim();
    if host.is_empty()
        || host
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '@' | '/' | ':'))
    {
        return Err(problem(
            section.host.span(),
            "host must not be empty and must not contain spaces, `@`, `/` or `:`",
        ));
    }
    let security = match &section.security {
        None => MailSecurity::Tls,
        Some(text) => MailSecurity::from_key(text.get_ref())
            .ok_or_else(|| problem(text.span(), "security must be tls or starttls"))?,
    };
    let port = match &section.port {
        None => default_port(role, security),
        Some(port) => u16::try_from(*port.get_ref())
            .ok()
            .filter(|number| *number != 0)
            .ok_or_else(|| problem(port.span(), "port must be a number from 1 to 65535"))?,
    };
    Ok(MailServer {
        host: host.to_owned(),
        port,
        security,
    })
}

fn default_port(role: ServerRole, security: MailSecurity) -> u16 {
    match (role, security) {
        (ServerRole::Imap, MailSecurity::Tls) => 993,
        (ServerRole::Imap, MailSecurity::StartTls) => 143,
        (ServerRole::Smtp, MailSecurity::Tls) => 465,
        (ServerRole::Smtp, MailSecurity::StartTls) => 587,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GMAIL: &str =
        "[[mail.account]]\nid = \"anna\"\naddress = \"anna@gmail.com\"\nkind = \"gmail\"\n";

    #[test]
    fn gmail_takes_its_servers_from_the_preset() {
        let config = from_text(GMAIL).unwrap();
        let account = &config.mail_accounts[0];
        assert_eq!(account.kind, MailKind::Gmail);
        assert_eq!(account.name, "anna@gmail.com");
        assert_eq!(
            account.imap,
            MailServer {
                host: "imap.gmail.com".to_owned(),
                port: 993,
                security: MailSecurity::Tls
            }
        );
        let smtp = account.smtp.as_ref().unwrap();
        assert_eq!((smtp.host.as_str(), smtp.port), ("smtp.gmail.com", 465));
        assert_eq!(account.since, MailSince::Months(24));
        assert!(account.folders.is_empty());
        assert!(!account.skip_attachments);
        assert!(account.learn);
    }

    #[test]
    fn learning_can_be_switched_off_per_account() {
        let config = from_text(&format!("{GMAIL}learn = false\n")).unwrap();
        assert!(!config.mail_accounts[0].learn);
    }

    #[test]
    fn outlook_uses_starttls_for_sending() {
        let config = from_text(
            "[[mail.account]]\nid = \"privat\"\nname = \"Privat\"\naddress = \"a@outlook.de\"\nkind = \"outlook\"\n",
        )
        .unwrap();
        let account = &config.mail_accounts[0];
        assert_eq!(account.name, "Privat");
        assert_eq!(account.imap.host, "outlook.office365.com");
        let smtp = account.smtp.as_ref().unwrap();
        assert_eq!((smtp.port, smtp.security), (587, MailSecurity::StartTls));
    }

    #[test]
    fn an_imap_account_has_its_own_servers_and_default_ports() {
        let config = from_text(
            "[[mail.account]]\nid = \"firma\"\naddress = \"r@firma.example\"\nkind = \"imap\"\n\
             folders = [\"INBOX\", \" Rechnungen \", \"\"]\nsince = \"6m\"\nskip_attachments = true\n\
             [mail.account.imap]\nhost = \"mail.firma.example\"\nsecurity = \"starttls\"\n\
             [mail.account.smtp]\nhost = \"smtp.firma.example\"\nport = 2525\n",
        )
        .unwrap();
        let account = &config.mail_accounts[0];
        assert_eq!(
            (account.imap.port, account.imap.security),
            (143, MailSecurity::StartTls)
        );
        let smtp = account.smtp.as_ref().unwrap();
        assert_eq!((smtp.port, smtp.security), (2525, MailSecurity::Tls));
        assert_eq!(account.folders, ["INBOX", "Rechnungen"]);
        assert_eq!(account.since, MailSince::Months(6));
        assert!(account.skip_attachments);
    }

    fn error_of(text: &str) -> ConfigError {
        from_text(text).unwrap_err()
    }

    #[test]
    fn an_imap_account_without_a_server_names_the_line_of_its_kind() {
        let error = error_of(
            "version = 1\n[[mail.account]]\nid = \"x\"\naddress = \"a@b.example\"\nkind = \"imap\"\n",
        );
        assert_eq!(error.line(), Some(5));
        assert!(error.reason().contains("imap"), "{error}");
    }

    #[test]
    fn mistakes_name_their_line() {
        let unknown_kind =
            error_of("[[mail.account]]\nid = \"x\"\naddress = \"a@b.example\"\nkind = \"aol\"\n");
        assert_eq!(unknown_kind.line(), Some(4));
        let bad_address =
            error_of("[[mail.account]]\nid = \"x\"\naddress = \"nobody\"\nkind = \"gmail\"\n");
        assert_eq!(bad_address.line(), Some(3));
        let bad_port = error_of(
            "[[mail.account]]\nid = \"x\"\naddress = \"a@b.example\"\nkind = \"imap\"\n\
             [mail.account.imap]\nhost = \"h.example\"\nport = 70000\n",
        );
        assert_eq!(bad_port.line(), Some(7));
        let bad_since = error_of(
            "[[mail.account]]\nid = \"x\"\naddress = \"a@b.example\"\nkind = \"gmail\"\nsince = \"soon\"\n",
        );
        assert_eq!(bad_since.line(), Some(5));
    }

    #[test]
    fn a_second_account_with_the_same_id_is_refused() {
        let error = error_of(&format!("{GMAIL}{GMAIL}"));
        assert_eq!(error.line(), Some(6));
        assert!(error.reason().contains("twice"), "{error}");
    }

    #[test]
    fn an_unknown_key_is_refused() {
        error_of(&format!("{GMAIL}password = \"secret\"\n"));
    }

    #[test]
    fn the_user_is_the_address_unless_the_file_names_one() {
        let plain = from_text(GMAIL).unwrap();
        assert_eq!(plain.mail_accounts[0].user, "anna@gmail.com");
        let own = from_text(&format!("{GMAIL}user = \"anna.login\"\n")).unwrap();
        assert_eq!(own.mail_accounts[0].user, "anna.login");
        let empty = error_of(&format!("{GMAIL}user = \" \"\n"));
        assert_eq!(empty.line(), Some(5));
    }

    #[test]
    fn since_reads_months_and_years() {
        assert_eq!(MailSince::from_key("all"), Some(MailSince::All));
        assert_eq!(MailSince::from_key("2y"), Some(MailSince::Months(24)));
        assert_eq!(MailSince::from_key("18m"), Some(MailSince::Months(18)));
        for bad in ["", "m", "0m", "2", "x2y", "-1m"] {
            assert_eq!(MailSince::from_key(bad), None, "{bad}");
        }
        assert_eq!(MailSince::Months(24).key(), "2y");
        assert_eq!(MailSince::Months(18).key(), "18m");
    }

    #[test]
    fn ids_come_from_the_address_and_stay_unique() {
        assert_eq!(
            derive_mail_account_id("Anna.B@Gmail.com", &[]),
            "anna.b@gmail.com"
        );
        assert_eq!(derive_mail_account_id("a b@x.de", &[]), "a-b@x.de");
        assert_eq!(
            derive_mail_account_id("a@x.de", &["a@x.de", "a@x.de-2"]),
            "a@x.de-3"
        );
        assert_eq!(derive_mail_account_id("  ", &[]), "account");
    }
}

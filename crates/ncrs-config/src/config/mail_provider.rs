//! The mail providers ncrs knows by their domain: which servers an address at them uses, so the
//! person types an address and a password and nothing else.

use super::mail::{MailSecurity, MailServer};

/// A provider with its own IMAP and SMTP servers that is not one of the three tiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MailProvider {
    Gmx,
    WebDe,
    Posteo,
    TOnline,
    ICloud,
    MailboxOrg,
    Ionos,
    Yahoo,
}

/// What the password of the provider is called, for the label of the field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasswordName {
    Password,
    AppPassword,
    MailPassword,
}

impl MailProvider {
    pub const ALL: [Self; 8] = [
        Self::Gmx,
        Self::WebDe,
        Self::Posteo,
        Self::TOnline,
        Self::ICloud,
        Self::MailboxOrg,
        Self::Ionos,
        Self::Yahoo,
    ];

    /// The name as the provider writes it; brand names are not translated.
    pub fn name(self) -> &'static str {
        match self {
            Self::Gmx => "GMX",
            Self::WebDe => "Web.de",
            Self::Posteo => "Posteo",
            Self::TOnline => "T-Online",
            Self::ICloud => "iCloud",
            Self::MailboxOrg => "mailbox.org",
            Self::Ionos => "IONOS",
            Self::Yahoo => "Yahoo",
        }
    }

    /// The domains of the addresses at this provider, lower case.
    pub fn domains(self) -> &'static [&'static str] {
        match self {
            Self::Gmx => &["gmx.de", "gmx.net", "gmx.at", "gmx.ch", "gmx.com"],
            Self::WebDe => &["web.de"],
            Self::Posteo => &["posteo.de", "posteo.net", "posteo.eu", "posteo.at"],
            Self::TOnline => &["t-online.de", "magenta.de"],
            Self::ICloud => &["icloud.com", "me.com", "mac.com"],
            Self::MailboxOrg => &["mailbox.org"],
            Self::Ionos => &["ionos.de", "online.de", "1und1.de"],
            Self::Yahoo => &["yahoo.com", "yahoo.de", "ymail.com", "rocketmail.com"],
        }
    }

    /// The incoming (IMAP) and the outgoing (SMTP) server.
    pub fn servers(self) -> (MailServer, MailServer) {
        let server = |host: &str, port, security| MailServer {
            host: host.to_owned(),
            port,
            security,
        };
        use MailSecurity::{StartTls, Tls};
        match self {
            Self::Gmx => (
                server("imap.gmx.net", 993, Tls),
                server("mail.gmx.net", 587, StartTls),
            ),
            Self::WebDe => (
                server("imap.web.de", 993, Tls),
                server("smtp.web.de", 587, StartTls),
            ),
            Self::Posteo => (
                server("posteo.de", 993, Tls),
                server("posteo.de", 587, StartTls),
            ),
            Self::TOnline => (
                server("secureimap.t-online.de", 993, Tls),
                server("securesmtp.t-online.de", 465, Tls),
            ),
            Self::ICloud => (
                server("imap.mail.me.com", 993, Tls),
                server("smtp.mail.me.com", 587, StartTls),
            ),
            Self::MailboxOrg => (
                server("imap.mailbox.org", 993, Tls),
                server("smtp.mailbox.org", 465, Tls),
            ),
            Self::Ionos => (
                server("imap.ionos.de", 993, Tls),
                server("smtp.ionos.de", 587, StartTls),
            ),
            Self::Yahoo => (
                server("imap.mail.yahoo.com", 993, Tls),
                server("smtp.mail.yahoo.com", 465, Tls),
            ),
        }
    }

    pub fn password_name(self) -> PasswordName {
        match self {
            Self::ICloud | Self::Yahoo => PasswordName::AppPassword,
            Self::TOnline => PasswordName::MailPassword,
            Self::Gmx | Self::WebDe | Self::Posteo | Self::MailboxOrg | Self::Ionos => {
                PasswordName::Password
            }
        }
    }

    /// The provider's own site, where the person signs in to change the mailbox settings.
    pub fn site(self) -> &'static str {
        match self {
            Self::Gmx => "https://www.gmx.net",
            Self::WebDe => "https://web.de",
            Self::Posteo => "https://posteo.de",
            Self::TOnline => "https://www.t-online.de",
            Self::ICloud => "https://www.icloud.com",
            Self::MailboxOrg => "https://mailbox.org",
            Self::Ionos => "https://www.ionos.de",
            Self::Yahoo => "https://mail.yahoo.com",
        }
    }

    /// The provider an address belongs to, by its domain.
    pub fn for_address(address: &str) -> Option<Self> {
        let domain = domain_of(address)?;
        Self::ALL
            .into_iter()
            .find(|provider| provider.domains().contains(&domain.as_str()))
    }

    /// The provider whose incoming server is `host`; for a saved account.
    pub fn for_imap_host(host: &str) -> Option<Self> {
        let wanted = host.trim().to_ascii_lowercase();
        Self::ALL
            .into_iter()
            .find(|provider| provider.servers().0.host == wanted)
    }
}

/// The part after the `@`, lower case; none until there is a dot-separated domain that is
/// not cut off at the dot.
pub fn domain_of(address: &str) -> Option<String> {
    let (_local, raw_domain) = address.trim().split_once('@')?;
    let domain = raw_domain.trim().to_ascii_lowercase();
    let complete = domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !domain.contains('@')
        && !domain.chars().any(char::is_whitespace);
    complete.then_some(domain)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_finds_its_provider_by_the_domain() {
        assert_eq!(
            MailProvider::for_address(" Name@GMX.de "),
            Some(MailProvider::Gmx)
        );
        assert_eq!(
            MailProvider::for_address("a@icloud.com"),
            Some(MailProvider::ICloud)
        );
        assert_eq!(MailProvider::for_address("a@firma.example"), None);
        assert_eq!(MailProvider::for_address("a@gmx."), None);
        assert_eq!(MailProvider::for_address("gmx.de"), None);
    }

    #[test]
    fn the_domain_is_only_known_once_it_is_typed_to_the_end() {
        assert_eq!(domain_of("a@gmx"), None);
        assert_eq!(domain_of("a@gmx.de").as_deref(), Some("gmx.de"));
    }

    #[test]
    fn no_domain_belongs_to_two_providers() {
        let mut seen = Vec::new();
        for provider in MailProvider::ALL {
            for domain in provider.domains() {
                assert!(!seen.contains(domain), "{domain}");
                seen.push(domain);
            }
        }
    }

    #[test]
    fn a_saved_account_finds_its_provider_by_the_server() {
        for provider in MailProvider::ALL {
            let (imap, _smtp) = provider.servers();
            assert_eq!(MailProvider::for_imap_host(&imap.host), Some(provider));
        }
        assert_eq!(MailProvider::for_imap_host("mail.firma.example"), None);
    }
}

use super::*;

const MAIL_TABLE: &str = "mail";
const ACCOUNT_KEY: &str = "account";

/// Replaces the `[[mail.account]]` entries of the config at `path` with
/// `accounts`, keeping every other line, comment and section as written, and
/// returns the config read back from disk. An empty list removes the entries.
pub fn write_mail_accounts(
    path: &Path,
    accounts: &[MailAccount],
) -> Result<Config, FilingWriteError> {
    write_edited(path, home_from_env().as_deref(), |source| {
        with_mail_accounts(source, path, accounts)
    })
}

/// `source` with `accounts` as its `[[mail.account]]` entries. The servers of
/// Gmail and Outlook accounts are written only where they differ from the preset.
pub fn with_mail_accounts(
    source: &str,
    path: &Path,
    accounts: &[MailAccount],
) -> Result<String, FilingWriteError> {
    let mut document = parse_document(source, path)?;
    let mail = sub_table(document.as_table_mut(), MAIL_TABLE, true)
        .ok_or_else(|| not_a_table(path, MAIL_TABLE))?;
    let first_prefix = mail
        .get(ACCOUNT_KEY)
        .and_then(toml_edit::Item::as_array_of_tables)
        .and_then(|old| old.get(0))
        .and_then(|first| first.decor().prefix().cloned());
    if accounts.is_empty() {
        mail.remove(ACCOUNT_KEY);
        if mail.is_empty() {
            document.remove(MAIL_TABLE);
        }
        return Ok(document.to_string());
    }
    let mut entries = toml_edit::ArrayOfTables::new();
    for account in accounts {
        let mut entry = account_table(account);
        if entries.is_empty() {
            if let Some(prefix) = first_prefix.clone() {
                entry.decor_mut().set_prefix(prefix);
            }
        }
        entries.push(entry);
    }
    mail.insert(ACCOUNT_KEY, toml_edit::Item::ArrayOfTables(entries));
    Ok(document.to_string())
}

fn account_table(account: &MailAccount) -> toml_edit::Table {
    let mut entry = toml_edit::Table::new();
    entry.insert("id", toml_edit::value(account.id.as_str()));
    if account.name != account.address {
        entry.insert("name", toml_edit::value(account.name.as_str()));
    }
    entry.insert("address", toml_edit::value(account.address.as_str()));
    if account.user != account.address {
        entry.insert("user", toml_edit::value(account.user.as_str()));
    }
    entry.insert("kind", toml_edit::value(account.kind.key()));
    if !account.folders.is_empty() {
        let folders: toml_edit::Array = account.folders.iter().map(String::as_str).collect();
        entry.insert("folders", toml_edit::value(folders));
    }
    entry.insert("since", toml_edit::value(account.since.key()));
    if account.skip_attachments {
        entry.insert("skip_attachments", toml_edit::value(true));
    }
    if !account.learn {
        entry.insert("learn", toml_edit::value(false));
    }
    if account.paused {
        entry.insert("paused", toml_edit::value(true));
    }
    let preset = account.kind.preset();
    if preset.as_ref().map(|(imap, _)| imap) != Some(&account.imap) {
        entry.insert("imap", server_table(&account.imap));
    }
    if preset.as_ref().map(|(_, smtp)| smtp) != account.smtp.as_ref() {
        if let Some(smtp) = &account.smtp {
            entry.insert("smtp", server_table(smtp));
        }
    }
    entry
}

fn server_table(server: &MailServer) -> toml_edit::Item {
    let mut table = toml_edit::Table::new();
    table.insert("host", toml_edit::value(server.host.as_str()));
    table.insert("port", toml_edit::value(i64::from(server.port)));
    table.insert("security", toml_edit::value(server.security.key()));
    toml_edit::Item::Table(table)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gmail(id: &str) -> MailAccount {
        MailAccount {
            id: id.to_owned(),
            name: "Privat".to_owned(),
            address: format!("{id}@gmail.com"),
            user: "anna.login".to_owned(),
            kind: MailKind::Gmail,
            imap: MailKind::Gmail.preset().unwrap().0,
            smtp: MailKind::Gmail.preset().map(|(_, smtp)| smtp),
            folders: vec!["INBOX".to_owned()],
            since: MailSince::Months(6),
            skip_attachments: true,
            learn: false,
            paused: true,
        }
    }

    fn firma() -> MailAccount {
        MailAccount {
            id: "firma".to_owned(),
            name: "r@firma.example".to_owned(),
            address: "r@firma.example".to_owned(),
            user: "r@firma.example".to_owned(),
            kind: MailKind::Imap,
            imap: MailServer {
                host: "mail.firma.example".to_owned(),
                port: 143,
                security: MailSecurity::StartTls,
            },
            smtp: None,
            folders: Vec::new(),
            since: MailSince::All,
            skip_attachments: false,
            learn: true,
            paused: false,
        }
    }

    #[test]
    fn accounts_are_written_and_read_back() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("config.toml");
        let accounts = vec![gmail("anna"), firma()];
        let read_back = write_mail_accounts(&path, &accounts).unwrap().mail_accounts;
        assert_eq!(read_back, accounts);
    }

    #[test]
    fn a_preset_server_is_not_written() {
        let text = with_mail_accounts("", Path::new("config.toml"), &[gmail("anna")]).unwrap();
        assert!(!text.contains("imap.gmail.com"), "{text}");
        assert!(!text.contains("password"), "{text}");
    }

    #[test]
    fn other_sections_and_comments_stay_and_an_empty_list_removes_the_accounts() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("config.toml");
        std::fs::write(&path, "# mine\nfavourites_bar = false\n").unwrap();
        write_mail_accounts(&path, &[gmail("anna")]).unwrap();
        let config = write_mail_accounts(&path, &[]).unwrap();
        assert!(config.mail_accounts.is_empty());
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("# mine") && text.contains("favourites_bar"),
            "{text}"
        );
        assert!(!text.contains("mail"), "{text}");
    }
}

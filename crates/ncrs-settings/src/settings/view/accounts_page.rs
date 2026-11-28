//! The Accounts page: the mailboxes on top, the saved SFTP servers below them.

use super::*;
use crate::accounts::view::since_label;
use crate::accounts::{saved_accounts, AccountsMessage};
use ncrs_config::config::{MailAccount, MailKind, MailSince};
use ncrs_ui_kit::setting_rows::RowButton;

fn send(message: AccountsMessage) -> Message {
    SettingsMessage::Accounts(message)
}

pub fn accounts_groups<'a>(view: &SettingsView<'a>) -> Vec<Group<'a>> {
    let mut groups = vec![mail_group(view)];
    let mut servers = servers_groups(view);
    if let Some(first) = servers.first_mut() {
        first.title = view.lang.text(Msg::SettingsAccountsSftpTitle).to_owned();
    }
    groups.extend(servers);
    groups
}

fn kind_texts(kind: MailKind) -> (Msg, Msg, Msg) {
    match kind {
        MailKind::Outlook => (
            Msg::SettingsAccountsTileOutlook,
            Msg::SettingsAccountsTileOutlookNote,
            Msg::SettingsAccountsAddOutlook,
        ),
        MailKind::Gmail => (
            Msg::SettingsAccountsTileGmail,
            Msg::SettingsAccountsTileGmailNote,
            Msg::SettingsAccountsAddGmail,
        ),
        MailKind::Imap => (
            Msg::SettingsAccountsTileImap,
            Msg::SettingsAccountsTileImapNote,
            Msg::SettingsAccountsAddImap,
        ),
    }
}

const KINDS: [MailKind; 3] = [MailKind::Outlook, MailKind::Gmail, MailKind::Imap];

fn mail_group<'a>(view: &SettingsView<'a>) -> Group<'a> {
    let (lang, palette) = (view.lang, view.palette);
    let accounts = saved_accounts(view.state);
    let listed = |row: SettingRow<'a>| SettingRow {
        in_command_list: true,
        ..row
    };
    let mut group = if accounts.is_empty() {
        let tiles = KINDS
            .into_iter()
            .map(|kind| {
                let (title, note, add) = kind_texts(kind);
                listed(SettingRow::listed_buttons(
                    lang.text(title).to_owned(),
                    Some(lang.text(note).to_owned()),
                    None,
                    vec![RowButton::new(
                        lang.text(add),
                        Some(send(AccountsMessage::Add(kind))),
                        Tone::Secondary,
                    )],
                    palette,
                ))
            })
            .collect();
        Group::headed(
            lang.text(Msg::SettingsAccountsMailTitle),
            Some(lang.text(Msg::SettingsAccountsEmpty)),
            Vec::new(),
            tiles,
            palette,
        )
    } else {
        let adds = KINDS
            .into_iter()
            .map(|kind| {
                RowButton::new(
                    lang.text(kind_texts(kind).2),
                    Some(send(AccountsMessage::Add(kind))),
                    Tone::Secondary,
                )
            })
            .collect();
        let rows = accounts
            .iter()
            .map(|account| {
                listed(SettingRow::listed_buttons(
                    account.name.clone(),
                    Some(summary(account, lang)),
                    None,
                    vec![
                        RowButton::new(
                            lang.text(Msg::SettingsAccountsDetails),
                            Some(send(AccountsMessage::Edit(account.id.clone()))),
                            Tone::Secondary,
                        ),
                        RowButton::new(
                            lang.text(Msg::SettingsServersRemove),
                            Some(send(AccountsMessage::AskRemove(account.id.clone()))),
                            Tone::Secondary,
                        ),
                    ],
                    palette,
                ))
            })
            .collect();
        Group::headed(
            lang.text(Msg::SettingsAccountsMailTitle),
            None,
            adds,
            rows,
            palette,
        )
    };
    group.intro = Some(lang.text(Msg::SettingsAccountsMailIntro).to_owned());
    group
}

/// Address, kind, folders, period and, when they are off, the attachments.
fn summary(account: &MailAccount, lang: Language) -> String {
    let kind = match account.kind {
        MailKind::Outlook => Msg::SettingsAccountsKindOutlook,
        MailKind::Gmail => Msg::SettingsAccountsKindGmail,
        MailKind::Imap => Msg::SettingsAccountsKindImap,
    };
    let folders = match account.folders.len() {
        0 => lang.text(Msg::SettingsAccountsFoldersAll).to_owned(),
        1 => lang.text(Msg::SettingsAccountsFoldersOne).to_owned(),
        count => fill_template(
            lang.text(Msg::SettingsAccountsFoldersSome),
            &[("{count}", &count.to_string())],
        ),
    };
    let since = match account.since {
        MailSince::Months(1) => lang.text(Msg::SettingsAccountsSinceOneMonth).to_owned(),
        MailSince::Months(months) if ![6, 12, 24].contains(&months) => fill_template(
            lang.text(Msg::SettingsAccountsSinceMonths),
            &[("{count}", &months.to_string())],
        ),
        known => lang.text(since_label(known)).to_owned(),
    };
    let mut parts = Vec::new();
    if account.name != account.address {
        parts.push(account.address.clone());
    }
    parts.extend([lang.text(kind).to_owned(), folders, since]);
    if account.skip_attachments {
        parts.push(
            lang.text(Msg::SettingsAccountsAttachmentsSkipped)
                .to_owned(),
        );
    }
    parts.join(" \u{b7} ")
}

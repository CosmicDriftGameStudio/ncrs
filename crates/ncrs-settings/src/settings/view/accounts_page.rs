//! The Accounts page: the mailboxes on top, the saved SFTP servers below them.

use super::accounts_table::{chosen, detail_rows, table_row, total_row};
use super::*;
use crate::accounts::{saved_accounts, AccountsMessage};
use ncrs_config::config::MailKind;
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
    let mut group = if accounts.is_empty() {
        let tiles = KINDS
            .into_iter()
            .map(|kind| {
                let (title, note, add) = kind_texts(kind);
                SettingRow {
                    in_command_list: true,
                    ..SettingRow::listed_buttons(
                        lang.text(title).to_owned(),
                        Some(lang.text(note).to_owned()),
                        None,
                        vec![RowButton::new(
                            lang.text(add),
                            Some(send(AccountsMessage::Add(kind))),
                            Tone::Secondary,
                        )],
                        palette,
                    )
                }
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
        let selected = view.state.selected_account.as_deref();
        let mut rows = Vec::new();
        if let Some(current) = chosen(&accounts, selected) {
            rows.push(table_row(view, &accounts, &current.id));
            rows.extend(total_row(view));
            rows.extend(detail_rows(view, current));
        }
        let note = fill_template(
            lang.text(Msg::SettingsAccountsMailNote),
            &[
                ("{count}", &accounts.len().to_string()),
                ("{new}", &view.facts.mail.new_mails().to_string()),
            ],
        );
        Group::headed(
            lang.text(Msg::SettingsAccountsMailTitle),
            Some(&note),
            adds,
            rows,
            palette,
        )
    };
    group.intro = Some(lang.text(Msg::SettingsAccountsMailIntro).to_owned());
    group
}

//! The Accounts page: the mailboxes on top, the saved SFTP servers below them.

use super::accounts_detail::{detail_card_title, detail_rows};
use super::accounts_table::{chosen, table_row, total_row};
use super::*;
use crate::accounts::{saved_accounts, AccountsMessage};
use crate::facts::MailSyncState;
use ncrs_config::config::MailKind;
use ncrs_ui_kit::choice_tiles::{choice_tiles, Tile};
use ncrs_ui_kit::kit::Icon;
use ncrs_ui_kit::setting_rows::{RowButton, RowLayout};

fn send(message: AccountsMessage) -> Message {
    SettingsMessage::Accounts(message)
}

pub fn accounts_groups<'a>(view: &SettingsView<'a>) -> Vec<Group<'a>> {
    let mut groups = mail_groups(view);
    let mut servers = servers_groups(view);
    if let Some(first) = servers.first_mut() {
        first.title = ncrs_ui_kit::setting_rows::card_title(
            view.lang.text(Msg::SettingsAccountsSftpTitle),
            view.lang.text(Msg::SettingsAccountsSftpNote),
        );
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

/// While the browser is open for a new Outlook mailbox: the wait with its way out.
fn browser_wait_row<'a>(view: &SettingsView<'a>) -> Option<SettingRow<'a>> {
    let sign_in = view.state.account.as_ref().and_then(|card| {
        crate::accounts::connect_view::sign_in_row(
            card,
            view.facts.index_missing,
            view.lang,
            view.palette,
        )
    })?;
    Some(SettingRow {
        layout: RowLayout::Bare,
        in_command_list: true,
        ..SettingRow::text(String::new(), None, sign_in)
    })
}

const KINDS: [MailKind; 3] = [MailKind::Outlook, MailKind::Gmail, MailKind::Imap];

fn mail_groups<'a>(view: &SettingsView<'a>) -> Vec<Group<'a>> {
    let (lang, palette) = (view.lang, view.palette);
    let accounts = saved_accounts(view.state);
    let mut details = None;
    let group = if accounts.is_empty() {
        let tiles: Vec<_> = KINDS
            .into_iter()
            .map(|kind| {
                let (title, note, _) = kind_texts(kind);
                Tile {
                    icon: Icon::Mail,
                    title: lang.text(title).to_owned(),
                    note: lang.text(note).to_owned(),
                    on_press: send(AccountsMessage::Add(kind)),
                }
            })
            .collect();
        let intro = SettingRow {
            in_command_list: true,
            ..SettingRow::text(
                lang.text(Msg::SettingsAccountsEmpty).to_owned(),
                Some(lang.text(Msg::SettingsAccountsMailIntro).to_owned()),
                iced::widget::Space::new().into(),
            )
        };
        let choose = SettingRow {
            layout: RowLayout::Bare,
            in_command_list: true,
            ..SettingRow::text(String::new(), None, iced::widget::Space::new().into())
        }
        .with_buttons(
            tiles.iter().map(|tile| tile.on_press.clone()).collect(),
            |marked| choice_tiles(tiles.clone(), marked, palette),
        );
        Group::headed(
            lang.text(Msg::SettingsAccountsMailTitle),
            None,
            Vec::new(),
            [intro, choose]
                .into_iter()
                .chain(browser_wait_row(view))
                .collect(),
            palette,
        )
    } else {
        let menu_label = format!("{} \u{2304}", lang.text(Msg::SettingsAccountsAddMenu));
        let adds = if view.state.add_menu_open {
            KINDS
                .into_iter()
                .map(|kind| {
                    RowButton::new(
                        lang.text(kind_texts(kind).2),
                        Some(send(AccountsMessage::Add(kind))),
                        Tone::Secondary,
                    )
                })
                .collect()
        } else {
            vec![RowButton::new(
                &menu_label,
                Some(send(AccountsMessage::ToggleAddMenu)),
                Tone::Secondary,
            )]
        };
        let failing = accounts
            .iter()
            .find(|account| {
                view.facts
                    .mail
                    .of(&account.id)
                    .is_some_and(|known| matches!(known.sync, MailSyncState::Failed(_)))
            })
            .map(|account| account.id.as_str());
        let selected = view.state.selected_account.as_deref().or(failing);
        let mut rows = Vec::new();
        if let Some(current) = chosen(&accounts, selected) {
            rows.push(SettingRow::adding_buttons(
                Some(lang.text(Msg::SettingsAccountsReadOnlyNote).to_owned()),
                None,
                Vec::new(),
                palette,
            ));
            rows.push(table_row(view, &accounts, &current.id));
            rows.extend(total_row(view));
            rows.push(SettingRow {
                in_command_list: true,
                layout: RowLayout::Card,
                ..SettingRow::listed_buttons(
                    lang.text(Msg::SettingsAccountsAddRowTitle).to_owned(),
                    Some(lang.text(Msg::SettingsAccountsAddRowNote).to_owned()),
                    None,
                    adds,
                    palette,
                )
            });
            rows.extend(browser_wait_row(view));
            details = Some(Group {
                intro: None,
                title: detail_card_title(view, current),
                rows: detail_rows(view, current),
            });
        }
        let note = fill_template(
            lang.text(Msg::SettingsAccountsMailNote),
            &[
                ("{count}", &accounts.len().to_string()),
                ("{new}", &view.facts.mail.new_mails().to_string()),
            ],
        );
        Group {
            intro: None,
            title: ncrs_ui_kit::setting_rows::card_title(
                lang.text(Msg::SettingsAccountsMailTitle),
                &note,
            ),
            rows,
        }
    };
    std::iter::once(group).chain(details).collect()
}

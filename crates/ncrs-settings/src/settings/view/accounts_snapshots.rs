//! The Accounts page and the mailbox dialog as pictures. Named for CI, which
//! compares pixels only on macOS.

mod ui_tests {
    use std::path::Path;

    use iced::Size;
    use iced_test::Simulator;
    use ncrs_config::config::{Filing, MailKind, ServerEntry};
    use ncrs_config::SettingsFeature;
    use ncrs_i18n::Language;
    use ncrs_mail::{FolderName, MailError};
    use ncrs_ui_kit::palette::ThemePreset;
    use ncrs_ui_kit::snapshot_support::ReferenceSnapshot as _;
    use ncrs_ui_kit::theme;

    use crate::accounts::{AccountCard, AccountField};
    use crate::facts::{
        DocumentsFacts, FavouritesFacts, MailAccountFacts, MailFacts, MailSyncState, ReposScanFacts,
    };
    use crate::settings::view::{page, SettingsView};
    use crate::settings::SettingsState;

    const WINDOW: Size = Size::new(1740.0, 1130.0);

    const THREE_ACCOUNTS: &str = "\
[[mail.account]]
id = \"marc@outlook.com\"
address = \"marc@outlook.com\"
kind = \"outlook\"

[[mail.account]]
id = \"marc@gmail.com\"
name = \"Private\"
address = \"marc@gmail.com\"
kind = \"gmail\"
folders = [\"INBOX\", \"Sent\"]
since = \"1y\"

[[mail.account]]
id = \"marc@firm.example\"
address = \"marc@firm.example\"
kind = \"imap\"
skip_attachments = true
since = \"all\"

[mail.account.imap]
host = \"mail.firm.example\"
";

    fn state_of(source: &str) -> SettingsState {
        SettingsState::new(
            false,
            Ok(Box::new(ncrs_config::config::from_text(source).unwrap())),
            false,
        )
    }

    /// One mailbox up to date, one reading its first mail, one the server turned away.
    fn three_account_facts() -> DocumentsFacts {
        let account = |id: &str, sync: MailSyncState| MailAccountFacts {
            id: id.to_owned(),
            mails: 1200,
            bytes: 48_000_000,
            sync,
            since_day: Some("2024-03-01".to_owned()),
            ..MailAccountFacts::default()
        };
        DocumentsFacts {
            mail: MailFacts {
                accounts: vec![
                    account("marc@outlook.com", MailSyncState::Current),
                    account(
                        "marc@gmail.com",
                        MailSyncState::Reading {
                            done: 400,
                            total: 1200,
                            minutes_left: Some(3),
                        },
                    ),
                    account(
                        "marc@firm.example",
                        MailSyncState::Failed(MailError::PasswordRejected),
                    ),
                ],
            },
            ..DocumentsFacts::default()
        }
    }

    fn checked_gmail_card() -> AccountCard {
        let mut card = AccountCard::new(MailKind::Gmail);
        card.set_field(AccountField::Name, "Private".to_owned());
        card.set_field(AccountField::Address, "marc@gmail.com".to_owned());
        card.set_field(AccountField::Password, "abcdefghijklmnop".to_owned());
        card.list_folders(
            ["INBOX", "Sent", "Drafts", "Archive", "Receipts"]
                .into_iter()
                .map(FolderName::from_raw)
                .collect(),
        );
        card
    }

    fn matches_image(content: iced::Element<'_, crate::message::SettingsMessage>, name: &str) {
        let palette = ThemePreset::DEFAULT.palette();
        let framed = iced::widget::container(content)
            .width(iced::Length::Fill)
            .height(iced::Length::Fill)
            .style(theme::root(&palette));
        let mut simulator = Simulator::with_size(
            iced::Settings {
                default_font: ncrs_ui_kit::APP_FONT,
                ..iced::Settings::default()
            },
            WINDOW,
            framed,
        );
        let matches = simulator
            .snapshot(&iced::Theme::Dark)
            .unwrap()
            .matches_reference_image(format!("tests/snapshots/{name}.png"))
            .unwrap();
        assert!(matches, "{name} differs from its image");
    }

    /// The page, or the dialog `state` asks for, at Marcs window size.
    fn shot(state: &SettingsState, servers: &[ServerEntry], dialog: bool, name: &str) {
        shot_with(state, servers, DocumentsFacts::default(), dialog, name);
    }

    fn shot_with(
        state: &SettingsState,
        servers: &[ServerEntry],
        facts: DocumentsFacts,
        dialog: bool,
        name: &str,
    ) {
        let filing = Filing::default();
        let palette = ThemePreset::DEFAULT.palette();
        let view = SettingsView {
            state,
            preset: ThemePreset::DEFAULT,
            vscode_theme: None,
            filing: &filing,
            servers,
            protection: None,
            home: Path::new("/home/test"),
            keys_changed: 0,
            updates_listed: true,
            entitlement: ncrs_store::Entitlement::Unrestricted,
            facts,
            favourites: FavouritesFacts::default(),
            repos_scan: ReposScanFacts::default(),
            lang: Language::English,
            palette: &palette,
        };
        if dialog {
            let content = crate::dialogs::open_dialog(&view, WINDOW).expect("a dialog is open");
            matches_image(content, name);
        } else {
            let framed = iced::widget::container(page(Some(SettingsFeature::Servers), &view))
                .max_width(ncrs_ui_kit::layout::SETTINGS_PAGE_MAX_WIDTH)
                .padding(ncrs_ui_kit::theme::spacing::XXL);
            matches_image(framed.into(), name);
        }
    }

    #[test]
    fn the_accounts_page_without_a_mailbox_offers_the_three_tiles() {
        shot(&state_of(""), &[], false, "settings-accounts-empty");
    }

    #[test]
    fn the_gmail_dialog_after_the_check_lists_the_folders() {
        let mut state = state_of("");
        state.account = Some(checked_gmail_card());
        shot(&state, &[], true, "settings-accounts-gmail-folders");
    }

    #[test]
    fn three_mailboxes_and_the_sftp_servers_below() {
        let state = state_of(THREE_ACCOUNTS);
        let servers = [ServerEntry {
            name: Some("Office NAS".to_owned()),
            host: "nas.firm.example".to_owned(),
            port: 22,
            user: "marc".to_owned(),
            path: Some("/srv/share".to_owned()),
            key_file: None,
        }];
        shot_with(
            &state,
            &servers,
            three_account_facts(),
            false,
            "settings-accounts-table",
        );
    }

    #[test]
    fn the_table_has_one_row_for_each_mailbox() {
        let state = state_of(THREE_ACCOUNTS);
        let filing = Filing::default();
        let palette = ThemePreset::DEFAULT.palette();
        let view = SettingsView {
            state: &state,
            preset: ThemePreset::DEFAULT,
            vscode_theme: None,
            filing: &filing,
            servers: &[],
            protection: None,
            home: Path::new("/home/test"),
            keys_changed: 0,
            updates_listed: true,
            entitlement: ncrs_store::Entitlement::Unrestricted,
            facts: DocumentsFacts::default(),
            favourites: FavouritesFacts::default(),
            repos_scan: ReposScanFacts::default(),
            lang: Language::English,
            palette: &palette,
        };
        let content = iced::widget::container(page(Some(SettingsFeature::Servers), &view))
            .max_width(ncrs_ui_kit::layout::SETTINGS_PAGE_MAX_WIDTH);
        let mut simulator = Simulator::with_size(iced::Settings::default(), WINDOW, content);
        for name in ["marc@outlook.com", "Private", "marc@firm.example"] {
            assert!(
                simulator.find(name).is_ok(),
                "no table row for the mailbox {name}"
            );
        }
    }

    #[test]
    fn a_rejected_password_shows_in_the_dialog() {
        let mut card = checked_gmail_card();
        card.folders = None;
        card.error = Some(MailError::PasswordRejected);
        let mut state = state_of("");
        state.account = Some(card);
        shot(&state, &[], true, "settings-accounts-error");
    }
}

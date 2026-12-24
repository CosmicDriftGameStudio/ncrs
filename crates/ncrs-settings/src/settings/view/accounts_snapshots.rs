//! The Accounts page and the mailbox dialog as pictures. Named for CI, which
//! compares pixels only on macOS.

mod ui_tests {
    use std::path::Path;

    use iced::Size;
    use iced_test::Simulator;
    use ncrs_config::config::{Filing, MailKind, ServerEntry};
    use ncrs_config::SettingsFeature;
    use ncrs_i18n::Language;
    use ncrs_mail::{Detail, MailError};
    use ncrs_ui_kit::palette::ThemePreset;
    use ncrs_ui_kit::snapshot_support::ReferenceSnapshot as _;
    use ncrs_ui_kit::theme;

    use crate::accounts::{AccountCard, AccountField};
    use crate::facts::{
        DocumentsFacts, FavouritesFacts, MailAccountFacts, MailFacts, MailFolderFact, MailLearning,
        MailSyncState, ModelKind, ReposScanFacts,
    };
    use crate::focus::Focus;
    use crate::question::Asking;
    use crate::settings::view::{page, SettingsView};
    use crate::settings::SettingsState;

    const WINDOW: Size = Size::new(1740.0, 1130.0);

    const THREE_ACCOUNTS: &str = "\
[[mail.account]]
id = \"privat@outlook.de\"
name = \"Privat\"
address = \"privat@outlook.de\"
kind = \"outlook\"
folders = [\"Posteingang\", \"Versicherung\", \"Steuer\", \"Entwürfe\", \"Rechnungen\", \"Verträge\", \"Gesendet\"]

[[mail.account]]
id = \"name.privat@gmail.com\"
name = \"Gmail\"
address = \"name.privat@gmail.com\"
kind = \"gmail\"
folders = [\"Posteingang\", \"Belege\", \"Gesendet\", \"Reisen\"]

[[mail.account]]
id = \"rechnungen@firma.example\"
name = \"Firma\"
address = \"rechnungen@firma.example\"
kind = \"imap\"
folders = [\"INBOX\", \"Rechnungen\", \"Gesendet\"]

[mail.account.imap]
host = \"mail.firma.example\"
";

    /// "More about this account" among the rows the keyboard reaches.
    const CURSOR_ON_MORE: usize = 2;

    fn state_of(source: &str) -> SettingsState {
        SettingsState::new(
            false,
            Ok(Box::new(ncrs_config::config::from_text(source).unwrap())),
            false,
        )
    }

    fn folder(name: &str, mails: u64) -> MailFolderFact {
        MailFolderFact {
            name: name.to_owned(),
            label: name.to_owned(),
            mails,
        }
    }

    /// The mailboxes of the board: Privat 7 of 9 folders, Gmail 4 of 7 labels, Firma refused.
    fn three_account_facts() -> DocumentsFacts {
        let learning = MailLearning::Running {
            since: "02.10.".to_owned(),
            proposals: 17,
            taken: 9,
            with_ok: 6,
            automatic: 3,
            new: 4,
            server: None,
        };
        let account = |id: &str, mails: u64, bytes: u64, with_attachments: u64, new_mails: u64| {
            MailAccountFacts {
                id: id.to_owned(),
                mails,
                bytes,
                with_attachments,
                new_mails,
                last_sync: Some("14:19".to_owned()),
                since_day: Some("27.11.2024".to_owned()),
                learning: learning.clone(),
                ..MailAccountFacts::default()
            }
        };
        DocumentsFacts {
            mail: MailFacts {
                accounts: vec![
                    MailAccountFacts {
                        folders_total: 9,
                        folders: vec![
                            folder("Posteingang", 1363),
                            folder("Versicherung", 88),
                            folder("Steuer", 61),
                            folder("Entwürfe", 12),
                            folder("Papierkorb", 57),
                            folder("Rechnungen", 412),
                            folder("Verträge", 37),
                            folder("Gesendet", 903),
                            folder("Spam", 312),
                        ],
                        ..account("privat@outlook.de", 2876, 1_700_000_000, 1020, 14)
                    },
                    MailAccountFacts {
                        folders_total: 7,
                        folders: vec![
                            folder("Posteingang", 1380),
                            folder("Belege", 402),
                            folder("Familie", 236),
                            folder("Papierkorb", 31),
                            folder("Gesendet", 418),
                            folder("Reisen", 186),
                            folder("Spam", 94),
                        ],
                        ..account("name.privat@gmail.com", 2204, 1_100_000_000, 650, 6)
                    },
                    MailAccountFacts {
                        folders_total: 5,
                        last_sync: Some("13:58".to_owned()),
                        sync: MailSyncState::Failed(MailError::PasswordRejected(Detail::default())),
                        ..account("rechnungen@firma.example", 640, 300_000_000, 260, 0)
                    },
                ],
            },
            ..DocumentsFacts::default()
        }
    }

    fn checked_gmail_card() -> AccountCard {
        let mut card = AccountCard::new(MailKind::Gmail);
        card.set_field(AccountField::Name, "Gmail".to_owned());
        card.set_field(AccountField::Address, "name.privat@gmail.com".to_owned());
        card.set_field(AccountField::Password, "abcdefghijklmnop".to_owned());
        card
    }

    fn matches_image(
        content: iced::Element<'_, crate::message::SettingsMessage>,
        preset: ThemePreset,
        name: &str,
    ) {
        let palette = preset.palette();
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
        shot_in(ThemePreset::DEFAULT, state, servers, facts, dialog, name);
    }

    fn shot_in(
        preset: ThemePreset,
        state: &SettingsState,
        servers: &[ServerEntry],
        facts: DocumentsFacts,
        dialog: bool,
        name: &str,
    ) {
        let filing = Filing::default();
        let palette = preset.palette();
        let view = SettingsView {
            state,
            preset,
            vscode_theme: None,
            filing: &filing,
            servers,
            protection: None,
            home: Path::new("/home/test"),
            keys_changed: 0,
            updates_listed: true,
            entitlement: ncrs_store::Entitlement::Unrestricted,
            full_price: None,
            facts,
            favourites: FavouritesFacts::default(),
            repos_scan: ReposScanFacts::default(),
            lang: Language::German,
            palette: &palette,
            window_width: 1200.0,
            nav_width: None,
        };
        if dialog {
            let content = crate::dialogs::open_dialog(&view, WINDOW).expect("a dialog is open");
            matches_image(content, preset, name);
        } else {
            let framed = iced::widget::container(page(Some(SettingsFeature::Servers), &view))
                .max_width(ncrs_ui_kit::layout::SETTINGS_WIDE_PAGE_MAX_WIDTH)
                .padding(ncrs_ui_kit::theme::spacing::XXL);
            matches_image(framed.into(), preset, name);
        }
    }

    #[test]
    fn the_accounts_page_without_a_mailbox_offers_the_three_tiles() {
        shot(&state_of(""), &[], false, "settings-accounts-empty");
    }

    #[test]
    fn the_gmail_dialog_has_two_fields_and_the_steps() {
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

    /// Teal draws a chosen button in the ink of the cursor row: the box needs its own colours there.
    #[test]
    fn the_box_in_the_folded_row_shows_its_tick_under_the_cursor() {
        let mut state = state_of(THREE_ACCOUNTS);
        state.feature = SettingsFeature::Servers;
        state.focus = Focus::in_rows(CURSOR_ON_MORE);
        shot_in(
            ThemePreset::Teal,
            &state,
            &[],
            three_account_facts(),
            false,
            "settings-accounts-more-cursor-teal",
        );
    }

    #[test]
    fn a_long_name_and_address_and_the_longest_words_are_not_cut_off() {
        let state = state_of(
            "\
[[mail.account]]
id = \"alex.berg@devhub.example\"
name = \"Alex Berg (Devhub Beispiel)\"
address = \"alex.berg@devhub.example\"
kind = \"outlook\"

[[mail.account]]
id = \"rechnungen@firma-langname.example\"
name = \"Firma\"
address = \"rechnungen@firma-langname.example\"
kind = \"gmail\"
folders = [\"INBOX\", \"Rechnungen\"]
",
        );
        let account = |id: &str, folders_total: usize| MailAccountFacts {
            id: id.to_owned(),
            mails: 12_345,
            bytes: 1_700_000_000,
            last_sync: Some("14:19".to_owned()),
            since_day: Some("27.11.2024".to_owned()),
            folders_total,
            ..MailAccountFacts::default()
        };
        let facts = DocumentsFacts {
            mail: MailFacts {
                accounts: vec![
                    account("alex.berg@devhub.example", 0),
                    account("rechnungen@firma-langname.example", 40),
                ],
            },
            ..DocumentsFacts::default()
        };
        shot_with(&state, &[], facts, false, "settings-accounts-long-words");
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
            full_price: None,
            facts: DocumentsFacts::default(),
            favourites: FavouritesFacts::default(),
            repos_scan: ReposScanFacts::default(),
            lang: Language::German,
            palette: &palette,
            window_width: 1200.0,
            nav_width: None,
        };
        let content = iced::widget::container(page(Some(SettingsFeature::Servers), &view))
            .max_width(ncrs_ui_kit::layout::SETTINGS_WIDE_PAGE_MAX_WIDTH);
        let mut simulator = Simulator::with_size(iced::Settings::default(), WINDOW, content);
        for name in ["Privat", "Gmail", "Firma"] {
            assert!(
                simulator.find(name).is_ok(),
                "no table row for the mailbox {name}"
            );
        }
    }

    fn imap_card() -> AccountCard {
        let mut card = AccountCard::new(MailKind::Imap);
        card.set_field(AccountField::User, "name.mueller@gmx.de".to_owned());
        card.set_field(AccountField::Address, "name.mueller@gmx.de".to_owned());
        card.set_field(AccountField::Password, "abcdefghijklmnop".to_owned());
        card
    }

    fn imap_shot(error: Option<MailError>, name: &str) {
        let mut card = imap_card();
        card.error = error;
        let mut state = state_of("");
        state.account = Some(card);
        shot(&state, &[], true, name);
    }

    #[test]
    fn the_imap_dialog_has_incoming_and_outgoing_parts() {
        imap_shot(None, "settings-accounts-imap");
    }

    #[test]
    fn the_imap_dialog_marks_a_refused_password() {
        imap_shot(
            Some(MailError::PasswordRejected(Detail::default())),
            "settings-accounts-imap-rejected",
        );
    }

    #[test]
    fn the_imap_dialog_says_when_the_server_is_not_found() {
        let mut card = AccountCard::new(MailKind::Imap);
        card.set_field(AccountField::Address, "rechnungen@firma.example".to_owned());
        card.set_field(AccountField::Host, "mail.firma.example".to_owned());
        card.set_field(AccountField::Password, "abcdefghijklmnop".to_owned());
        card.error = Some(MailError::HostNotFound(Detail::new(
            "mail.firma.example:993",
            "",
        )));
        let mut state = state_of("");
        state.account = Some(card);
        shot(&state, &[], true, "settings-accounts-imap-not-found");
    }

    #[test]
    fn the_outlook_sign_in_waits_in_a_row_under_the_tiles() {
        let mut card = AccountCard::new(MailKind::Outlook);
        card.set_field(AccountField::Address, "privat@outlook.de".to_owned());
        card.phase = crate::accounts::Phase::SigningIn;
        let mut state = state_of("");
        state.account = Some(card);
        shot(&state, &[], false, "settings-accounts-browser-wait");
    }

    #[test]
    fn the_three_ways_an_outlook_sign_in_fails() {
        let palette = ThemePreset::DEFAULT.palette();
        let framed = iced::widget::container(crate::accounts::connect_view::every_sign_in_failure(
            Language::German,
            &palette,
        ))
        .max_width(ncrs_ui_kit::layout::SETTINGS_WIDE_PAGE_MAX_WIDTH)
        .padding(ncrs_ui_kit::theme::spacing::XXL);
        matches_image(
            framed.into(),
            ThemePreset::DEFAULT,
            "settings-accounts-sign-in-failures",
        );
    }

    fn table_shot(
        selected: &str,
        facts: DocumentsFacts,
        prepare: impl FnOnce(&mut SettingsState),
        name: &str,
    ) {
        let mut state = state_of(THREE_ACCOUNTS);
        state.selected_account = Some(selected.to_owned());
        prepare(&mut state);
        shot_with(&state, &[], facts, false, name);
    }

    #[test]
    fn a_gmail_mailbox_reads_labels_and_counts_a_mail_once() {
        table_shot(
            "name.privat@gmail.com",
            three_account_facts(),
            |_| {},
            "settings-accounts-gmail-labels",
        );
    }

    #[test]
    fn a_refused_password_is_put_right_in_the_details() {
        table_shot(
            "rechnungen@firma.example",
            three_account_facts(),
            |state| {
                let account = crate::accounts::saved_accounts(state)
                    .into_iter()
                    .find(|account| account.id == "rechnungen@firma.example")
                    .unwrap();
                let mut card = AccountCard::editing(&account);
                card.inline = true;
                card.set_field(AccountField::Password, "abcdefghijklmnop".to_owned());
                state.account = Some(card);
            },
            "settings-accounts-trouble-repair",
        );
    }

    #[test]
    fn an_expired_outlook_sign_in_offers_to_sign_in_again() {
        let mut facts = three_account_facts();
        facts.mail.accounts[0].sync = MailSyncState::Failed(MailError::LoginExpired);
        table_shot(
            "privat@outlook.de",
            facts,
            |_| {},
            "settings-accounts-trouble-expired",
        );
    }

    #[test]
    fn hermes_off_leaves_the_learning_box_empty() {
        let mut facts = three_account_facts();
        facts.mail.accounts[1].learning = MailLearning::HermesOff;
        table_shot(
            "name.privat@gmail.com",
            facts,
            |_| {},
            "settings-accounts-learn-hermes-off",
        );
    }

    #[test]
    fn a_missing_model_leaves_the_learning_box_empty() {
        let mut facts = three_account_facts();
        facts.mail.accounts[1].learning = MailLearning::ModelMissing;
        table_shot(
            "name.privat@gmail.com",
            facts,
            |_| {},
            "settings-accounts-learn-model-missing",
        );
    }

    #[test]
    fn learning_on_an_own_server_names_it() {
        let mut facts = three_account_facts();
        facts.mail.accounts[1].learning = MailLearning::Running {
            since: "02.10.".to_owned(),
            proposals: 17,
            taken: 9,
            with_ok: 6,
            automatic: 3,
            new: 4,
            server: Some("ki.heimnetz.example".to_owned()),
        };
        table_shot(
            "name.privat@gmail.com",
            facts,
            |_| {},
            "settings-accounts-learn-running",
        );
    }

    #[test]
    fn removing_a_mailbox_says_what_goes_with_it() {
        let mut facts = three_account_facts();
        facts.mail.accounts[2].rules = 3;
        facts.mail.accounts[2].filed_files = 12;
        let mut state = state_of(THREE_ACCOUNTS);
        state.ask(Asking::RemoveAccount("rechnungen@firma.example".to_owned()));
        shot_with(&state, &[], facts, true, "settings-accounts-remove");
    }

    #[test]
    fn the_question_before_a_model_goes_names_its_file_and_folder() {
        let mut state = state_of("");
        state.ask(Asking::RemoveModel {
            kind: ModelKind::Ai,
            folder: Some("/home/test/models".into()),
        });
        shot(&state, &[], true, "settings-question-remove-model");
    }

    #[test]
    fn the_question_before_the_own_colors_go_counts_them() {
        let mut state = state_of("[theme]\ntext = \"#ffffff\"\nerror = \"#ff0000\"\n");
        state.ask(Asking::ResetColors);
        shot(&state, &[], true, "settings-question-reset-colors");
    }

    #[test]
    fn a_rejected_password_shows_in_the_dialog() {
        let mut card = checked_gmail_card();
        card.error = Some(MailError::PasswordRejected(Detail::default()));
        let mut state = state_of("");
        state.account = Some(card);
        shot(&state, &[], true, "settings-accounts-error");
    }
}

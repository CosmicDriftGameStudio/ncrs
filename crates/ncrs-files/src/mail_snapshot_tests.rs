//! The mailboxes in the drive menu.

use ncrs_ui_kit::snapshot_support::ReferenceSnapshot as _;
use std::path::PathBuf;

use iced::Size;
use iced_test::Simulator;
use ncrs_core::PanelSide;
use ncrs_fs::Volume;
use ncrs_i18n::Language;
use ncrs_ui_kit::palette::ThemePreset;

use crate::volumes_view::{self, MailboxKind, MailboxRow, MailboxState, MenuMessages, MenuRows};

fn settings() -> iced::Settings {
    iced::Settings {
        default_font: ncrs_ui_kit::APP_FONT,
        ..iced::Settings::default()
    }
}

#[test]
fn the_drive_menu_lists_the_mailboxes() {
    let palette = ThemePreset::Dracula.palette();
    let volumes = [Volume {
        name: "Macintosh HD".into(),
        path: PathBuf::from("/"),
        unmounted: None,
    }];
    let mailboxes = [
        MailboxRow {
            kind: MailboxKind::AllInboxes { accounts: 3 },
            account: String::new(),
            folder: String::new(),
            name: String::new(),
            address: String::new(),
            state: MailboxState::New(23),
        },
        MailboxRow {
            kind: MailboxKind::Folder,
            account: "privat".into(),
            folder: "INBOX".into(),
            name: "Privat".into(),
            address: "privat@outlook.test".into(),
            state: MailboxState::New(14),
        },
        MailboxRow {
            kind: MailboxKind::Folder,
            account: "gmail".into(),
            folder: "Rechnungen".into(),
            name: "Gmail › Rechnungen".into(),
            address: "name@gmail.test".into(),
            state: MailboxState::New(6),
        },
        MailboxRow {
            kind: MailboxKind::Folder,
            account: "firma".into(),
            folder: "INBOX".into(),
            name: "Firma".into(),
            address: "rechnungen@firma.test".into(),
            state: MailboxState::Trouble("Passwort abgelehnt".into()),
        },
    ];
    let window = Size::new(900.0, 600.0);
    let mut simulator = Simulator::with_size(
        settings(),
        window,
        volumes_view::view(
            PanelSide::Left,
            MenuRows {
                volumes: &volumes,
                favourites: &[],
                mailboxes: &mailboxes,
                servers: &[],
                trash: None,
                home: std::path::Path::new(""),
            },
            1,
            window,
            Language::German,
            &palette,
            MenuMessages {
                on_click: Box::new(|_| ()),
                on_close: (),
            },
        ),
    );
    let matches = simulator
        .snapshot(&iced::Theme::Dark)
        .unwrap()
        .matches_reference_image("tests/snapshots/files-drive-menu-mailboxes.png")
        .unwrap();
    assert!(matches, "the drive menu differs from its image");
}

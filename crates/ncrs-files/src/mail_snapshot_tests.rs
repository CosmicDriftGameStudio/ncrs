//! The footer line for a file that came from a mail, and the mailboxes in the
//! drive menu.

use ncrs_ui_kit::snapshot_support::ReferenceSnapshot as _;
use std::ffi::OsString;
use std::path::PathBuf;

use iced::Size;
use iced_test::Simulator;
use ncrs_core::tags::ShownTags;
use ncrs_core::{EntryDetails, FileEntry, PanelSide};
use ncrs_fs::Volume;
use ncrs_i18n::Language;
use ncrs_ui_kit::file_row::{HermesCell, HermesContent};
use ncrs_ui_kit::hermes_state::HermesFileState;
use ncrs_ui_kit::palette::ThemePreset;

use crate::ctx::{ColumnSettings, ViewCtx};
use crate::mail_origin::{MailOrigin, MailReceived};
use crate::panel::PanelState;
use crate::view::view;
use crate::volumes_view::{self, MailboxKind, MailboxRow, MailboxState, MenuMessages, MenuRows};

fn settings() -> iced::Settings {
    iced::Settings {
        default_font: ncrs_ui_kit::APP_FONT,
        ..iced::Settings::default()
    }
}

#[test]
fn the_footer_names_the_mail_a_file_came_from() {
    let palette = ThemePreset::Dracula.palette();
    let mut state = PanelState::new(PathBuf::from("/work"));
    state.entries = vec![FileEntry {
        name: OsString::from("2026-11-27 Stadtwerke Nord Abschlag Dezember.pdf"),
        path: PathBuf::from("/work/2026-11-27 Stadtwerke Nord Abschlag Dezember.pdf"),
        is_dir: false,
        is_symlink: false,
        is_parent: false,
        size: 184_000,
        modified: None,
        folder_size: None,
        details: EntryDetails::default(),
    }];
    let noted = std::collections::HashSet::new();
    let origin = MailOrigin {
        received: Some(MailReceived {
            sender: "Stadtwerke Nord".into(),
            date: "2026-11-27".into(),
        }),
        sent: None,
        filed: None,
    };
    let mut simulator = Simulator::with_size(
        settings(),
        Size::new(720.0, 140.0),
        view(
            &state,
            ViewCtx {
                side: PanelSide::Left,
                lang: Language::English,
                palette,
                is_active: true,
                visible_rows: 3,
                compare_marks: None,
                hermes_cell: Some(Box::new(move |_| {
                    HermesCell::new(
                        HermesContent::File(HermesFileState::Filed),
                        None,
                        Language::English,
                        &palette,
                        0.0,
                        ShownTags::default(),
                        720.0,
                    )
                    .with_mail_mark("Came or went by mail".to_owned())
                })),
                columns: ColumnSettings::STANDARD,
                special_folders: &[],
                noted: &noted,
                header_drag: None,
                size_run: None,
                mail_origin: Some(&origin),
            },
        ),
    );
    let matches = simulator
        .snapshot(&iced::Theme::Dark)
        .unwrap()
        .matches_reference_image("tests/snapshots/files-mail-footer.png")
        .unwrap();
    assert!(matches, "the footer differs from its image");
}

#[test]
fn the_drive_menu_lists_the_mailboxes() {
    let palette = ThemePreset::Dracula.palette();
    let volumes = [Volume {
        name: "Macintosh HD".into(),
        path: PathBuf::from("/"),
    }];
    let mailboxes = [
        MailboxRow {
            kind: MailboxKind::AllInboxes { accounts: 2 },
            account: String::new(),
            folder: String::new(),
            name: String::new(),
            address: String::new(),
            state: MailboxState::New(4),
        },
        MailboxRow {
            kind: MailboxKind::Folder,
            account: "privat".into(),
            folder: "INBOX".into(),
            name: "Privat".into(),
            address: "privat@outlook.test".into(),
            state: MailboxState::New(4),
        },
        MailboxRow {
            kind: MailboxKind::Folder,
            account: "gmail".into(),
            folder: "Rechnungen".into(),
            name: "Gmail › Rechnungen".into(),
            address: "name@gmail.test".into(),
            state: MailboxState::Trouble("Passwort abgelehnt".into()),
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
            },
            1,
            window,
            Language::English,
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

//! The board "From the file to the mail and back", rendered at the board's size: two panels with
//! the Hermes column and the footers, the context menu with the Hermes submenu, and the boxes
//! that answer "Show the mail" when the mail cannot just be opened.

use std::collections::HashSet;
use std::ffi::OsString;
use std::path::PathBuf;
use std::time::SystemTime;

use iced::widget::{column, row, stack};
use iced::{Element, Point, Size};
use iced_test::Simulator;
use ncrs_core::tags::ShownTags;
use ncrs_core::{EntryDetails, FileEntry, PanelSide};
use ncrs_i18n::Language;
use ncrs_ui_kit::file_row::{HermesCell, HermesContent};
use ncrs_ui_kit::hermes_state::HermesFileState;
use ncrs_ui_kit::palette::{Palette, ThemePreset};
use ncrs_ui_kit::snapshot_support::ReferenceSnapshot as _;

use crate::context_menu::{ContextAction, ContextMenu, HermesAction, HermesMenu, SubmenuKind};
use crate::context_menu_view::{self, EntryKeys};
use crate::ctx::{ColumnSettings, ViewCtx};
use crate::mail_box::{
    mail_box_view, MailBlock, MailBox, MailBoxMessage, MailDirection, MailTrace,
};
use crate::mail_origin::tests::{local, today};
use crate::mail_origin::{MailFiled, MailOrigin, MailReceived, MailSent};
use crate::message::PanelMessage;
use crate::panel::PanelState;
use crate::view::view;

const WINDOW: Size = Size::new(1740.0, 1000.0);
const FILES_ROWS: usize = 44;

fn settings() -> iced::Settings {
    iced::Settings {
        default_font: ncrs_ui_kit::APP_FONT,
        ..iced::Settings::default()
    }
}

fn entry(folder: &str, name: &str, kilobytes: u64, modified: Option<SystemTime>) -> FileEntry {
    FileEntry {
        name: OsString::from(name),
        path: PathBuf::from(folder).join(name),
        is_dir: false,
        is_symlink: false,
        is_parent: false,
        size: kilobytes * 1000,
        modified,
        folder_size: None,
        details: EntryDetails::default(),
    }
}

fn parent_row(folder: &str) -> FileEntry {
    FileEntry {
        name: OsString::from(".."),
        path: PathBuf::from(folder),
        is_dir: true,
        is_symlink: false,
        is_parent: true,
        size: 0,
        modified: None,
        folder_size: None,
        details: EntryDetails::default(),
    }
}

const LEFT_FOLDER: &str = "/Users/anna/Documents/Rechnungen/2026";
const RIGHT_FOLDER: &str = "/Users/anna/Documents/Kontoauszüge/2026";

/// 46 invoices, the newest first, as the board lists them.
fn invoices() -> PanelState {
    const KINDS: [&str; 4] = [
        "Stadtwerke Nord Abschlag",
        "Telekom Rechnung",
        "Vodafone Mobilfunkrechnung",
        "Hetzner Rechnung",
    ];
    const MONTHS: [&str; 12] = [
        "Januar",
        "Februar",
        "März",
        "April",
        "Mai",
        "Juni",
        "Juli",
        "August",
        "September",
        "Oktober",
        "November",
        "Dezember",
    ];
    let mut state = PanelState::new(PathBuf::from(LEFT_FOLDER));
    let mut entries = vec![parent_row(LEFT_FOLDER)];
    entries.push(entry(
        LEFT_FOLDER,
        "2026-11-27 Stadtwerke Nord Abschlag Dezember.pdf",
        184,
        local(11, 27, 14, 2),
    ));
    const FILLER_COUNT: u32 = 45;
    for index in 0..FILLER_COUNT {
        let month = 11 - index.div_euclid(4) % 11;
        let day = 26 - (index % 4) * 5;
        let name = format!(
            "2026-{month:02}-{day:02} {} {}.pdf",
            KINDS[index as usize % KINDS.len()],
            MONTHS[(month as usize - 1) % 12]
        );
        entries.push(entry(
            LEFT_FOLDER,
            &name,
            60 + (u64::from(index) * 37) % 150,
            local(month, day, 8, 10),
        ));
    }
    state.entries = entries;
    state.selected = 1;
    state
}

/// The 11 statements of the right panel.
fn statements() -> PanelState {
    const MONTHS: [(&str, u32); 11] = [
        ("November", 11),
        ("Oktober", 10),
        ("September", 9),
        ("August", 8),
        ("Juli", 7),
        ("Juni", 6),
        ("Mai", 5),
        ("April", 4),
        ("März", 3),
        ("Februar", 2),
        ("Januar", 1),
    ];
    let mut state = PanelState::new(PathBuf::from(RIGHT_FOLDER));
    let mut entries = vec![parent_row(RIGHT_FOLDER)];
    for (name, month) in MONTHS {
        entries.push(entry(
            RIGHT_FOLDER,
            &format!("2026-{month:02}-22 Sparkasse Kontoauszug {name}.pdf"),
            395 + u64::from(month) % 7,
            local(month, 22, 7, 2),
        ));
    }
    state.entries = entries;
    state.selected = 1;
    state
}

fn left_origin() -> MailOrigin {
    MailOrigin {
        received: Some(MailReceived {
            sender: "Stadtwerke Nord".into(),
            at: local(11, 27, 14, 1),
        }),
        sent: None,
        filed: Some(MailFiled {
            at: local(11, 27, 14, 2),
            rule: Some("Stadtwerke Nord".into()),
            automatic: Some(true),
        }),
    }
}

fn right_origin() -> MailOrigin {
    MailOrigin {
        received: Some(MailReceived {
            sender: "Sparkasse".into(),
            at: local(11, 22, 7, 3),
        }),
        sent: Some(MailSent {
            recipient: "Steuerbüro Lange".into(),
            account: Some("Privat".into()),
            at: local(11, 27, 14, 20),
        }),
        filed: Some(MailFiled {
            at: None,
            rule: None,
            automatic: None,
        }),
    }
}

fn panel<'a>(
    state: &'a PanelState,
    side: PanelSide,
    origin: &'a MailOrigin,
    noted: &'a HashSet<PathBuf>,
    palette: Palette,
) -> Element<'a, PanelMessage> {
    view(
        state,
        ViewCtx {
            side,
            lang: Language::German,
            palette,
            is_active: side == PanelSide::Left,
            visible_rows: FILES_ROWS,
            compare_marks: None,
            hermes_cell: Some(Box::new(move |entry| {
                let content = if entry.is_parent {
                    HermesContent::None
                } else {
                    HermesContent::File(HermesFileState::Filed)
                };
                let cell = HermesCell::new(
                    content,
                    None,
                    Language::German,
                    &palette,
                    0.0,
                    ShownTags::default(),
                    WINDOW.width / 2.0,
                );
                if entry.is_parent {
                    cell
                } else {
                    cell.with_mail_mark("Kam per Mail".to_owned())
                }
            })),
            columns: ColumnSettings::STANDARD,
            special_folders: &[],
            noted,
            header_drag: None,
            size_run: None,
            mail_origin: Some(origin),
            today: today(),
        },
    )
}

fn two_panels<'a>(
    left: &'a PanelState,
    right: &'a PanelState,
    left_origin: &'a MailOrigin,
    right_origin: &'a MailOrigin,
    noted: &'a HashSet<PathBuf>,
    palette: Palette,
) -> Element<'a, PanelMessage> {
    row![
        panel(left, PanelSide::Left, left_origin, noted, palette),
        panel(right, PanelSide::Right, right_origin, noted, palette),
    ]
    .into()
}

fn matches_image(element: Element<'_, ()>, size: Size, image: &str) {
    let mut simulator = Simulator::with_size(settings(), size, element);
    let matches = simulator
        .snapshot(&iced::Theme::Dark)
        .unwrap()
        .matches_reference_image(image)
        .unwrap();
    assert!(matches, "{image} differs from its reference");
}

#[test]
fn the_panels_show_the_state_first_and_the_counts_at_the_right() {
    let palette = ThemePreset::Dracula.palette();
    let (left, right) = (invoices(), statements());
    let (left_origin, right_origin) = (left_origin(), right_origin());
    let noted = HashSet::new();
    matches_image(
        two_panels(&left, &right, &left_origin, &right_origin, &noted, palette).map(|_| ()),
        WINDOW,
        "tests/snapshots/files-mail-footer.png",
    );
}

fn menu_keys(action: ContextAction) -> Option<String> {
    let key = match action {
        ContextAction::Open => "⏎",
        ContextAction::View => "F3",
        ContextAction::Edit => "F4",
        ContextAction::OpenTerminal => "⌘⌥T",
        ContextAction::SendByMail => "⌘⇧M",
        ContextAction::Copy => "F5",
        ContextAction::Move => "F6",
        ContextAction::Rename => "⇧F6",
        ContextAction::NewFolder => "F7",
        ContextAction::CopyPath => "⌘⌥C",
        ContextAction::CopyName => "⌘⌃C",
        ContextAction::NoteOnFile => "⌘⇧N",
        ContextAction::Trash => "F8",
        ContextAction::DeletePermanently => "⇧F8",
        _ => return None,
    };
    Some(key.to_owned())
}

fn hermes_keys(action: HermesAction) -> Option<String> {
    (action == HermesAction::ProcessAgain).then(|| "⌘⇧H".to_owned())
}

#[test]
fn the_menu_of_a_file_offers_its_mail_and_the_hermes_submenu() {
    let palette = ThemePreset::Dracula.palette();
    let (left, right) = (invoices(), statements());
    let (left_origin, right_origin) = (left_origin(), right_origin());
    let noted = HashSet::new();
    let hermes_enabled = |action: HermesAction| {
        matches!(
            action,
            HermesAction::FileOnce | HermesAction::ProcessAgain | HermesAction::Exclude
        )
    };
    let mut menu = ContextMenu::with_favourite(
        Point::new(240.0, 132.0),
        WINDOW,
        |action| {
            action != ContextAction::ComputeFolderSizes
                && !matches!(
                    action,
                    ContextAction::ShowPackageContents
                        | ContextAction::ExtractHere
                        | ContextAction::GitHistory
                        | ContextAction::GitBlame
                )
        },
        Some(HermesMenu {
            excluded: false,
            is_source: false,
            is_target: false,
            is_enabled: &hermes_enabled,
            unavailable: &|_| None,
        }),
        None,
    );
    menu.select_submenu(SubmenuKind::Hermes);
    assert!(menu.open_submenu());
    let keys = EntryKeys {
        context: &menu_keys,
        hermes: &hermes_keys,
    };
    let scene: Element<'_, ()> = stack![
        two_panels(&left, &right, &left_origin, &right_origin, &noted, palette).map(|_| ()),
        context_menu_view::view(&menu, Language::German, &keys, &palette).map(|_| ()),
    ]
    .into();
    matches_image(scene, WINDOW, "tests/snapshots/files-mail-menu.png");
}

fn trace(
    mail: Option<i64>,
    direction: MailDirection,
    at: Option<SystemTime>,
    account: &str,
    folder: &str,
) -> MailTrace {
    MailTrace {
        mail,
        direction,
        at,
        account: account.into(),
        folder: folder.into(),
    }
}

fn came(sender: &str) -> MailDirection {
    MailDirection::Came {
        sender: sender.into(),
    }
}

fn the_six_boxes() -> Vec<MailBox> {
    let steuerbuero = || MailDirection::Went {
        recipient: "Steuerbüro Lange".into(),
    };
    vec![
        MailBox::Blocked {
            name: "2026-10-26 Telekom Rechnung Oktober.pdf".into(),
            trace: trace(
                Some(1),
                came("Telekom"),
                local(10, 26, 9, 0),
                "Privat",
                "Papierkorb",
            ),
            block: MailBlock::Trash,
            also: None,
        },
        MailBox::Blocked {
            name: "2026-09-14 Elternbrief Klassenfahrt.pdf".into(),
            trace: trace(
                Some(2),
                came("Grundschule Am Park"),
                local(9, 14, 9, 0),
                "Gmail",
                "Familie",
            ),
            block: MailBlock::UnreadLabel {
                label: "Familie".into(),
            },
            also: None,
        },
        MailBox::Blocked {
            name: "2025-12-04 Stadtwerke Nord Abschlag Dezember.pdf".into(),
            trace: trace(
                Some(3),
                came("Stadtwerke Nord"),
                local(12, 4, 9, 0),
                "Privat",
                "Rechnungen",
            ),
            block: MailBlock::Gone {
                since: chrono_local(2026, 3, 12),
            },
            also: None,
        },
        MailBox::Blocked {
            name: "2026-11-21 Hetzner Rechnung R0023318.pdf".into(),
            trace: trace(
                Some(4),
                came("Hetzner"),
                local(11, 21, 9, 0),
                "Firma",
                "INBOX",
            ),
            block: MailBlock::Unreachable {
                reason: Some("Passwort abgelehnt".into()),
                as_of: local(11, 29, 13, 58),
            },
            also: Some(Box::new(trace(
                Some(5),
                steuerbuero(),
                local(11, 27, 14, 20),
                "Privat",
                "Gesendet",
            ))),
        },
        MailBox::NoMail {
            name: "2026-11-08 Scan Handwerker Schulz.pdf".into(),
        },
        MailBox::Choose {
            name: "2026-11-22 Sparkasse Kontoauszug November.pdf".into(),
            entries: vec![
                trace(
                    Some(6),
                    came("Sparkasse"),
                    local(11, 22, 7, 3),
                    "Privat",
                    "Posteingang",
                ),
                trace(
                    Some(7),
                    steuerbuero(),
                    local(11, 27, 14, 20),
                    "Privat",
                    "Gesendet",
                ),
            ],
            selected: 0,
        },
    ]
}

fn chrono_local(year: i32, month: u32, day: u32) -> Option<SystemTime> {
    use chrono::TimeZone as _;
    chrono::Local
        .with_ymd_and_hms(year, month, day, 9, 0, 0)
        .single()
        .map(SystemTime::from)
}

#[test]
fn the_boxes_for_a_mail_that_cannot_be_opened_say_why_and_offer_a_step() {
    let palette = ThemePreset::Dracula.palette();
    let boxes = the_six_boxes();
    let shown: Vec<Element<'_, ()>> = boxes
        .iter()
        .map(|open| {
            mail_box_view(
                open,
                Some("⌘⇧M".to_owned()),
                today(),
                Language::German,
                &palette,
            )
            .map(|_| ())
        })
        .collect();
    let mut cells = shown.into_iter();
    let mut grid = column![].spacing(8.0);
    while let (Some(first), Some(second)) = (cells.next(), cells.next()) {
        grid = grid.push(row![first, second].spacing(8.0));
    }
    matches_image(
        grid.into(),
        Size::new(1700.0, 520.0),
        "tests/snapshots/files-mail-boxes.png",
    );
}

mod handlers {
    use super::*;
    use crate::action::Action;
    use crate::mail_box::MailStep;
    use crate::state::Panels;

    fn panels_with(open: MailBox) -> Panels {
        let mut panels = Panels::new(
            PanelState::new(PathBuf::from("/data")),
            PanelState::new(PathBuf::from("/other")),
            PanelSide::Left,
        );
        panels.show_mail_box(open);
        panels
    }

    fn step_of(open: MailBox, step: MailStep) -> (Vec<Action>, bool) {
        let mut panels = panels_with(open);
        let actions = panels.update_mail_box(MailBoxMessage::Step(step));
        (actions, panels.mail_box().is_none())
    }

    #[test]
    fn the_steps_ask_the_app_for_what_their_words_say() {
        let boxes = the_six_boxes();
        let (read, closed) = step_of(boxes[0].clone(), MailStep::ReadStoredText);
        assert_eq!(read, vec![Action::ShowStoredMail(1)]);
        assert!(closed);
        assert_eq!(
            step_of(boxes[1].clone(), MailStep::ReadLabels).0,
            vec![Action::OpenMailLabels("Gmail".into())]
        );
        assert_eq!(
            step_of(boxes[2].clone(), MailStep::RemoveFromIndex).0,
            vec![Action::RemoveGoneMail(3)]
        );
        assert_eq!(
            step_of(boxes[3].clone(), MailStep::OpenAccounts).0,
            vec![Action::OpenMailAccounts]
        );
    }

    #[test]
    fn the_box_for_a_file_without_a_mail_offers_to_send_it() {
        let mut panels = panels_with(the_six_boxes().remove(4));
        assert_eq!(
            panels.update_mail_box(MailBoxMessage::SendByMail),
            vec![Action::SendByMail]
        );
        assert!(panels.mail_box().is_none());
    }

    #[test]
    fn the_list_of_two_mails_opens_the_highlighted_one_and_goes_round() {
        let mut panels = panels_with(the_six_boxes().remove(5));
        assert!(panels.update_mail_box(MailBoxMessage::Move(1)).is_empty());
        assert!(panels.mail_box().is_some());
        assert_eq!(
            panels.update_mail_box(MailBoxMessage::Confirm),
            vec![Action::ShowStoredMail(7)]
        );

        let mut second = panels_with(the_six_boxes().remove(5));
        assert!(second.update_mail_box(MailBoxMessage::Move(-1)).is_empty());
        assert_eq!(
            second.update_mail_box(MailBoxMessage::Confirm),
            vec![Action::ShowStoredMail(7)]
        );
    }

    #[test]
    fn a_click_on_an_entry_opens_that_mail_and_escape_asks_for_nothing() {
        let mut panels = panels_with(the_six_boxes().remove(5));
        assert_eq!(
            panels.update_mail_box(MailBoxMessage::Pick(1)),
            vec![Action::ShowStoredMail(7)]
        );
        let mut second = panels_with(the_six_boxes().remove(5));
        assert!(second.update_mail_box(MailBoxMessage::Close).is_empty());
        assert!(second.mail_box().is_none());
    }

    #[test]
    fn a_step_of_another_box_does_nothing_but_close() {
        let mut panels = panels_with(the_six_boxes().remove(4));
        assert!(panels
            .update_mail_box(MailBoxMessage::Step(MailStep::ReadLabels))
            .is_empty());
    }
}

//! The app window in the state the mail boards "From the file to the mail and back" and its
//! neighbours draw: the data of the board, the language German, the Cosmic palette.

use std::path::PathBuf;
use std::time::SystemTime;

use chrono::TimeZone as _;
use ncrs_files::{MailFiled, MailOrigin, MailReceived, MailSent, MenuMessage};
use ncrs_filing::column_reading::DirectoryStates;
use ncrs_index::{DocumentStatus, FileTags, PathState};
use ncrs_ui_kit::snapshot_support::ReferenceSnapshot as _;

use crate::app::*;
use crate::hermes_column::{ColumnReading, ColumnStage};

pub(in crate::app) const BOARD_WINDOW: iced::Size = iced::Size::new(1740.0, 1130.0);
pub(in crate::app) const LEFT_FOLDER: &str = "/home/test/Documents/Rechnungen/2026";
pub(in crate::app) const RIGHT_FOLDER: &str = "/home/test/Documents/Kontoauszüge/2026";

pub(in crate::app) fn matches_board_snapshot(app: &App, name: &str) {
    let matches = iced_test::Simulator::with_size(
        iced::Settings {
            default_font: ncrs_ui_kit::APP_FONT,
            ..iced::Settings::default()
        },
        BOARD_WINDOW,
        app.view(),
    )
    .snapshot(&iced::Theme::Dark)
    .unwrap()
    .matches_reference_image(format!("tests/snapshots/{name}.png"))
    .expect("snapshot comparison");
    assert!(
        matches,
        "the view does not match tests/snapshots/{name}.png"
    );
}

/// A moment of 2026 in the local time zone, so the text does not depend on where the test runs.
pub(in crate::app) fn local(month: u32, day: u32, hour: u32, minute: u32) -> Option<SystemTime> {
    chrono::Local
        .with_ymd_and_hms(2026, month, day, hour, minute, 0)
        .single()
        .map(SystemTime::from)
}

fn entry(folder: &str, name: &str, kilobytes: u64, modified: Option<SystemTime>) -> fs::FileEntry {
    fs::FileEntry {
        name: name.into(),
        path: PathBuf::from(folder).join(name),
        is_dir: false,
        is_symlink: false,
        is_parent: false,
        size: kilobytes * 1000,
        modified,
        folder_size: None,
        details: Default::default(),
    }
}

fn parent_row(folder: &str) -> fs::FileEntry {
    fs::FileEntry {
        is_dir: true,
        is_parent: true,
        size: 0,
        ..entry(folder, "..", 0, None)
    }
}

/// A row of the board: name, kilobytes, day, month, hour, minute.
type Row = (String, u64, u32, u32, u32, u32);

fn row(name: &str, kilobytes: u64, day: u32, month: u32, hour: u32, minute: u32) -> Row {
    (name.to_owned(), kilobytes, day, month, hour, minute)
}

fn entries_of(folder: &str, rows: Vec<Row>) -> Vec<fs::FileEntry> {
    std::iter::once(parent_row(folder))
        .chain(
            rows.into_iter()
                .map(|(name, kilobytes, day, month, hour, minute)| {
                    entry(folder, &name, kilobytes, local(month, day, hour, minute))
                }),
        )
        .collect()
}

/// The 46 invoices of the left panel as the board lists them.
fn invoices() -> Vec<fs::FileEntry> {
    let mut rows = vec![
        row(
            "2026-11-27 Stadtwerke Nord Abschlag Dezember.pdf",
            184,
            27,
            11,
            14,
            2,
        ),
        row(
            "2026-11-26 Telekom Rechnung November.pdf",
            212,
            26,
            11,
            9,
            14,
        ),
        row("2026-11-26 Amazon Rechnung 302-5512.pdf", 57, 27, 11, 10, 5),
        row("2026-11-24 GitHub Receipt November.pdf", 38, 25, 11, 18, 40),
        row("2026-11-21 IKEA Rechnung.pdf", 96, 21, 11, 18, 40),
        row("2026-11-21 Hetzner Rechnung R0023318.pdf", 61, 21, 11, 8, 3),
        row("2026-11-20 ADAC Beitrag 2027.pdf", 118, 20, 11, 10, 27),
        row(
            "2026-11-12 Amazon Rechnung 304-7781142.pdf",
            54,
            12,
            11,
            21,
            5,
        ),
        row(
            "2026-11-04 Stadtwerke Nord Abschlag November.pdf",
            183,
            4,
            11,
            7,
            11,
        ),
        row("2026-11-03 Apple Rechnung MK2P4.pdf", 41, 3, 11, 7, 50),
    ];
    const MONTHS: [(u32, &str); 9] = [
        (10, "Oktober"),
        (9, "September"),
        (8, "August"),
        (7, "Juli"),
        (6, "Juni"),
        (5, "Mai"),
        (4, "April"),
        (3, "März"),
        (2, "Februar"),
    ];
    const HETZNER: [&str; 9] = [
        "R0022871", "R0022410", "R0021968", "R0021502", "R0021047", "R0020599", "R0020133",
        "R0019681", "R0019240",
    ];
    const STADTWERKE_DAY: [u32; 9] = [2, 3, 4, 2, 3, 4, 2, 3, 4];
    for (at, (month, name)) in MONTHS.iter().enumerate() {
        let at32 = at as u32;
        rows.push(row(
            &format!("2026-{month:02}-26 Telekom Rechnung {name}.pdf"),
            205 + u64::from(at32 % 7),
            26,
            *month,
            9,
            10 + at32 % 8,
        ));
        rows.push(row(
            &format!("2026-{month:02}-25 Vodafone Mobilfunkrechnung {name}.pdf"),
            141 + u64::from(at32 % 6),
            25,
            *month,
            6,
            30 + at32 % 9,
        ));
        rows.push(row(
            &format!("2026-{month:02}-21 Hetzner Rechnung {}.pdf", HETZNER[at]),
            58 + u64::from(at32 % 5),
            21,
            *month,
            8,
            at32 % 7,
        ));
        let day = STADTWERKE_DAY[at];
        rows.push(row(
            &format!("2026-{month:02}-{day:02} Stadtwerke Nord Abschlag {name}.pdf"),
            181 + u64::from(at32 % 4),
            day,
            *month,
            7,
            10 + at32 % 6,
        ));
    }
    entries_of(LEFT_FOLDER, rows)
}

/// The 11 statements of the right panel as the board lists them.
fn statements() -> Vec<fs::FileEntry> {
    const STATEMENTS: [(&str, u64, u32, u32); 11] = [
        ("November", 402, 11, 3),
        ("Oktober", 398, 10, 1),
        ("September", 395, 9, 2),
        ("August", 401, 8, 0),
        ("Juli", 397, 7, 1),
        ("Juni", 399, 6, 0),
        ("Mai", 396, 5, 2),
        ("April", 400, 4, 1),
        ("März", 394, 3, 3),
        ("Februar", 393, 2, 0),
        ("Januar", 398, 1, 2),
    ];
    entries_of(
        RIGHT_FOLDER,
        STATEMENTS
            .iter()
            .map(|(name, kilobytes, month, minute)| {
                row(
                    &format!("2026-{month:02}-22 Sparkasse Kontoauszug {name}.pdf"),
                    *kilobytes,
                    22,
                    *month,
                    7,
                    *minute,
                )
            })
            .collect(),
    )
}

/// The left folder as the panels of the board show it: every file came as the December invoice.
fn left_origin_of_the_board(_entry: &fs::FileEntry) -> MailOrigin {
    december_invoice_origin()
}

fn december_invoice_origin() -> MailOrigin {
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

/// How a file of the left folder came in a box shot: the December invoice as the board tells it,
/// any other by the sender its name says, filed by that sender's rule when the file was saved.
fn left_origin(entry: &fs::FileEntry) -> MailOrigin {
    let name = entry.name.to_string_lossy();
    if name.contains("2026-11-27 Stadtwerke Nord Abschlag Dezember") {
        return december_invoice_origin();
    }
    if name.contains("Scan Handwerker Schulz") {
        // A scan filed by a rule that neither came nor went by mail: no envelope on its row.
        return MailOrigin {
            received: None,
            sent: None,
            filed: Some(MailFiled {
                at: entry.modified,
                rule: Some("Handwerker".into()),
                automatic: Some(true),
            }),
        };
    }
    let sender = [
        ("Stadtwerke Nord", "Stadtwerke Nord"),
        ("Telekom", "Telekom"),
        ("Vodafone", "Vodafone"),
        ("Hetzner", "Hetzner"),
        ("Amazon", "Amazon"),
        ("GitHub", "GitHub"),
        ("IKEA", "IKEA"),
        ("ADAC", "ADAC"),
        ("Apple", "Apple"),
        ("Elternbrief", "Grundschule Am Park"),
    ]
    .iter()
    .find(|(keyword, _)| name.contains(keyword))
    .map_or("Stadtwerke Nord", |(_, sender)| sender);
    MailOrigin {
        received: Some(MailReceived {
            sender: sender.into(),
            at: entry.modified,
        }),
        sent: None,
        filed: Some(MailFiled {
            at: entry.modified,
            rule: Some(sender.into()),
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

fn filed_states(entries: &[fs::FileEntry]) -> DirectoryStates {
    DirectoryStates::sample(
        entries
            .iter()
            .filter(|entry| !entry.is_parent)
            .map(|entry| PathState {
                path: entry.path.clone(),
                status: DocumentStatus::Filed,
                tags: FileTags::default(),
                review: None,
            })
            .collect(),
        Vec::new(),
    )
}

/// The two folders of the board "From the file to the mail and back", the cursor on the first
/// invoice of the left panel, every file known to the index as filed and as sent or received by mail.
pub(in crate::app) fn file_mail_app() -> App {
    let mut app = App::with_fixed_panels().in_language(Language::German);
    app.home = PathBuf::from("/home/test");
    app.hermes.filing = Some(FilingModule::in_phase_with_locations(Phase::Ready));
    app.panels.left.path = PathBuf::from(LEFT_FOLDER);
    app.panels.right.path = PathBuf::from(RIGHT_FOLDER);
    app.panels.left.entries = invoices();
    app.panels.right.entries = statements();
    app.panels.left.selected = 1;
    app.panels.right.selected = 1;
    app.panels.active = PanelSide::Left;
    app.apply_window_size(BOARD_WINDOW);
    app.visible_rows = 44;
    for (directory, entries) in [
        (LEFT_FOLDER, &app.panels.left.entries),
        (RIGHT_FOLDER, &app.panels.right.entries),
    ] {
        let reading = ColumnReading {
            generation: 0,
            epoch: 0,
            directory: PathBuf::from(directory),
            stage: ColumnStage::Listing,
            states: Some(filed_states(entries)),
            folders: Vec::new(),
        };
        app.hermes.hermes_column.apply(reading);
    }
    let known: Vec<(PathBuf, MailOrigin)> = app
        .panels
        .left
        .entries
        .iter()
        .filter(|entry| !entry.is_parent)
        .map(|entry| (entry.path.clone(), left_origin_of_the_board(entry)))
        .chain(
            app.panels
                .right
                .entries
                .iter()
                .filter(|entry| !entry.is_parent)
                .map(|entry| (entry.path.clone(), right_origin())),
        )
        .collect();
    for (path, origin) in known {
        drop(app.update(Message::Files(MenuMessage::MailOriginFound {
            path,
            origin: Some(origin),
        })));
    }
    know_the_three_accounts(&mut app);
    app
}

/// A pipeline that is on, so "Erneut verarbeiten" has something to hand the file to.
pub(in crate::app) fn a_running_pipeline() -> ncrs_pipeline::Runner {
    ncrs_pipeline::Runner::start(
        ncrs_pipeline::Settings::new(ncrs_pipeline::Load::Gentle, std::num::NonZeroUsize::MIN),
        Vec::new(),
        Vec::new(),
        std::sync::Arc::new(ncrs_pipeline::SystemClock),
    )
}

/// The accounts of the boards, read at 14:19: Firma's password was refused.
fn know_the_three_accounts(app: &mut App) {
    use super::acceptance_a::{self as board, BoardClock};
    let source = board::all_inboxes_board().shared();
    app.wall_clock = std::sync::Arc::new(BoardClock);
    app.mail_accounts = crate::config::from_text(board::THREE_ACCOUNTS)
        .unwrap()
        .mail_accounts;
    app.mail_source = Some(std::sync::Arc::clone(&source));
    app.mail = Some(ncrs_mail_view::State::new(
        ncrs_mail_view::Scope::AllInboxes,
        ncrs_mail_view::Mode::List,
    ));
    drop(app.update_mail(ncrs_mail_view::run_job(
        source.as_ref(),
        ncrs_mail_view::Job::Boxes,
    )));
    app.wall_clock = std::sync::Arc::new(ReadAt1419);
    drop(app.update_mail(ncrs_mail_view::Message::Event(
        ncrs_mail_view::MailEvent::Changed {
            account: board::PRIVAT.to_owned(),
            folder: board::INBOX.to_owned(),
        },
    )));
    app.wall_clock = std::sync::Arc::new(BoardClock);
    app.close_mail();
}

/// The minute before the board's "now": when the mail was last read.
#[derive(Debug)]
struct ReadAt1419;

impl ncrs_pipeline::Clock for ReadAt1419 {
    fn now(&self) -> SystemTime {
        super::acceptance_a::at(0, 14, 19)
    }
}

fn trace(
    mail: i64,
    direction: ncrs_files::MailDirection,
    at: Option<SystemTime>,
    account: &str,
    folder: &str,
) -> ncrs_files::MailTrace {
    ncrs_files::MailTrace {
        mail: Some(mail),
        direction,
        at,
        account: account.into(),
        folder: folder.into(),
    }
}

fn came(sender: &str) -> ncrs_files::MailDirection {
    ncrs_files::MailDirection::Came {
        sender: sender.into(),
    }
}

fn went_to_steuerbuero() -> ncrs_files::MailDirection {
    ncrs_files::MailDirection::Went {
        recipient: "Steuerbüro Lange".into(),
    }
}

/// 09:00 of the day a file name starts with ("2026-11-08 Scan …").
fn name_day(name: &str) -> Option<SystemTime> {
    let mut parts = name.get(..10)?.split('-');
    let year = parts.next()?.parse().ok()?;
    let month = parts.next()?.parse().ok()?;
    let day = parts.next()?.parse().ok()?;
    nine_o_clock(year, month, day)
}

fn nine_o_clock(year: i32, month: u32, day: u32) -> Option<SystemTime> {
    chrono::Local
        .with_ymd_and_hms(year, month, day, 9, 0, 0)
        .single()
        .map(SystemTime::from)
}

/// The six boxes that answer "Mail dazu zeigen" when the mail cannot just be opened.
pub(in crate::app) fn the_six_boxes() -> Vec<(&'static str, ncrs_files::MailBox)> {
    use ncrs_files::{MailBlock, MailBox};
    vec![
        (
            "trash",
            MailBox::Blocked {
                name: "2026-10-26 Telekom Rechnung Oktober.pdf".into(),
                trace: trace(
                    1,
                    came("Telekom"),
                    local(10, 26, 9, 0),
                    "Privat",
                    "Papierkorb",
                ),
                block: MailBlock::Trash,
                also: None,
            },
        ),
        (
            "label",
            MailBox::Blocked {
                name: "2026-09-14 Elternbrief Klassenfahrt.pdf".into(),
                trace: trace(
                    2,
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
        ),
        (
            "gone",
            MailBox::Blocked {
                name: "2025-12-04 Stadtwerke Nord Abschlag Dezember.pdf".into(),
                trace: trace(
                    3,
                    came("Stadtwerke Nord"),
                    nine_o_clock(2025, 12, 4),
                    "Privat",
                    "Rechnungen",
                ),
                block: MailBlock::Gone {
                    since: nine_o_clock(2026, 3, 12),
                },
                also: None,
            },
        ),
        (
            "unreachable",
            MailBox::Blocked {
                name: "2026-11-21 Hetzner Rechnung R0023318.pdf".into(),
                trace: trace(4, came("Hetzner"), local(11, 21, 9, 0), "Firma", "INBOX"),
                block: MailBlock::Unreachable {
                    reason: Some("Passwort abgelehnt".into()),
                    as_of: local(11, 29, 13, 58),
                },
                also: Some(Box::new(trace(
                    5,
                    went_to_steuerbuero(),
                    local(11, 27, 14, 20),
                    "Privat",
                    "Gesendet",
                ))),
            },
        ),
        (
            "no_mail",
            MailBox::NoMail {
                name: "2026-11-08 Scan Handwerker Schulz.pdf".into(),
            },
        ),
        (
            "choose",
            MailBox::Choose {
                name: "2026-11-22 Sparkasse Kontoauszug November.pdf".into(),
                entries: vec![
                    trace(
                        6,
                        came("Sparkasse"),
                        local(11, 22, 7, 3),
                        "Privat",
                        "Posteingang",
                    ),
                    trace(
                        7,
                        went_to_steuerbuero(),
                        local(11, 27, 14, 20),
                        "Privat",
                        "Gesendet",
                    ),
                ],
                selected: 0,
            },
        ),
    ]
}

fn box_file_name(mail_box: &ncrs_files::MailBox) -> &str {
    match mail_box {
        ncrs_files::MailBox::Blocked { name, .. }
        | ncrs_files::MailBox::NoMail { name }
        | ncrs_files::MailBox::Choose { name, .. } => name,
    }
}

/// The box answers "Mail dazu zeigen" of the file under the cursor: the cursor stands on that file
/// in the active panel. A file the board's folders do not list is added to the left panel.
pub(in crate::app) fn show_box_of_file_under_cursor(app: &mut App, mail_box: ncrs_files::MailBox) {
    let name = box_file_name(&mail_box).to_owned();
    let position =
        |entries: &[fs::FileEntry]| entries.iter().position(|entry| entry.name == name.as_str());
    if let Some(at) = position(&app.panels.right.entries) {
        app.panels.active = PanelSide::Right;
        app.panels.right.selected = at;
    } else {
        if position(&app.panels.left.entries).is_none() {
            let at = app
                .panels
                .left
                .entries
                .iter()
                .position(|entry| !entry.is_parent && *entry.name < *name.as_str())
                .unwrap_or(app.panels.left.entries.len());
            app.panels
                .left
                .entries
                .insert(at, entry(LEFT_FOLDER, &name, 100, name_day(&name)));
        }
        show_hermes_column(app, PanelSide::Left, left_origin);
        app.panels.active = PanelSide::Left;
        app.panels.left.selected = position(&app.panels.left.entries).unwrap_or(1);
    }
    let rows = app.visible_rows;
    app.panel_mut(app.panels.active).ensure_visible(rows);
    app.panels.show_mail_box(mail_box);
}

/// The panel of `side` shows the Hermes column: every file filed, and `origin_of` says how it
/// travelled by mail (the envelope).
pub(in crate::app) fn show_hermes_column(
    app: &mut App,
    side: PanelSide,
    origin_of: impl Fn(&fs::FileEntry) -> MailOrigin,
) {
    if !app.hermes.is_active() {
        app.hermes.filing = Some(FilingModule::in_phase_with_locations(Phase::Ready));
    }
    let panel = app.panel(side);
    let entries = panel.entries.clone();
    let reading = ColumnReading {
        generation: 0,
        epoch: 0,
        directory: panel.path.clone(),
        stage: ColumnStage::Listing,
        states: Some(filed_states(&entries)),
        folders: Vec::new(),
    };
    app.hermes.hermes_column.apply(reading);
    for entry in entries.iter().filter(|entry| !entry.is_parent) {
        drop(app.update(Message::Files(MenuMessage::MailOriginFound {
            path: entry.path.clone(),
            origin: Some(origin_of(entry)),
        })));
    }
}

/// A file that came by mail from `sender` and has been sent on to `recipient`, if it has.
pub(in crate::app) fn came_from(sender: &str, went_to: Option<&str>) -> MailOrigin {
    MailOrigin {
        received: Some(MailReceived {
            sender: sender.into(),
            at: local(11, 21, 8, 3),
        }),
        sent: went_to.map(|recipient| MailSent {
            recipient: recipient.into(),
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

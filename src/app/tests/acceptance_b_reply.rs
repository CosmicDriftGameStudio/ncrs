//! The Reply board and the three heads of the Compose board (sending, sent, not sent), the
//! whole window: the answer beside the folder panel, Hermes as a pane next to it.

use std::path::PathBuf;

use crate::app::tests::support::acceptance_a::at;
use crate::app::tests::support::acceptance_b::{
    board_clock, local_time, trouble_source, BoardSource, FixedClock, FIRMA, INBOX,
};
use crate::app::tests::support::acceptance_b_search::board_accounts;
use crate::app::tests::support::shots::{feed, mail_board_app, matches_snapshot};
use crate::app::*;
use ncrs_mail_view::{
    ComposeMessage, ComposePhase, Job, Message as MailMessage, Mode, Scope, SendFailureKind,
    SendResult,
};
use ncrs_ui_kit::page::keys::{PageKey, Step};

const PETERSEN: i64 = 2;
const ATTACHMENT: &str = "2026-11-24 Auftragsbestätigung Wartungsvertrag Petersen.pdf";

fn compose(app: &mut App, message: ComposeMessage) {
    drop(app.update_mail(MailMessage::Compose(message)));
}

fn epoch_seconds(month: u32, day: u32, hour: u32, minute: u32) -> i64 {
    local_time(month, day, hour, minute)
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| i64::try_from(since.as_secs()).unwrap_or(0))
}

/// The mail of Kunde Petersen as the Reply board quotes it.
fn petersen_source() -> BoardSource {
    let mut source = trouble_source();
    let own_folders: Vec<_> = ["Drafts", "Sent"]
        .into_iter()
        .zip(["Entwürfe", "Gesendet"])
        .filter_map(|(folder, label)| {
            let mut found = source
                .boxes
                .iter()
                .find(|mailbox| mailbox.account == FIRMA)?
                .clone();
            found.folder = folder.to_owned();
            found.folder_label = label.to_owned();
            found.is_inbox = false;
            Some(found)
        })
        .collect();
    source.boxes.extend(own_folders);
    source.body_text = "Guten Tag,\nanbei das unterschriebene Angebot zurück, dazu unser Wartungsplan für 2027 und die Liste der Standorte. Bitte bestätigen Sie uns kurz den Starttermin.\nViele Grüße\nJens Petersen · Petersen Technik".to_owned();
    for item in &mut source.items {
        if item.id == ncrs_index::DocumentId::from_number(PETERSEN) {
            item.sent_at = Some(local_time(11, 22, 18, 5));
        }
    }
    source
}

/// ⌘R on the mail of Kunde Petersen, the text of the board written, the contract attached.
fn reply_app(folder: &std::path::Path) -> App {
    let mut app = mail_board_app();
    app.wall_clock = board_clock();
    app.apply_window_size(iced::Size::new(1740.0, 1130.0));
    app.home = folder.to_path_buf();
    app.hermes.filing_config.first_run = false;
    app.mail_source = Some(Arc::new(petersen_source()));
    app.mail = Some(ncrs_mail_view::State::new(
        Scope::Folder {
            account: FIRMA.to_owned(),
            folder: INBOX.to_owned(),
        },
        Mode::List,
    ));
    app.shown_tab = ShownTab::Panels;
    app.mail_side = PanelSide::Left;
    app.panels.active = PanelSide::Left;
    board_accounts(&mut app);
    app.publish_key_state();
    feed(&mut app, Job::Boxes);
    let list = ncrs_mail_view::list_job(app.mail.as_ref().unwrap());
    feed(&mut app, list);
    drop(app.update_mail(MailMessage::key(PageKey::Move(Step::Down))));
    feed(
        &mut app,
        Job::Body(ncrs_index::DocumentId::from_number(PETERSEN)),
    );
    drop(app.update_mail(MailMessage::Reply));
    compose(
        &mut app,
        ComposeMessage::Edited(iced::widget::text_editor::Action::Edit(
            iced::widget::text_editor::Edit::Paste(Arc::new(
                "Guten Tag Herr Petersen,\n\nvielen Dank für das unterschriebene Angebot. Den Start der Wartung bestätigen wir Ihnen gern für Montag, 04.01.2027. Die Auftragsbestätigung liegt bei.\n\nDie Liste der Standorte gehen wir bis Mitte Dezember durch und melden uns, falls etwas fehlt.\n\nViele Grüße\nIhr Wartungsteam".to_owned(),
            )),
        )),
    );
    let documents = folder.join("Documents/Firma/Aufträge/2026");
    std::fs::create_dir_all(&documents).unwrap();
    let path: PathBuf = documents.join(ATTACHMENT);
    std::fs::write(&path, vec![b'x'; 186_000]).unwrap();
    compose(&mut app, ComposeMessage::AttachFiles(vec![path]));
    show_auftraege(&mut app);
    save_draft_at_board_time(&mut app);
    app
}

/// The draft the board shows: put in the folder "Entwürfe" of Firma at 14:16, the window at 14:20.
fn save_draft_at_board_time(app: &mut App) {
    let window_clock = std::sync::Arc::clone(&app.wall_clock);
    app.wall_clock = Arc::new(FixedClock(local_time(11, 27, 14, 16)));
    let (revision, form_id) = {
        let form = app.mail.as_ref().unwrap().compose().unwrap();
        (form.revision, form.form_id)
    };
    compose(
        app,
        ComposeMessage::DraftSaved {
            result: Ok(ncrs_mail::DraftRef {
                folder: "Drafts".to_owned(),
                message_id: "draft@example.test".to_owned(),
            }),
            then_close: false,
            revision,
            form_id,
        },
    );
    app.wall_clock = window_clock;
    app.mail.as_mut().unwrap().synced_at = Some(at(0, 14, 15));
}

/// (name, kilobytes, day, month, hour, minute) of the folder on the right of the board.
const AUFTRAEGE: [(&str, u64, u32, u32, u32, u32); 16] = [
    (
        "2026-11-25 Hansen Bau Angebot Lüftung Halle 3.pdf",
        242,
        25,
        11,
        16,
        8,
    ),
    (ATTACHMENT, 186, 24, 11, 10, 42),
    (
        "2026-11-23 Köhler Logistik Angebot Kältetechnik.pdf",
        311,
        23,
        11,
        9,
        30,
    ),
    (
        "2026-11-19 Petersen Technik Angebot Wartungsvertrag v2.pdf",
        204,
        19,
        11,
        14,
        55,
    ),
    (
        "2026-11-18 Brandt & Söhne Auftragsbestätigung.pdf",
        158,
        18,
        11,
        11,
        12,
    ),
    (
        "2026-11-17 Nordwerk Anfrage Störung Anlage 2.pdf",
        96,
        17,
        11,
        8,
        47,
    ),
    (
        "2026-11-12 Petersen Technik Wartungsvertrag.pdf",
        198,
        12,
        11,
        17,
        20,
    ),
    (
        "2026-11-10 Schulte Immobilien Angebot Heizung.pdf",
        276,
        10,
        11,
        10,
        5,
    ),
    (
        "2026-11-06 Krüger Elektro Rahmenvertrag.pdf",
        412,
        6,
        11,
        15,
        31,
    ),
    (
        "2026-11-04 Albrecht Kliniken Angebot Klimaanlage.pdf",
        355,
        4,
        11,
        9,
        14,
    ),
    (
        "2026-11-02 Wagner Gastro Auftragsbestätigung.pdf",
        142,
        2,
        11,
        12,
        40,
    ),
    (
        "2026-10-29 Becker Druck Angebot Absaugung.pdf",
        229,
        29,
        10,
        16,
        22,
    ),
    (
        "2026-10-27 Vogel Pflege Wartungsplan 2027.xlsx",
        41,
        27,
        10,
        11,
        3,
    ),
    (
        "2026-10-22 Hansen Bau Auftragsbestätigung Halle 2.pdf",
        167,
        22,
        10,
        8,
        58,
    ),
    (
        "2026-10-20 Köhler Logistik Anfrage Kühlhaus.pdf",
        88,
        20,
        10,
        14,
        17,
    ),
    (
        "2026-10-15 Nordwerk Angebot Wartung Anlage 1 und 2.pdf",
        301,
        15,
        10,
        10,
        36,
    ),
];

/// The right panel shows ~/Documents/Firma/Aufträge/2026 with the Petersen confirmation marked.
fn show_auftraege(app: &mut App) {
    let folder = app.home.join("Documents/Firma/Aufträge/2026");
    let panel = app.panel_mut(PanelSide::Right);
    panel.path = folder.clone();
    panel.entries = AUFTRAEGE
        .iter()
        .map(
            |&(name, kilobytes, day, month, hour, minute)| ncrs_fs::FileEntry {
                name: name.into(),
                path: folder.join(name),
                is_dir: false,
                is_symlink: false,
                is_parent: false,
                size: kilobytes * 1000,
                modified: Some(local_time(month, day, hour, minute)),
                folder_size: None,
                details: Default::default(),
            },
        )
        .collect();
    panel.selection.toggle(&folder.join(ATTACHMENT));
    mark_the_orders(app);
}

/// Only the files that came by mail carry the envelope; the offer of Hansen Bau still waits.
const CAME_BY_MAIL: [&str; 3] = [
    "2026-11-17 Nordwerk Anfrage Störung Anlage 2.pdf",
    "2026-11-06 Krüger Elektro Rahmenvertrag.pdf",
    "2026-10-20 Köhler Logistik Anfrage Kühlhaus.pdf",
];
const STILL_WAITING: &str = "2026-11-25 Hansen Bau Angebot Lüftung Halle 3.pdf";

fn mark_the_orders(app: &mut App) {
    use crate::app::tests::support::acceptance_c::{came_from, show_hermes_column};
    use crate::hermes_column::{ColumnReading, ColumnStage};
    use ncrs_files::MenuMessage;
    use ncrs_filing::column_reading::DirectoryStates;
    use ncrs_index::{DocumentStatus, FileTags, PathState};
    show_hermes_column(app, PanelSide::Right, |_| came_from("Petersen", None));
    let panel = app.panel(PanelSide::Right);
    let entries = panel.entries.clone();
    let directory = panel.path.clone();
    let states = entries
        .iter()
        .filter(|entry| !entry.is_parent)
        .map(|entry| PathState {
            path: entry.path.clone(),
            status: if entry.name == STILL_WAITING {
                DocumentStatus::New
            } else {
                DocumentStatus::Filed
            },
            tags: FileTags::default(),
            review: None,
        })
        .collect();
    app.hermes.hermes_column.apply(ColumnReading {
        generation: 1,
        epoch: 0,
        directory,
        stage: ColumnStage::Listing,
        states: Some(DirectoryStates::sample(states, Vec::new())),
        folders: Vec::new(),
    });
    for entry in entries.iter().filter(|entry| {
        !entry.is_parent && !CAME_BY_MAIL.contains(&entry.name.to_string_lossy().as_ref())
    }) {
        drop(app.update(Message::Files(MenuMessage::MailOriginFound {
            path: entry.path.clone(),
            origin: None,
        })));
    }
}

fn failed(app: &mut App) {
    compose(
        app,
        ComposeMessage::SendFinished(SendResult::NotSent {
            failure: SendFailureKind::PasswordRejected,
            draft: Some(ncrs_mail::DraftRef {
                folder: "Drafts".to_owned(),
                message_id: "draft@example.test".to_owned(),
            }),
        }),
    );
}

#[tokio::test]
async fn reply_the_answer_form() {
    let folder = tempfile::tempdir().unwrap();
    let app = reply_app(folder.path());
    matches_snapshot(&app, "acceptance_b_reply_form_de");
}

#[tokio::test]
async fn reply_not_sent_with_the_password_rejected() {
    let folder = tempfile::tempdir().unwrap();
    let mut app = reply_app(folder.path());
    failed(&mut app);
    matches_snapshot(&app, "acceptance_b_reply_not_sent_de");
}

#[tokio::test]
async fn compose_the_head_while_sending() {
    let folder = tempfile::tempdir().unwrap();
    let mut app = super::acceptance_b::compose_app(folder.path());
    compose(&mut app, ComposeMessage::Send);
    compose(
        &mut app,
        ComposeMessage::SendProgress {
            done: 412_000,
            total: 861_000,
        },
    );
    assert!(matches!(
        app.mail.as_ref().unwrap().compose().unwrap().phase,
        ComposePhase::Sending { .. }
    ));
    matches_snapshot(&app, "acceptance_b_compose_sending_de");
}

#[tokio::test]
async fn compose_the_head_when_sent() {
    let folder = tempfile::tempdir().unwrap();
    let mut app = super::acceptance_b::compose_app(folder.path());
    compose(
        &mut app,
        ComposeMessage::SendFinished(SendResult::Sent {
            at: epoch_seconds(11, 27, 14, 20),
            sent_folder: Some("Sent".to_owned()),
        }),
    );
    super::acceptance_b::mark_the_hetzner_invoice(&mut app, Some("Steuerbüro Lange"));
    matches_snapshot(&app, "acceptance_b_compose_sent_de");
}

#[tokio::test]
async fn compose_the_head_when_not_sent() {
    let folder = tempfile::tempdir().unwrap();
    let mut app = super::acceptance_b::compose_app(folder.path());
    compose(
        &mut app,
        ComposeMessage::SendFinished(SendResult::NotSent {
            failure: SendFailureKind::TooLarge,
            draft: Some(ncrs_mail::DraftRef {
                folder: "Drafts".to_owned(),
                message_id: "draft@example.test".to_owned(),
            }),
        }),
    );
    matches_snapshot(&app, "acceptance_b_compose_not_sent_de");
}

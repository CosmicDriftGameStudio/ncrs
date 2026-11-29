//! The board FirstSync: Privat reads its inbox for the first time; the newest mails are in, the
//! older ones come in below.

use std::collections::HashMap;

use ncrs_ui_kit::hermes_state::HermesFileState::{Error, Filed, Reading, Unread};

use super::acceptance_a::{
    at, body, mailbox, row, stadtwerke_attachment, stadtwerke_filing, BoardSource, Row, INBOX,
    PRIVAT,
};
use ncrs_mail_view::{AccountState, MailItem};

fn read(row: Row, recognised: &'static str) -> Row {
    row.says(Filed, "", recognised)
}

fn reading(row: Row, what: &'static str) -> Row {
    row.says(Reading, what, "")
}

fn unread(row: Row) -> Row {
    row.says(Unread, "", "")
}

pub(in crate::app) fn first_sync_board() -> BoardSource {
    let rows: Vec<Row> = vec![
        read(
            row(
                1,
                PRIVAT,
                "Stadtwerke Nord",
                "Ihre Abschlagsrechnung Dezember",
                at(0, 14, 1),
            )
            .new_mail(),
            "Erkannt: Rechnung · 122,00 € · Abbuchung 05.12.",
        ),
        row(
            2,
            PRIVAT,
            "Dr. Albers Praxis",
            "Befund vom 20.11.",
            at(0, 12, 30),
        )
        .new_mail()
        .says(Error, ": Anhang verschlüsselt, nicht lesbar", ""),
        read(
            row(3, PRIVAT, "Allianz", "Ihre Beitragsrechnung", at(0, 11, 20)).new_mail(),
            "Erkannt: Rechnung · 48,90 € · Hausrat",
        ),
        read(
            row(
                4,
                PRIVAT,
                "Finanzamt Hamburg",
                "Bescheid über Einkommensteuer 2025",
                at(0, 8, 15),
            )
            .new_mail(),
            "Erkannt: Steuerbescheid · Erstattung 1.214,00 €",
        ),
        read(
            row(
                5,
                PRIVAT,
                "Telekom",
                "Ihre Rechnung für November",
                at(1, 10, 5),
            ),
            "Erkannt: Rechnung · 64,00 € · Abbuchung 03.12.",
        ),
        read(
            row(
                6,
                PRIVAT,
                "Vodafone",
                "Mobilfunkrechnung 11/2026",
                at(2, 11, 0),
            )
            .new_mail(),
            "Erkannt: Rechnung · 39,99 € · Abbuchung 01.12.",
        ),
        read(
            row(
                7,
                PRIVAT,
                "Dr. Albers Praxis",
                "Terminbestätigung 3.12.",
                at(2, 9, 0),
            )
            .answered()
            .files(0),
            "Erkannt: Termin · 03.12. · 09:30",
        ),
        read(
            row(
                8,
                PRIVAT,
                "Stadt Hamburg",
                "Grundsteuerbescheid 2027",
                at(3, 10, 0),
            ),
            "Erkannt: Bescheid · 386,40 € im Jahr",
        ),
        read(
            row(
                9,
                PRIVAT,
                "HUK-Coburg",
                "Kfz-Versicherung: neue Beiträge",
                at(4, 10, 0),
            ),
            "Erkannt: Beitragsänderung · 61,20 € im Monat ab 01.01.",
        ),
        read(
            row(10, PRIVAT, "Sparkasse", "Kontoauszug November", at(5, 8, 0)),
            "Erkannt: Kontoauszug · November 2026",
        ),
        reading(
            row(11, PRIVAT, "ADAC", "Mitgliedsbeitrag 2027", at(7, 9, 0)).new_mail(),
            ": Text und 1 Anhang",
        ),
        reading(
            row(
                12,
                PRIVAT,
                "Stadtwerke Nord",
                "Zählerstand bitte melden",
                at(8, 9, 0),
            )
            .files(0),
            "",
        ),
        reading(
            row(
                13,
                PRIVAT,
                "Techniker Krankenkasse",
                "Ihre Beitragsbescheinigung",
                at(12, 9, 0),
            ),
            ": Text und 1 Anhang",
        ),
        unread(
            row(
                14,
                PRIVAT,
                "Hausverwaltung Kühn",
                "Einladung Eigentümerversammlung",
                at(14, 9, 0),
            )
            .answered()
            .files(2),
        ),
        unread(row(
            15,
            PRIVAT,
            "Amazon.de",
            "Ihre Rechnung zur Bestellung 302-4418",
            at(15, 9, 0),
        )),
        unread(row(
            16,
            PRIVAT,
            "Stadtwerke Nord",
            "Ihre Abschlagsrechnung November",
            at(23, 9, 0),
        )),
        unread(
            row(
                17,
                PRIVAT,
                "Dr. Albers Praxis",
                "Rezept liegt zur Abholung bereit",
                at(25, 9, 0),
            )
            .files(0),
        ),
        unread(row(
            18,
            PRIVAT,
            "Telekom",
            "Ihre Rechnung für Oktober",
            at(30, 9, 0),
        )),
        unread(row(
            19,
            PRIVAT,
            "Vodafone",
            "Mobilfunkrechnung 10/2026",
            at(33, 9, 0),
        )),
        unread(row(
            20,
            PRIVAT,
            "Sparkasse",
            "Kontoauszug Oktober",
            at(36, 9, 0),
        )),
        unread(row(
            21,
            PRIVAT,
            "Allianz",
            "Hausrat: Beitrag 2027",
            at(38, 9, 0),
        )),
        unread(
            row(
                22,
                PRIVAT,
                "Hausverwaltung Kühn",
                "Wasserschaden Keller: Termin Handwerker",
                at(42, 9, 0),
            )
            .answered()
            .files(3),
        ),
        unread(
            row(
                23,
                PRIVAT,
                "Schornsteinfeger Bezirk 12",
                "Termin Feuerstättenschau",
                at(50, 9, 0),
            )
            .files(0),
        ),
        unread(row(
            24,
            PRIVAT,
            "Stadtwerke Nord",
            "Ihre Abschlagsrechnung Oktober",
            at(54, 9, 0),
        )),
        unread(row(
            25,
            PRIVAT,
            "Telekom",
            "Ihre Rechnung für September",
            at(60, 9, 0),
        )),
        unread(row(
            26,
            PRIVAT,
            "Vodafone",
            "Mobilfunkrechnung 09/2026",
            at(63, 9, 0),
        )),
        unread(row(
            27,
            PRIVAT,
            "Sparkasse",
            "Kontoauszug September",
            at(66, 9, 0),
        )),
        unread(row(
            28,
            PRIVAT,
            "Finanzamt Hamburg",
            "Vorauszahlung Einkommensteuer",
            at(73, 9, 0),
        )),
        unread(row(
            29,
            PRIVAT,
            "Stadtwerke Nord",
            "Ihre Abschlagsrechnung September",
            at(84, 9, 0),
        )),
    ];
    let items: Vec<MailItem> = rows.iter().map(Row::item).collect();
    let mut stadtwerke = body(
        1,
        "Stadtwerke Nord <rechnung@stadtwerke-nord.example>",
        PRIVAT,
        "Sehr geehrte Kundin, sehr geehrter Kunde,\n\nanbei erhalten Sie Ihre Abschlagsrechnung für Dezember 2026. Der Betrag von 122,00 € wird am 05.12.2026 von Ihrem Konto abgebucht.\n\nMit freundlichen Grüßen\nIhre Stadtwerke Nord",
        vec![stadtwerke_attachment()],
        at(0, 14, 1),
    );
    stadtwerke.filing = Some(stadtwerke_filing());
    BoardSource {
        boxes: privat_folders(),
        items: HashMap::from([((PRIVAT.to_owned(), INBOX.to_owned()), items)]),
        bodies: HashMap::from([(super::acceptance_a::id(1), stadtwerke)]),
    }
}

/// The minute before the board's: the first progress of the first read comes in then, so the
/// 412 mails of the board took one minute.
#[derive(Debug)]
pub(in crate::app) struct ClockOneMinuteBefore;

impl ncrs_pipeline::Clock for ClockOneMinuteBefore {
    fn now(&self) -> std::time::SystemTime {
        super::acceptance_a::board_now() - std::time::Duration::from_secs(60)
    }
}

/// Hermes at work on the mails read so far: 3 workers busy, 388 open, 1 failed.
pub(in crate::app) fn hermes_reading_mails() -> ncrs_pipeline::Snapshot {
    let mut snapshot = ncrs_pipeline::Snapshot::off();
    snapshot.state = ncrs_pipeline::RunnerState::Running;
    snapshot.steps = vec![ncrs_pipeline::StepSnapshot {
        name: "read",
        waiting: 388,
        done: 24,
        failed: 1,
        unchanged: 0,
    }];
    snapshot.workers = (0..3)
        .map(|id| ncrs_pipeline::WorkerSnapshot {
            id,
            busy: Some(ncrs_pipeline::Busy {
                file: std::path::PathBuf::from("mail.eml"),
                task: ncrs_pipeline::Task::Step("read"),
                started_at: std::time::SystemTime::UNIX_EPOCH,
            }),
        })
        .collect();
    snapshot
}

/// The three mailboxes while Privat reads: Gmail starts after Privat, Firma waits for a password.
pub(in crate::app) fn first_sync_accounts() -> Vec<ncrs_settings::facts::MailAccountFacts> {
    let mut accounts = super::acceptance_a_main::three_accounts();
    if let Some(gmail) = accounts.get_mut(1) {
        gmail.sync = ncrs_settings::facts::MailSyncState::WaitsFor("Privat".to_owned());
    }
    // Nothing is counted as new before the first read ends; the open inbox brings its own count.
    for account in &mut accounts {
        account.new_mails = 0;
        account.learning_counts = None;
    }
    // The index holds what was read so far: 412 of Privat's 2.876 mails.
    if let Some(privat) = accounts.first_mut() {
        privat.mails = 412;
        privat.bytes = 243_000_000;
        privat.with_attachments = 146;
        privat.attachment_bytes = 215_000_000;
        privat.text_bytes = 27_000_000;
        privat.last_sync = None;
    }
    accounts
}

/// The 7 folders Privat reads, the inbox first.
fn privat_folders() -> Vec<ncrs_mail_view::Mailbox> {
    let inbox = mailbox(PRIVAT, "Privat", "Outlook", 6, AccountState::Ready);
    let others = [
        ("Versicherung", 88),
        ("Steuer", 61),
        ("Entwürfe", 12),
        ("Rechnungen", 412),
        ("Verträge", 37),
        ("Gesendet", 903),
    ];
    let mut folders = vec![inbox.clone()];
    folders.extend(
        others
            .into_iter()
            .map(|(name, total)| ncrs_mail_view::Mailbox {
                folder: name.to_owned(),
                folder_label: name.to_owned(),
                is_inbox: false,
                total,
                unread: 0,
                ..inbox.clone()
            }),
    );
    folders
}

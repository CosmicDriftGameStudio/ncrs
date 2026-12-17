//! A mail backend with the data of the boards Trouble, Search, Compose and Reply, and a clock
//! that stands at 2026-11-27 14:20 in every time zone.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use iced::futures::stream::BoxStream;
use iced::futures::StreamExt as _;
use ncrs_index::DocumentId;
use ncrs_mail_view::{
    AccountState, AddressHint, FilingFacts, FilingSuggestion, MailBody, MailEvent, MailItem,
    MailRef, MailSource, Mailbox, SourceError,
};
use ncrs_ui_kit::hermes_state::HermesFileState;

pub(in crate::app) const FIRMA: &str = "firma";
pub(in crate::app) const INBOX: &str = "INBOX";

#[derive(Debug)]
pub(in crate::app) struct FixedClock(pub SystemTime);

impl ncrs_pipeline::Clock for FixedClock {
    fn now(&self) -> SystemTime {
        self.0
    }
}

pub(in crate::app) fn local_time(month: u32, day: u32, hour: u32, minute: u32) -> SystemTime {
    use chrono::TimeZone as _;
    chrono::Local
        .with_ymd_and_hms(2026, month, day, hour, minute, 0)
        .single()
        .map(SystemTime::from)
        .unwrap_or(SystemTime::UNIX_EPOCH)
}

pub(in crate::app) fn board_clock() -> Arc<dyn ncrs_pipeline::Clock> {
    Arc::new(FixedClock(local_time(11, 27, 14, 20)))
}

#[derive(Debug)]
pub(in crate::app) struct BoardSource {
    pub boxes: Vec<Mailbox>,
    pub items: Vec<MailItem>,
    pub body_text: String,
    /// Mails whose filing question waits for the user.
    pub waiting: Vec<DocumentId>,
}

fn mailbox(
    account: &str,
    label: &str,
    address: &str,
    provider: &str,
    total: usize,
    unread: usize,
    state: AccountState,
) -> Mailbox {
    Mailbox {
        account: account.to_owned(),
        account_label: label.to_owned(),
        address: address.to_owned(),
        provider: provider.to_owned(),
        folder: INBOX.to_owned(),
        folder_label: "Posteingang".to_owned(),
        is_inbox: true,
        total,
        unread,
        state,
    }
}

fn firma_item(
    number: i64,
    sender: &str,
    subject: &str,
    when: (u32, u32, u32, u32),
    attachments: u32,
    (unread, answered): (bool, bool),
    (status, note, detail): (HermesFileState, &str, &str),
) -> MailItem {
    MailItem {
        id: DocumentId::from_number(number),
        account: FIRMA.to_owned(),
        account_label: "Firma".to_owned(),
        folder: INBOX.to_owned(),
        sender: sender.to_owned(),
        subject: subject.to_owned(),
        sent_at: Some(local_time(when.0, when.1, when.2, when.3)),
        unread,
        answered,
        attachments,
        gone_since: None,
        note: note.to_owned(),
        detail: detail.to_owned(),
        status: Some(status),
    }
}

/// Firma › Posteingang as the Trouble board shows it: the password was rejected at 13:58.
pub(in crate::app) fn trouble_source() -> BoardSource {
    use HermesFileState::{Filed, Inquiry};
    let filed = |number,
                 sender: &str,
                 subject: &str,
                 when,
                 attachments,
                 answered,
                 folder: &str,
                 rule: Option<&str>| {
        let (note, detail) = match rule {
            Some(name) => ("", format!("Regel {name} → ~/Documents/Firma/{folder}")),
            None => (" von Hand", format!("→ ~/Documents/Firma/{folder}")),
        };
        firma_item(
            number,
            sender,
            subject,
            when,
            attachments,
            (false, answered),
            (Filed, note, &detail),
        )
    };
    let items = vec![
        firma_item(
            1,
            "Lieferant Meyer GmbH",
            "Mahnung RE-2026-1102",
            (11, 25, 9, 12),
            1,
            (true, false),
            (
                Inquiry,
                ": passt in zwei Ziele",
                "Regel Meyer Rechnungen oder Regel Mahnungen",
            ),
        ),
        firma_item(
            2,
            "Kunde Petersen",
            "Re: Angebot Wartungsvertrag",
            (11, 22, 10, 42),
            0,
            (true, false),
            (
                Inquiry,
                ": keine Regel passt",
                "Antwort nicht gesendet, liegt in Firma › Entwürfe",
            ),
        ),
        firma_item(
            3,
            "Hetzner",
            "Rechnung R0023318",
            (11, 21, 8, 3),
            1,
            (true, false),
            (
                Filed,
                " von Hand",
                "→ ~/Documents/Rechnungen/2026/2026-11-21 Hetzner Rechnung R0023318.pdf",
            ),
        ),
        filed(
            4,
            "Steuerbüro Lange",
            "Unterlagen Umsatzsteuer Oktober",
            (11, 19, 9, 0),
            2,
            true,
            "Steuer/2026",
            None,
        ),
        filed(
            5,
            "Lieferant Meyer GmbH",
            "Rechnung RE-2026-1102",
            (11, 11, 9, 0),
            1,
            false,
            "Rechnungen/2026",
            Some("Meyer Rechnungen"),
        ),
        filed(
            6,
            "Kunde Petersen",
            "Anfrage Wartungsvertrag Halle 2",
            (11, 10, 9, 0),
            1,
            true,
            "Aufträge/2026",
            None,
        ),
        filed(
            7,
            "Steuerbüro Lange",
            "Lohnabrechnung Oktober",
            (11, 6, 9, 0),
            1,
            false,
            "Steuer/2026",
            None,
        ),
        filed(
            8,
            "1&1 Versatel",
            "Ihre Rechnung Oktober",
            (11, 4, 9, 0),
            1,
            false,
            "Rechnungen/2026",
            None,
        ),
        filed(
            9,
            "Hetzner",
            "Rechnung R0022871",
            (10, 21, 9, 0),
            1,
            false,
            "Rechnungen/2026",
            None,
        ),
        filed(
            10,
            "Steuerbüro Lange",
            "Umsatzsteuer-Voranmeldung September",
            (10, 20, 9, 0),
            1,
            true,
            "Steuer/2026",
            None,
        ),
        filed(
            11,
            "Lieferant Meyer GmbH",
            "Rechnung RE-2026-0987",
            (10, 14, 9, 0),
            1,
            false,
            "Rechnungen/2026",
            Some("Meyer Rechnungen"),
        ),
        filed(
            12,
            "Büro Schmidt KG",
            "Rechnung 2026-311 Druckerpapier",
            (10, 12, 9, 0),
            1,
            false,
            "Rechnungen/2026",
            None,
        ),
        filed(
            13,
            "Steuerbüro Lange",
            "Lohnabrechnung September",
            (10, 6, 9, 0),
            1,
            false,
            "Steuer/2026",
            None,
        ),
        filed(
            14,
            "Kunde Petersen",
            "Auftrag 4471 Wartung Halle 2",
            (9, 30, 9, 0),
            2,
            true,
            "Aufträge/2026",
            None,
        ),
    ];
    BoardSource {
        boxes: vec![
            mailbox("privat", "Privat", "privat@outlook.de", "Outlook", 2876, 14, AccountState::Ready),
            mailbox("gmail", "Gmail", "name.privat@gmail.com", "Gmail", 2204, 6, AccountState::Ready),
            mailbox(
                FIRMA,
                "Firma",
                "rechnungen@firma.example",
                "IMAP",
                640,
                3,
                AccountState::PasswordRejected {
                    since: local_time(11, 27, 13, 58),
                },
            ),
        ],
        items,
        body_text: "Guten Tag,\n\nvielen Dank für Ihr Angebot vom 12.11. für die Wartung der Anlagen in Halle 2.\nBevor wir unterschreiben, zwei Fragen: Gilt die Reaktionszeit von 24 Stunden auch am Wochenende,\nund sind die Anfahrtskosten im Monatspreis enthalten?\n\nMit freundlichen Grüßen\nJens Petersen · Petersen Technik · Einkauf".to_owned(),
        waiting: Vec::new(),
    }
}

impl MailSource for BoardSource {
    fn mailboxes(&self) -> Result<Vec<Mailbox>, SourceError> {
        Ok(self.boxes.clone())
    }

    fn list(&self, account: &str, folder: &str) -> Result<Vec<MailItem>, SourceError> {
        Ok(self
            .items
            .iter()
            .filter(|item| item.account == account && item.folder == folder)
            .cloned()
            .collect())
    }

    fn read(&self, mail: DocumentId) -> Result<MailBody, SourceError> {
        let item = self.items.iter().find(|item| item.id == mail);
        Ok(MailBody {
            id: mail,
            from: format!(
                "{} <einkauf@petersen-technik.example>",
                item.map(|found| found.sender.as_str()).unwrap_or_default()
            ),
            to: "rechnungen@firma.example".to_owned(),
            text: self.body_text.clone(),
            attachments: Vec::new(),
            message_id: None,
            references: Vec::new(),
            sent_at: item.and_then(|found| found.sent_at),
            filing: self
                .waiting
                .contains(&mail)
                .then_some(ncrs_mail_view::MailFiling {
                    filed_at: None,
                    automatic: None,
                    rule: None,
                    rule_name: None,
                    rule_when: String::new(),
                    recognized: None,
                    waiting: true,
                }),
            earlier: Vec::new(),
            source_text: String::new(),
            remote_images: 0,
        })
    }

    fn fetch_attachment(
        &self,
        _mail: &MailRef,
        _part: &str,
        _folder: &Path,
    ) -> Result<PathBuf, SourceError> {
        Err(SourceError::NotFound)
    }
    fn delete(&self, _mail: &MailRef) -> Result<(), SourceError> {
        Ok(())
    }
    fn move_to(&self, _mail: &MailRef, _folder: &str) -> Result<(), SourceError> {
        Ok(())
    }
    fn restore(&self, _mail: &MailRef, _now_in: Option<&str>) -> Result<(), SourceError> {
        Ok(())
    }
    fn mark_seen(&self, _mail: &MailRef) -> Result<(), SourceError> {
        Ok(())
    }
    fn suggest_filing(
        &self,
        _mails: &[MailRef],
        _facts: &FilingFacts,
    ) -> Result<Vec<FilingSuggestion>, SourceError> {
        Ok(Vec::new())
    }
    fn send(
        &self,
        _outgoing: &ncrs_mail::Outgoing,
        _progress: &mut (dyn FnMut(u64, u64) + Send),
    ) -> Result<ncrs_mail::Sent, ncrs_mail::NotSent> {
        Err(ncrs_mail::NotSent {
            failure: ncrs_mail::SendFailure::AccountMissing,
            draft: None,
        })
    }
    fn save_draft(
        &self,
        _outgoing: &ncrs_mail::Outgoing,
    ) -> Result<ncrs_mail::DraftRef, SourceError> {
        Ok(ncrs_mail::DraftRef {
            folder: "Entwürfe".to_owned(),
            message_id: "draft@example.test".to_owned(),
        })
    }
    fn address_suggestions(&self, prefix: &str) -> Result<Vec<AddressHint>, SourceError> {
        Ok(if prefix.is_empty() {
            Vec::new()
        } else {
            vec![AddressHint {
                name: "Steuerbüro Lange".to_owned(),
                address: "kanzlei@lange-steuer.example".to_owned(),
                mails: 14,
            }]
        })
    }
    fn watch(&self, _account: &str, _folder: &str) -> BoxStream<'static, MailEvent> {
        iced::futures::stream::empty().boxed()
    }
}

/// The search of the board: "Abschlag", sender Stadtwerke Nord, 12 files and 19 mails.
pub(in crate::app) fn board_search(home: &Path) -> ncrs_search::view_state::SearchView {
    use chrono::{NaiveDate, TimeZone as _, Utc};
    use ncrs_index::{
        DocumentFields, FileProvenance, FileStamp, KindCatalog, MailHit, MailOrigin,
        MailRecognised, Origin, QueryHit, SNIPPET_MARK_END, SNIPPET_MARK_START,
    };
    use ncrs_search::filters::{FacetValue, SearchFilters};
    let mut search = ncrs_search::view_state::SearchView::new(home.to_path_buf());
    search.in_files = true;
    search.query = "Abschlag".to_owned();
    search.now = local_time(11, 27, 14, 20);
    let mut filters = SearchFilters::new(std::sync::Arc::new(KindCatalog::built_in()));
    filters.toggle(FacetValue::Sender("Stadtwerke Nord".to_owned()));
    let months: [(u32, u32, &str, &str, u32); 12] = [
        (11, 27, "Dezember", "2026-11-27", 122),
        (11, 4, "November", "2026-11-04", 122),
        (10, 2, "Oktober", "2026-10-02", 118),
        (9, 3, "September", "2026-09-03", 118),
        (8, 4, "August", "2026-08-04", 118),
        (7, 3, "Juli", "2026-07-03", 118),
        (6, 3, "Juni", "2026-06-03", 118),
        (5, 4, "Mai", "2026-05-04", 118),
        (4, 3, "April", "2026-04-03", 118),
        (3, 4, "März", "2026-03-04", 118),
        (2, 3, "Februar", "2026-02-03", 118),
        (1, 5, "Januar", "2026-01-05", 118),
    ];
    filters.ran(
        months
            .iter()
            .map(|(month, day, name, stamp, amount)| QueryHit {
                path: home.join(format!(
                    "Documents/Rechnungen/2026/{stamp} Stadtwerke Nord Abschlag {name}.pdf"
                )),
                fields: DocumentFields {
                    sender: Some("Stadtwerke Nord".to_owned()),
                    kind: Some("invoice".to_owned()),
                    date: NaiveDate::from_ymd_opt(2026, *month, *day),
                    tags: ["strom".to_owned()].into_iter().collect(),
                    amount: Some(euros(*amount)),
                    ..DocumentFields::default()
                },
                missing: false,
                stamp: Some(FileStamp {
                    size: abschlag_kilobytes(stamp, name) * 1000,
                    mtime: SystemTime::from(abschlag_mail_time(*month, *day))
                        + std::time::Duration::from_secs(60),
                }),
                missing_since: None,
                from_mail: Some(MailOrigin {
                    sender: "Stadtwerke Nord <service@stadtwerke-nord.example>".to_owned(),
                    sent_at: Some(abschlag_mail_time(*month, *day)),
                }),
            })
            .collect(),
    );
    search.filters = Some(filters);
    search.origin = Origin::All;
    search.mirror_index(12);
    search.add_provenance(
        search
            .results
            .iter()
            .map(|result| FileProvenance {
                path: result.path.clone(),
                from_mail: None,
                filed: true,
            })
            .collect(),
    );
    let mut hits: Vec<MailHit> = months
        .iter()
        .enumerate()
        .map(|(index, (month, day, name, stamp, amount))| MailHit {
            id: DocumentId::from_number(index as i64 + 1),
            account: "Privat".to_owned(),
            folder: "Rechnungen".to_owned(),
            sender: "Stadtwerke Nord".to_owned(),
            subject: format!("Ihre Abschlagsrechnung {name}"),
            sent_at: Some(abschlag_mail_time(*month, *day)),
            gone_since: None,
            size: Some((abschlag_kilobytes(stamp, name) + 12) * 1000),
            tags: vec!["rechnung".to_owned(), "strom".to_owned()],
            snippet: Some(format!(
                "Ihr {SNIPPET_MARK_START}Abschlag{SNIPPET_MARK_END} für {name} wird abgebucht"
            )),
            attachment_names: vec![format!("{stamp} Stadtwerke Nord Abschlag {name}.pdf")],
            filed_to: Some(home.join(format!(
                "Documents/Rechnungen/2026/{stamp} Stadtwerke Nord Abschlag {name}.pdf"
            ))),
            recognised: Some(MailRecognised {
                kind: Some("Rechnung".to_owned()),
                amount: Some(euros(*amount)),
                date: NaiveDate::from_ymd_opt(2026, *month, *day),
            }),
        })
        .collect();
    let more = [
        (
            10,
            14,
            "Preisanpassung zum 01.11.2026",
            "im Anhang Preisblatt_2026-11.pdf: „neuer {S}Abschlag{E} ab November 122,00 €“",
        ),
        (
            9,
            20,
            "Ihr Abschlagsplan 2026",
            "Ihr {S}Abschlag{E} je Monat: Plan 2026 mit zwölf Raten im Anhang",
        ),
        (
            8,
            18,
            "Zählerstand bitte melden",
            "für die Berechnung Ihres {S}Abschlags{E} brauchen wir den Zählerstand bis 31.08.",
        ),
        (
            6,
            22,
            "Hinweis zu Ihrem Abschlag",
            "Ihr {S}Abschlag{E} wurde zum 01.07. angepasst",
        ),
        (
            5,
            16,
            "Ihre Jahresabrechnung 2025",
            "die Jahresabrechnung verrechnet Ihre {S}Abschläge{E} 2025",
        ),
        (
            3,
            12,
            "Änderung der Abschlagshöhe",
            "die Höhe Ihres {S}Abschlags{E} ändert sich ab April",
        ),
        (
            2,
            9,
            "Willkommen bei Stadtwerke Nord",
            "Ihr erster {S}Abschlag{E} wird im Februar abgebucht",
        ),
    ];
    hits.extend(
        more.iter()
            .enumerate()
            .map(|(index, (month, day, subject, snippet))| MailHit {
                id: DocumentId::from_number(index as i64 + 20),
                account: "Privat".to_owned(),
                folder: "Verträge".to_owned(),
                sender: "Stadtwerke Nord".to_owned(),
                subject: (*subject).to_owned(),
                sent_at: Some(Utc.with_ymd_and_hms(2026, *month, *day, 9, 30, 0).unwrap()),
                gone_since: None,
                size: Some(142_000),
                tags: vec!["vertrag".to_owned()],
                snippet: Some(
                    snippet
                        .replace("{S}", SNIPPET_MARK_START)
                        .replace("{E}", SNIPPET_MARK_END),
                ),
                attachment_names: if index == 0 {
                    vec!["Preisblatt_2026-11.pdf".to_owned()]
                } else {
                    Vec::new()
                },
                filed_to: (index == 0).then(|| {
                    home.join("Documents/Verträge/2026/2026-10-14 Stadtwerke Nord Preisblatt.pdf")
                }),
                recognised: None,
            }),
    );
    search.mail.ask("Abschlag");
    search.mail_ran(hits);
    search.cursor = Some(0);
    search
}

/// When the Abschlag mail of that day came: the December one at 14:01 local, the others earlier.
fn abschlag_mail_time(month: u32, day: u32) -> chrono::DateTime<chrono::Utc> {
    use chrono::TimeZone as _;
    let (hour, minute) = if (month, day) == (11, 27) {
        (13, 1)
    } else {
        (7, 10)
    };
    chrono::Utc
        .with_ymd_and_hms(2026, month, day, hour, minute, 0)
        .unwrap()
}

/// The size of the PDF of the Abschlag in the folder of the board, so both panels agree on it.
fn abschlag_kilobytes(stamp: &str, month_name: &str) -> u64 {
    let name = format!("{stamp} Stadtwerke Nord Abschlag {month_name}.pdf");
    RECHNUNGEN
        .iter()
        .find(|(listed, _, _)| *listed == name)
        .map_or(180, |(_, kilobytes, _)| *kilobytes)
}

fn euros(amount: u32) -> ncrs_index::Amount {
    ncrs_index::Amount {
        minor_units: i64::from(amount) * ncrs_index::MINOR_UNITS_PER_UNIT,
        currency: ncrs_index::Currency::new("EUR").expect("a valid code"),
    }
}

/// The folder ~/Documents/Rechnungen/2026 of the Compose and Search boards.
type Stamp = (u32, u32, u32, u32);
const RECHNUNGEN: [(&str, u64, Stamp); 28] = [
    (
        "2026-11-27 Stadtwerke Nord Abschlag Dezember.pdf",
        184,
        (11, 27, 14, 2),
    ),
    (
        "2026-11-26 Telekom Rechnung November.pdf",
        212,
        (11, 26, 9, 14),
    ),
    ("2026-11-21 IKEA Rechnung.pdf", 96, (11, 21, 18, 40)),
    (
        "2026-11-21 Hetzner Rechnung R0023318.pdf",
        61,
        (11, 21, 8, 3),
    ),
    ("2026-11-20 ADAC Beitrag 2027.pdf", 118, (11, 20, 10, 27)),
    (
        "2026-11-12 Amazon Rechnung 304-7781142.pdf",
        54,
        (11, 12, 21, 5),
    ),
    (
        "2026-11-04 Stadtwerke Nord Abschlag November.pdf",
        183,
        (11, 4, 7, 11),
    ),
    ("2026-11-03 Apple Rechnung MK2P4.pdf", 41, (11, 3, 7, 50)),
    (
        "2026-10-26 Telekom Rechnung Oktober.pdf",
        205,
        (10, 26, 9, 10),
    ),
    (
        "2026-10-25 Vodafone Mobilfunkrechnung Oktober.pdf",
        141,
        (10, 25, 6, 30),
    ),
    (
        "2026-10-21 Hetzner Rechnung R0022871.pdf",
        58,
        (10, 21, 8, 0),
    ),
    (
        "2026-10-02 Stadtwerke Nord Abschlag Oktober.pdf",
        181,
        (10, 2, 7, 10),
    ),
    (
        "2026-09-26 Telekom Rechnung September.pdf",
        206,
        (9, 26, 9, 11),
    ),
    (
        "2026-09-25 Vodafone Mobilfunkrechnung September.pdf",
        142,
        (9, 25, 6, 31),
    ),
    (
        "2026-09-21 Hetzner Rechnung R0022410.pdf",
        59,
        (9, 21, 8, 1),
    ),
    (
        "2026-09-03 Stadtwerke Nord Abschlag September.pdf",
        182,
        (9, 3, 7, 11),
    ),
    (
        "2026-08-26 Telekom Rechnung August.pdf",
        207,
        (8, 26, 9, 12),
    ),
    (
        "2026-08-25 Vodafone Mobilfunkrechnung August.pdf",
        143,
        (8, 25, 6, 32),
    ),
    (
        "2026-08-21 Hetzner Rechnung R0021968.pdf",
        60,
        (8, 21, 8, 2),
    ),
    (
        "2026-08-04 Stadtwerke Nord Abschlag August.pdf",
        183,
        (8, 4, 7, 12),
    ),
    ("2026-07-26 Telekom Rechnung Juli.pdf", 208, (7, 26, 9, 13)),
    (
        "2026-07-25 Vodafone Mobilfunkrechnung Juli.pdf",
        144,
        (7, 25, 6, 33),
    ),
    (
        "2026-07-21 Hetzner Rechnung R0021502.pdf",
        61,
        (7, 21, 8, 3),
    ),
    (
        "2026-07-03 Stadtwerke Nord Abschlag Juli.pdf",
        184,
        (7, 3, 7, 13),
    ),
    ("2026-06-26 Telekom Rechnung Juni.pdf", 209, (6, 26, 9, 14)),
    (
        "2026-06-25 Vodafone Mobilfunkrechnung Juni.pdf",
        145,
        (6, 25, 6, 34),
    ),
    (
        "2026-06-21 Hetzner Rechnung R0021047.pdf",
        62,
        (6, 21, 8, 4),
    ),
    (
        "2026-06-04 Stadtwerke Nord Abschlag Juni.pdf",
        183,
        (6, 4, 7, 14),
    ),
];

/// The panel of `side` shows ~/Documents/Rechnungen/2026 with the files of the board.
pub(in crate::app) fn show_rechnungen(app: &mut crate::app::App, side: ncrs_core::PanelSide) {
    let folder = app.home.join("Documents/Rechnungen/2026");
    let panel = app.panel_mut(side);
    panel.path = folder.clone();
    panel.entries = RECHNUNGEN
        .iter()
        .map(|(name, kilobytes, when)| ncrs_fs::FileEntry {
            name: (*name).into(),
            path: folder.join(name),
            is_dir: false,
            is_symlink: false,
            is_parent: false,
            size: kilobytes * 1000,
            modified: Some(local_time(when.0, when.1, when.2, when.3)),
            folder_size: None,
            details: Default::default(),
        })
        .collect();
}

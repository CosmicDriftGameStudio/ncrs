//! A mail source without a server for the screenshot generators: three invented accounts with
//! invented senders, written down in German and English.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::too_many_arguments,
    reason = "test code: a failing setup is the signal"
)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use iced::futures::stream::BoxStream;
use iced::futures::StreamExt as _;
use ncrs_i18n::Language;
use ncrs_index::DocumentId;
use ncrs_mail_view::{
    AccountState, AddressHint, AttachmentItem, EarlierMail, FilingFacts, FilingSuggestion,
    MailBody, MailEvent, MailFiling, MailItem, MailRef, MailSource, Mailbox, Recognized,
    SourceError,
};
use ncrs_ui_kit::hermes_state::HermesFileState::{
    self, Error, Filed, Inquiry, Planned, Reading, Unread,
};

const PRIVATE: &str = "alex.berg@outlook.example";
const GMAIL: &str = "alex.berg.home@gmail.example";
const WORK: &str = "billing@berg-studio.example";
const INBOX: &str = "INBOX";

pub const HOME: &str = "/Users/alex";

/// Friday 27 November 2026, 14:20: the minute the pictures stand on.
pub fn now() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_795_785_600)
}

#[derive(Debug)]
pub struct DemoClock;

impl ncrs_pipeline::Clock for DemoClock {
    fn now(&self) -> SystemTime {
        now()
    }
}

/// `days` days before today at `hour:minute` local time.
pub fn at(days: u64, hour: u64, minute: u64) -> SystemTime {
    let now_minutes = 14 * 60 + 20;
    let then = hour * 60 + minute;
    now() + Duration::from_secs(then * 60) - Duration::from_secs((days * 1440 + now_minutes) * 60)
}

pub const ACCOUNTS: &str = "\
[[mail.account]]
id = \"alex.berg@outlook.example\"
name = \"Privat\"
address = \"alex.berg@outlook.example\"
kind = \"outlook\"
folders = [\"INBOX\", \"Invoices\"]

[[mail.account]]
id = \"alex.berg.home@gmail.example\"
name = \"Gmail\"
address = \"alex.berg.home@gmail.example\"
kind = \"gmail\"
folders = [\"INBOX\"]

[[mail.account]]
id = \"billing@berg-studio.example\"
name = \"Firma\"
address = \"billing@berg-studio.example\"
kind = \"imap\"
folders = [\"INBOX\"]

[mail.account.imap]
host = \"mail.berg-studio.example\"
";

fn pick(language: Language, german: &'static str, english: &'static str) -> &'static str {
    match language {
        Language::German => german,
        _ => english,
    }
}

fn label_of(language: Language, account: &str) -> &'static str {
    match account {
        GMAIL => "Gmail",
        WORK => pick(language, "Firma", "Work"),
        _ => pick(language, "Privat", "Personal"),
    }
}

#[derive(Debug, Default)]
pub struct DemoMail {
    boxes: Vec<Mailbox>,
    items: HashMap<(String, String), Vec<MailItem>>,
    bodies: HashMap<DocumentId, MailBody>,
}

fn mailbox(language: Language, account: &str, provider: &str, unread: usize) -> Mailbox {
    Mailbox {
        account: account.to_owned(),
        account_label: label_of(language, account).to_owned(),
        address: account.to_owned(),
        provider: provider.to_owned(),
        folder: INBOX.to_owned(),
        folder_label: pick(language, "Posteingang", "Inbox").to_owned(),
        is_inbox: true,
        total: 1_840,
        unread,
        state: AccountState::Ready,
    }
}

struct Line {
    number: i64,
    account: &'static str,
    sender: &'static str,
    subject: &'static str,
    sent_at: SystemTime,
    unread: bool,
    answered: bool,
    files: u32,
    status: HermesFileState,
    note: &'static str,
    detail: String,
}

fn line(
    number: i64,
    account: &'static str,
    sender: &'static str,
    subject: &'static str,
    sent_at: SystemTime,
    flags: &str,
    files: u32,
    status: HermesFileState,
    note: &'static str,
    detail: String,
) -> Line {
    Line {
        number,
        account,
        sender,
        subject,
        sent_at,
        unread: flags.contains('n'),
        answered: flags.contains('a'),
        files,
        status,
        note,
        detail,
    }
}

fn attachment(part: &str, name: &str, size: u64) -> AttachmentItem {
    AttachmentItem {
        part: part.to_owned(),
        file_name: name.to_owned(),
        size,
        problem: None,
        filed_as: None,
        filed_state: None,
    }
}

fn lines(language: Language) -> Vec<Line> {
    let de = language == Language::German;
    let docs = if de { "Rechnungen" } else { "Invoices" };
    let insurance = pick(language, "Versicherung", "Insurance");
    let plan = |rule: &str, ok: u8, target: &str| {
        if de {
            format!("Regel {rule} (mit OK, OK {ok} von 3) → ~/Documents/{target} · im Plan")
        } else {
            format!("Rule {rule} (with OK, OK {ok} of 3) → ~/Documents/{target} · in the plan")
        }
    };
    let rule_to = |rule: &str, target: &str, tail: &str| {
        if de {
            format!("Regel {rule} → ~/Documents/{target} · {tail}")
        } else {
            format!("Rule {rule} → ~/Documents/{target} · {tail}")
        }
    };
    let stays = pick(
        language,
        "Mail bleibt im Posteingang",
        "mail stays in the inbox",
    );
    let auto = pick(language, " automatisch", " automatic");
    let by_hand = pick(language, " von Hand", " by hand");
    let came = |time: &str| {
        if de {
            format!("kam um {time}")
        } else {
            format!("arrived at {time}")
        }
    };
    let travel = pick(language, "Reisen", "Travel");
    vec![
        line(
            1,
            GMAIL,
            "Tradewind Shop",
            pick(
                language,
                "Ihre Bestellung wurde versandt",
                "Your order has shipped",
            ),
            at(0, 14, 19),
            "n",
            0,
            Unread,
            "",
            came("14:19"),
        ),
        line(
            2,
            GMAIL,
            "ParcelPoint",
            pick(
                language,
                "Ihre Sendung kommt heute",
                "Your parcel arrives today",
            ),
            at(0, 14, 17),
            "n",
            0,
            Unread,
            "",
            came("14:17"),
        ),
        line(
            3,
            PRIVATE,
            "Hartmann Hausverwaltung",
            pick(
                language,
                "Nebenkostenabrechnung 2025",
                "Service charge statement 2025",
            ),
            at(0, 14, 15),
            "n",
            1,
            Reading,
            "",
            pick(
                language,
                "Text und Nebenkosten_2025.pdf kommen in den Index",
                "text and Service_charges_2025.pdf are going into the index",
            )
            .to_owned(),
        ),
        line(
            4,
            GMAIL,
            "Skyline Air",
            pick(
                language,
                "Buchungsbestätigung Lissabon",
                "Booking confirmation Lisbon",
            ),
            at(0, 14, 12),
            "n",
            1,
            Reading,
            "",
            pick(
                language,
                "Text und Buchung_Lissabon.pdf kommen in den Index",
                "text and Booking_Lisbon.pdf are going into the index",
            )
            .to_owned(),
        ),
        line(
            5,
            PRIVATE,
            "Nordlicht Energie",
            pick(
                language,
                "Ihre Abschlagsrechnung Dezember",
                "Your advance payment invoice for December",
            ),
            at(0, 14, 1),
            "n",
            1,
            Filed,
            pick(language, " 14:02 automatisch", " 14:02 automatic"),
            if de {
                format!(
                    "Regel Nordlicht Energie → ~/Documents/{docs}/2026 · Mail nach Privat › {docs}"
                )
            } else {
                format!(
                    "Rule Nordlicht Energie → ~/Documents/{docs}/2026 · mail to Personal › {docs}"
                )
            },
        ),
        line(
            6,
            GMAIL,
            "RailNord",
            pick(
                language,
                "Ihre Fahrkarte Hamburg – Berlin",
                "Your ticket Hamburg – Berlin",
            ),
            at(0, 13, 40),
            "n",
            2,
            Planned,
            "",
            plan("RailNord", 1, &format!("{travel}/2026")),
        ),
        line(
            7,
            PRIVATE,
            "Praxis Dr. Lindqvist",
            pick(language, "Befund vom 20.11.", "Results of 20 Nov"),
            at(0, 12, 30),
            "n",
            1,
            Error,
            pick(
                language,
                ": Anhang verschlüsselt, nicht lesbar",
                ": attachment encrypted, unreadable",
            ),
            pick(
                language,
                "Befund_2026-11-20.pdf · steht unter Lesefehler",
                "Results_2026-11-20.pdf · listed under read errors",
            )
            .to_owned(),
        ),
        line(
            8,
            GMAIL,
            "CodeHarbor",
            "[ncrs] Your receipt for November",
            at(0, 11, 58),
            "n",
            1,
            Planned,
            "",
            plan("CodeHarbor", 2, &format!("{docs}/2026")),
        ),
        line(
            9,
            PRIVATE,
            "Haverford Versicherung",
            pick(language, "Ihre Beitragsrechnung", "Your premium invoice"),
            at(0, 11, 20),
            "an",
            1,
            Planned,
            "",
            plan("Haverford", 2, insurance),
        ),
        line(
            10,
            PRIVATE,
            "Finanzamt Elbtal",
            pick(
                language,
                "Bescheid über Einkommensteuer 2025",
                "Income tax assessment 2025",
            ),
            at(0, 8, 15),
            "n",
            1,
            Planned,
            "",
            plan(
                "Finanzamt Elbtal",
                0,
                pick(language, "Steuer/2025", "Tax/2025"),
            ),
        ),
        line(
            11,
            PRIVATE,
            "Brightline Mobil",
            pick(
                language,
                "Ihre Rechnung für November",
                "Your invoice for November",
            ),
            at(1, 10, 5),
            "n",
            1,
            Filed,
            auto,
            if de {
                format!("Erkannt: Rechnung · 64,00 € · Regel Brightline → ~/Documents/{docs}/2026 · {stays}")
            } else {
                format!("Recognised: invoice · €64.00 · Rule Brightline → ~/Documents/{docs}/2026 · {stays}")
            },
        ),
        line(
            12,
            PRIVATE,
            "Voltio Telefon",
            pick(
                language,
                "Mobilfunkrechnung 11/2026",
                "Mobile invoice 11/2026",
            ),
            at(2, 11, 0),
            "n",
            1,
            Planned,
            "",
            plan("Voltio", 2, &format!("{docs}/2026")),
        ),
        line(
            13,
            WORK,
            "Vorwerk Bürobedarf GmbH",
            pick(language, "Mahnung RE-2026-1102", "Reminder INV-2026-1102"),
            at(2, 9, 30),
            "",
            1,
            Inquiry,
            pick(language, ": passt in zwei Ziele", ": fits two targets"),
            pick(
                language,
                "Regel Vorwerk Rechnungen oder Regel Mahnungen",
                "Rule Vorwerk invoices or rule Reminders",
            )
            .to_owned(),
        ),
        line(
            14,
            PRIVATE,
            "Küstenschutz Kfz",
            pick(
                language,
                "Kfz-Versicherung: neue Beiträge",
                "Car insurance: new premiums",
            ),
            at(4, 9, 0),
            "n",
            1,
            Planned,
            "",
            plan("Küstenschutz", 1, insurance),
        ),
        line(
            15,
            WORK,
            "Kunde Falk Anlagenbau",
            pick(
                language,
                "Re: Angebot Wartungsvertrag",
                "Re: Offer maintenance contract",
            ),
            at(5, 18, 5),
            "n",
            0,
            Inquiry,
            pick(language, ": keine Regel passt", ": no rule fits"),
            pick(
                language,
                "Antwort nicht gesendet, liegt in Entwürfe",
                "reply not sent, it is in Drafts",
            )
            .to_owned(),
        ),
        line(
            16,
            PRIVATE,
            "Parkview Bank",
            pick(
                language,
                "Kontoauszug November",
                "Account statement November",
            ),
            at(5, 8, 0),
            "n",
            1,
            Filed,
            auto,
            rule_to(
                "Parkview",
                pick(language, "Kontoauszüge/2026", "Statements/2026"),
                stays,
            ),
        ),
        line(
            17,
            GMAIL,
            "Fjordmöbel",
            pick(language, "Deine Rechnung", "Your invoice"),
            at(6, 9, 0),
            "",
            1,
            Filed,
            by_hand,
            format!("→ ~/Documents/{docs}/2026/2026-11-21 Fjordmoebel {docs}.pdf"),
        ),
        line(
            18,
            WORK,
            "Kestrel Hosting",
            "Invoice K0023318",
            at(6, 9, 30),
            "n",
            1,
            Filed,
            by_hand,
            format!("→ ~/Documents/{docs}/2026/2026-11-21 Kestrel Hosting K0023318.pdf"),
        ),
        line(
            19,
            PRIVATE,
            "Pannenhilfe Nord",
            pick(language, "Mitgliedsbeitrag 2027", "Membership fee 2027"),
            at(7, 9, 0),
            "n",
            1,
            Filed,
            by_hand,
            format!("→ ~/Documents/{docs}/2026/2026-11-20 Pannenhilfe Beitrag 2027.pdf"),
        ),
    ]
}

impl DemoMail {
    pub fn new(language: Language) -> Self {
        let de = language == Language::German;
        let mut source = Self {
            boxes: vec![
                mailbox(language, PRIVATE, "Outlook", 14),
                mailbox(language, GMAIL, "Gmail", 6),
                mailbox(language, WORK, "IMAP", 3),
            ],
            ..Self::default()
        };
        for row in lines(language) {
            let mut item = MailItem {
                id: DocumentId::from_number(row.number),
                account: row.account.to_owned(),
                account_label: label_of(language, row.account).to_owned(),
                folder: INBOX.to_owned(),
                sender: row.sender.to_owned(),
                subject: row.subject.to_owned(),
                sent_at: Some(row.sent_at),
                unread: row.unread,
                answered: row.answered,
                attachments: row.files,
                gone_since: None,
                note: row.note.to_owned(),
                detail: row.detail,
                status: Some(row.status),
            };
            if row.number == 5 {
                item.folder = pick(language, "Rechnungen", "Invoices").to_owned();
            }
            source
                .items
                .entry((item.account.clone(), INBOX.to_owned()))
                .or_default()
                .push(item);
        }
        let filed_as = PathBuf::from(HOME).join(if de {
            "Documents/Rechnungen/2026/2026-11-27 Nordlicht Energie Abschlag Dezember.pdf"
        } else {
            "Documents/Invoices/2026/2026-11-27 Nordlicht Energie Advance payment December.pdf"
        });
        let mut energy = MailBody {
            id: DocumentId::from_number(5),
            from: "Nordlicht Energie <billing@nordlicht-energie.example>".to_owned(),
            to: PRIVATE.to_owned(),
            text: pick(
                language,
                "Guten Tag,\n\nanbei erhalten Sie Ihre Abschlagsrechnung für Dezember 2026.\n\nAbschlag Strom und Gas: 122,00 €\nAbbuchung am 05.12.2026 per Lastschrift, Konto endet auf 4471\n\nDie Rechnung liegt als PDF im Anhang.\n\nFreundliche Grüße\nIhre Nordlicht Energie · Kundenservice",
                "Hello,\n\nattached is your advance payment invoice for December 2026.\n\nAdvance payment electricity and gas: €122.00\nDebited on 5 December 2026 by direct debit, account ending 4471\n\nThe invoice is attached as a PDF.\n\nKind regards\nNordlicht Energie · Customer service",
            )
            .to_owned(),
            attachments: vec![AttachmentItem {
                filed_as: Some(filed_as),
                filed_state: Some(Filed),
                ..attachment(
                    "2",
                    pick(language, "Abschlag_2026-12.pdf", "Advance_2026-12.pdf"),
                    184_000,
                )
            }],
            message_id: None,
            references: Vec::new(),
            sent_at: Some(at(0, 14, 1)),
            filing: Some(MailFiling {
                filed_at: Some(at(0, 14, 2)),
                automatic: Some(true),
                rule: Some(ncrs_index::RuleId::unused_in(&[])),
                rule_name: Some("Nordlicht Energie".to_owned()),
                rule_when: "Absender der Mail: rechnung@nordlicht.example · Betreff: Abschlag".to_owned(),
                recognized: Some(Recognized {
                    kind: Some(pick(language, "Rechnung", "Invoice").to_owned()),
                    amount: Some(pick(language, "122,00 €", "€122.00").to_owned()),
                    date: Some(pick(language, "Abbuchung 05.12.", "debit 5 Dec").to_owned()),
                }),
                waiting: false,
            }),
            earlier: Vec::new(),
            source_text: String::new(),
            remote_images: 2,
        };
        for (number, month_de, month_en, stamp, days) in [
            (24, "November", "November", "2026-11-04", 23),
            (25, "Oktober", "October", "2026-10-04", 54),
            (26, "September", "September", "2026-09-04", 84),
        ] {
            let month = if de { month_de } else { month_en };
            energy.earlier.push(EarlierMail {
                id: DocumentId::from_number(number),
                subject: if de {
                    format!("Ihre Abschlagsrechnung {month}")
                } else {
                    format!("Your advance payment invoice for {month}")
                },
                sent_at: Some(at(days, 9, 0)),
                account: PRIVATE.to_owned(),
                folder: pick(language, "Rechnungen", "Invoices").to_owned(),
                filed_state: Some(Filed),
                filed_file: Some(format!("{stamp} Nordlicht Energie {month}.pdf")),
                gone_since: None,
            });
        }
        source.bodies.insert(DocumentId::from_number(5), energy);
        source
    }

    pub fn shared(self) -> Arc<dyn MailSource> {
        Arc::new(self)
    }
}

impl MailSource for DemoMail {
    fn mailboxes(&self) -> Result<Vec<Mailbox>, SourceError> {
        Ok(self.boxes.clone())
    }

    fn list(&self, account: &str, folder: &str) -> Result<Vec<MailItem>, SourceError> {
        self.items
            .get(&(account.to_owned(), folder.to_owned()))
            .cloned()
            .ok_or(SourceError::NotFound)
    }

    fn read(&self, mail: DocumentId) -> Result<MailBody, SourceError> {
        self.bodies.get(&mail).cloned().ok_or(SourceError::NotFound)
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
            folder: "Drafts".to_owned(),
            message_id: "draft@example.test".to_owned(),
        })
    }

    fn address_suggestions(&self, _prefix: &str) -> Result<Vec<AddressHint>, SourceError> {
        Ok(Vec::new())
    }

    fn watch(&self, _account: &str, _folder: &str) -> BoxStream<'static, MailEvent> {
        iced::futures::stream::empty().boxed()
    }
}

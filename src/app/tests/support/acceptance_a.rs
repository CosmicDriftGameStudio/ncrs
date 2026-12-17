//! The data of the mail boards Connect, FirstSync, Mailboxes, Main and MailView, and a clock that
//! stands at the minute the boards were drawn.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use iced::futures::stream::BoxStream;
use iced::futures::StreamExt as _;
use ncrs_index::DocumentId;
use ncrs_mail_view::{
    AccountState, AddressHint, AttachmentItem, EarlierMail, FilingFacts, FilingSuggestion,
    MailBody, MailEvent, MailFiling, MailItem, MailRef, MailSource, Mailbox, Recognized,
    SourceError,
};
use ncrs_ui_kit::hermes_state::HermesFileState;

pub(in crate::app) const PRIVAT: &str = "privat@outlook.de";
pub(in crate::app) const GMAIL: &str = "name.privat@gmail.com";
pub(in crate::app) const FIRMA: &str = "rechnungen@firma.example";
pub(in crate::app) const INBOX: &str = "INBOX";
pub(in crate::app) const INVOICES: &str = "Rechnungen";
pub(in crate::app) const HOME: &str = "/home/test";

/// Friday 27.11.2026, 14:20 in Central European time, the minute of the boards.
pub(in crate::app) fn board_now() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_795_785_600)
}

#[derive(Debug)]
pub(in crate::app) struct BoardClock;

impl ncrs_pipeline::Clock for BoardClock {
    fn now(&self) -> SystemTime {
        board_now()
    }
}

/// `days` days before the board day at `hour:minute` local time (14:20 is "now").
pub(in crate::app) fn at(days: u64, hour: u64, minute: u64) -> SystemTime {
    let now_minutes = 14 * 60 + 20;
    let then = hour * 60 + minute;
    board_now() + Duration::from_secs(then * 60)
        - Duration::from_secs((days * 1440 + now_minutes) * 60)
}

pub(in crate::app) fn id(number: i64) -> DocumentId {
    DocumentId::from_number(number)
}

#[derive(Debug, Default)]
pub(in crate::app) struct BoardSource {
    pub boxes: Vec<Mailbox>,
    pub items: HashMap<(String, String), Vec<MailItem>>,
    pub bodies: HashMap<DocumentId, MailBody>,
}

impl BoardSource {
    /// Every account answers: the board MailView shows no strip over the mail.
    pub fn all_reachable(mut self) -> Self {
        for mailbox in &mut self.boxes {
            mailbox.state = AccountState::Ready;
        }
        self
    }

    pub fn shared(self) -> Arc<dyn MailSource> {
        Arc::new(self)
    }
}

pub(in crate::app) fn mailbox(
    account: &str,
    label: &str,
    provider: &str,
    unread: usize,
    state: AccountState,
) -> Mailbox {
    Mailbox {
        account: account.to_owned(),
        account_label: label.to_owned(),
        address: account.to_owned(),
        provider: provider.to_owned(),
        folder: INBOX.to_owned(),
        folder_label: "Posteingang".to_owned(),
        is_inbox: true,
        total: 214,
        unread,
        state,
    }
}

/// What a row of the list is: the sender, the subject, the account, when, and what Hermes says.
pub(in crate::app) struct Row {
    pub number: i64,
    pub account: &'static str,
    pub sender: &'static str,
    pub subject: &'static str,
    pub sent_at: SystemTime,
    pub unread: bool,
    pub answered: bool,
    pub attachments: u32,
    pub status: HermesFileState,
    pub note: &'static str,
    pub detail: &'static str,
}

fn label_of(account: &str) -> &'static str {
    match account {
        GMAIL => "Gmail",
        FIRMA => "Firma",
        _ => "Privat",
    }
}

impl Row {
    pub fn item(&self) -> MailItem {
        MailItem {
            id: id(self.number),
            account: self.account.to_owned(),
            account_label: label_of(self.account).to_owned(),
            folder: INBOX.to_owned(),
            sender: self.sender.to_owned(),
            subject: self.subject.to_owned(),
            sent_at: Some(self.sent_at),
            unread: self.unread,
            answered: self.answered,
            attachments: self.attachments,
            gone_since: None,
            note: self.note.to_owned(),
            detail: self.detail.to_owned(),
            status: Some(self.status),
        }
    }
}

pub(in crate::app) fn row(
    number: i64,
    account: &'static str,
    sender: &'static str,
    subject: &'static str,
    sent_at: SystemTime,
) -> Row {
    Row {
        number,
        account,
        sender,
        subject,
        sent_at,
        unread: false,
        answered: false,
        attachments: 1,
        status: HermesFileState::Unread,
        note: "",
        detail: "",
    }
}

impl Row {
    pub fn new_mail(mut self) -> Self {
        self.unread = true;
        self
    }
    pub fn answered(mut self) -> Self {
        self.answered = true;
        self
    }
    pub fn files(mut self, count: u32) -> Self {
        self.attachments = count;
        self
    }
    pub fn says(
        mut self,
        status: HermesFileState,
        note: &'static str,
        detail: &'static str,
    ) -> Self {
        self.status = status;
        self.note = note;
        self.detail = detail;
        self
    }
}

pub(in crate::app) fn body(
    number: i64,
    from: &str,
    to: &str,
    text: &str,
    attachments: Vec<AttachmentItem>,
    sent_at: SystemTime,
) -> MailBody {
    MailBody {
        id: id(number),
        from: from.to_owned(),
        to: to.to_owned(),
        text: text.to_owned(),
        attachments,
        message_id: None,
        references: Vec::new(),
        sent_at: Some(sent_at),
        filing: None,
        earlier: Vec::new(),
        source_text: String::new(),
        remote_images: 0,
    }
}

pub(in crate::app) fn attachment(part: &str, name: &str, size: u64) -> AttachmentItem {
    AttachmentItem {
        part: part.to_owned(),
        file_name: name.to_owned(),
        size,
        problem: None,
        filed_as: None,
        filed_state: None,
    }
}

pub(in crate::app) fn stadtwerke_attachment() -> AttachmentItem {
    AttachmentItem {
        filed_as: Some(
            PathBuf::from(HOME)
                .join("Documents/Rechnungen/2026/2026-11-27 Stadtwerke Nord Abschlag Dezember.pdf"),
        ),
        filed_state: Some(HermesFileState::Filed),
        ..attachment("2", "Abschlag_2026-12.pdf", 184_000)
    }
}

pub(in crate::app) fn stadtwerke_filing() -> MailFiling {
    MailFiling {
        filed_at: Some(at(0, 14, 2)),
        automatic: Some(true),
        rule: Some(ncrs_index::RuleId::unused_in(&[])),
        rule_name: Some("Stadtwerke Nord".to_owned()),
        rule_when: "Absender der Mail: rechnung@stadtwerke-nord.example · Betreff: Abschlag"
            .to_owned(),
        recognized: Some(Recognized {
            kind: Some("Rechnung".to_owned()),
            amount: Some("122,00 €".to_owned()),
            date: Some("Abbuchung 05.12.".to_owned()),
        }),
        waiting: false,
    }
}

pub(in crate::app) fn earlier(
    number: i64,
    subject: &str,
    sent_at: SystemTime,
    file: &str,
) -> EarlierMail {
    EarlierMail {
        id: id(number),
        subject: subject.to_owned(),
        sent_at: Some(sent_at),
        account: PRIVAT.to_owned(),
        folder: INVOICES.to_owned(),
        filed_state: Some(HermesFileState::Filed),
        filed_file: Some(file.to_owned()),
        gone_since: None,
    }
}

impl MailSource for BoardSource {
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
            folder: "Entwürfe".to_owned(),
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

/// The accounts and the 23 unread mails of the boards Mailboxes and Main.
pub(in crate::app) fn all_inboxes_board() -> BoardSource {
    use HermesFileState::{Filed, Inquiry, Planned, Reading, Unread};
    let rejected = AccountState::PasswordRejected {
        since: at(0, 13, 58),
    };

    let rows = vec![
        row(1, GMAIL, "Amazon.de", "Ihre Bestellung wurde versandt", at(0, 14, 19))
            .new_mail()
            .files(0)
            .says(Unread, "", "kam um 14:19"),
        row(2, GMAIL, "DHL", "Ihre Sendung kommt heute", at(0, 14, 17))
            .new_mail()
            .files(0)
            .says(Unread, "", "kam um 14:17"),
        row(3, PRIVAT, "Hausverwaltung Kühn", "Nebenkostenabrechnung 2025", at(0, 14, 15))
            .new_mail()
            .says(Reading, "", "Text und Nebenkosten_2025.pdf kommen in den Index"),
        row(4, GMAIL, "Booking.com", "Buchungsbestätigung Lissabon", at(0, 14, 12))
            .new_mail()
            .says(Reading, "", "Text und Buchung_Lissabon.pdf kommen in den Index"),
        row(5, PRIVAT, "Stadtwerke Nord", "Ihre Abschlagsrechnung Dezember", at(0, 14, 1))
            .new_mail()
            .says(
                Filed,
                " 14:02 automatisch",
                "Mail nach Privat › Rechnungen · → ~/Documents/Rechnungen/2026 · Regel Stadtwerke Nord",
            ),
        row(6, GMAIL, "Deutsche Bahn", "Ihre Fahrkarte Hamburg – Berlin", at(0, 13, 40))
            .new_mail()
            .files(2)
            .says(
                Planned,
                "",
                "→ ~/Documents/Reisen/2026 · Regel Deutsche Bahn (mit OK, OK 1 von 3) · im Plan",
            ),
        row(7, PRIVAT, "Dr. Albers Praxis", "Befund vom 20.11.", at(0, 12, 30))
            .new_mail()
            .says(
                HermesFileState::Error,
                ": Anhang verschlüsselt, nicht lesbar",
                "Befund_2026-11-20.pdf · steht unter Lesefehler",
            ),
        row(8, GMAIL, "GitHub", "[ncrs] Your receipt for November", at(0, 11, 58))
            .new_mail()
            .says(
                Planned,
                "",
                "→ ~/Documents/Rechnungen/2026 · Regel GitHub (mit OK, OK 2 von 3) · im Plan",
            ),
        row(9, PRIVAT, "Allianz", "Ihre Beitragsrechnung", at(0, 11, 20))
            .answered()
            .new_mail()
            .says(
                Planned,
                "",
                "→ ~/Documents/Versicherung · Regel Allianz (mit OK, OK 2 von 3) · im Plan",
            ),
        row(10, PRIVAT, "Finanzamt Hamburg", "Bescheid über Einkommensteuer 2025", at(0, 8, 15))
            .new_mail()
            .says(
                Planned,
                "",
                "→ ~/Documents/Steuer/2025 · Regel Finanzamt Hamburg (mit OK, OK 0 von 3) · im Plan",
            ),
        row(11, PRIVAT, "Telekom", "Ihre Rechnung für November", at(1, 10, 5))
            .new_mail()
            .says(
                Filed,
                " automatisch",
                "Erkannt: Rechnung · 64,00 € · → ~/Documents/Rechnungen/2026 · Regel Telekom · Mail bleibt im Posteingang",
            ),
        row(12, PRIVAT, "Vodafone", "Mobilfunkrechnung 11/2026", at(2, 11, 0))
            .new_mail()
            .says(
                Planned,
                "",
                "→ ~/Documents/Rechnungen/2026 · Regel Vodafone (mit OK, OK 2 von 3) · im Plan",
            ),
        row(13, FIRMA, "Lieferant Meyer GmbH", "Mahnung RE-2026-1102", at(2, 9, 30))
            .says(
                Inquiry,
                ": passt in zwei Ziele",
                "Regel Meyer Rechnungen oder Regel Mahnungen",
            ),
        row(14, PRIVAT, "HUK-Coburg", "Kfz-Versicherung: neue Beiträge", at(4, 9, 0))
            .new_mail()
            .says(
                Planned,
                "",
                "→ ~/Documents/Versicherung · Regel HUK-Coburg (mit OK, OK 1 von 3) · im Plan",
            ),
        row(15, FIRMA, "Kunde Petersen", "Re: Angebot Wartungsvertrag", at(5, 18, 5))
            .new_mail()
            .files(0)
            .says(
                Inquiry,
                ": keine Regel passt",
                "Antwort nicht gesendet, liegt in Entwürfe",
            ),
        row(16, PRIVAT, "Sparkasse", "Kontoauszug November", at(5, 8, 0))
            .new_mail()
            .says(
                Filed,
                " automatisch",
                "→ ~/Documents/Kontoauszüge/2026 · Regel Sparkasse · Mail bleibt im Posteingang",
            ),
        row(17, GMAIL, "IKEA", "Deine Rechnung", at(6, 9, 0)).says(
            Filed,
            " von Hand",
            "→ ~/Documents/Rechnungen/2026/2026-11-21 IKEA Rechnung.pdf",
        ),
        row(18, FIRMA, "Hetzner", "Rechnung R0023318", at(6, 9, 30))
            .new_mail()
            .says(
                Filed,
                " von Hand",
                "→ ~/Documents/Rechnungen/2026/2026-11-21 Hetzner Rechnung R0023318.pdf",
            ),
        row(19, PRIVAT, "ADAC", "Mitgliedsbeitrag 2027", at(7, 9, 0))
            .new_mail()
            .says(
                Filed,
                " von Hand",
                "→ ~/Documents/Rechnungen/2026/2026-11-20 ADAC Beitrag 2027.pdf",
            ),
        row(20, GMAIL, "Lufthansa", "Ihre Rechnung LH 2911", at(9, 9, 0)).says(
            Filed,
            " von Hand",
            "→ ~/Documents/Reisen/2026/2026-11-18 Lufthansa LH 2911.pdf",
        ),
        row(21, PRIVAT, "Techniker Krankenkasse", "Ihre Beitragsbescheinigung", at(12, 9, 0))
            .new_mail()
            .says(
                Filed,
                " von Hand",
                "→ ~/Documents/Versicherung/2026-11-15 TK Beitragsbescheinigung.pdf",
            ),
    ];

    let mut source = BoardSource {
        boxes: vec![
            mailbox(PRIVAT, "Privat", "Outlook", 14, AccountState::Ready),
            mailbox(GMAIL, "Gmail", "Gmail", 6, AccountState::Ready),
            mailbox(FIRMA, "Firma", "IMAP", 3, rejected),
        ],
        ..BoardSource::default()
    };
    for mut item in rows.iter().map(Row::item) {
        if item.id == id(5) {
            item.folder = INVOICES.to_owned();
        }
        source
            .items
            .entry((item.account.clone(), INBOX.to_owned()))
            .or_default()
            .push(item);
    }
    let mut stadtwerke = body(
        5,
        "Stadtwerke Nord <rechnung@stadtwerke-nord.example>",
        "privat@outlook.de",
        "Sehr geehrte Kundin, sehr geehrter Kunde,\n\nanbei erhalten Sie Ihre Abschlagsrechnung für Dezember 2026.\n\nAbschlag Strom und Gas: 122,00 €\nAbbuchung am 05.12.2026 per Lastschrift, Konto endet auf 4471\n\nDie Rechnung liegt als PDF im Anhang.\n\nFreundliche Grüße\nIhre Stadtwerke Nord · Kundenservice",
        vec![stadtwerke_attachment()],
        at(0, 14, 1),
    );
    stadtwerke.filing = Some(stadtwerke_filing());
    stadtwerke.remote_images = 2;
    source.bodies.insert(id(5), stadtwerke);
    source
}

pub(in crate::app) const THREE_ACCOUNTS: &str = "\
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

/// The board MailView: the Stadtwerke mail with 4 blocked images and the 17 mails before it, and
/// the mail of Kunde Petersen that waits for the user.
pub(in crate::app) fn reading_board() -> BoardSource {
    let mut source = all_inboxes_board();
    if let Some(read) = source.bodies.get_mut(&id(5)) {
        read.remote_images = 4;
        read.text = "Sehr geehrte Damen und Herren,\n\nanbei erhalten Sie Ihre Abschlagsrechnung für Dezember 2026 als PDF. Der Betrag von 122,00 € wird am 05.12.2026 per Lastschrift von Ihrem Konto abgebucht. Sie müssen nichts weiter tun.\n\nIhre Abschläge im Dezember\n\nStrom, Zähler 4471 0093                      68,00 €\nGas, Zähler 9910 2280                        54,00 €\nSumme                                       122,00 €\n\nKundennummer 300 118 442 · Vertragskonto 8 1104 2290 · Lieferstelle Am Lindenhof 12, 22301 Hamburg\n\nGut zu wissen\n\nZum Jahreswechsel lesen wir Ihre Zähler ab. Wenn Sie den Zählerstand lieber selbst melden, geht das bis zum 08.01.2027 im Kundenportal. Ihre Jahresabrechnung erhalten Sie danach wie gewohnt per Mail.\n\nFragen? Antworten Sie einfach auf diese Mail oder rufen Sie uns an: 040 555 0100.\n\nMit freundlichen Grüßen\nIhre Stadtwerke Nord · Kundenservice".to_owned();
        let months = [
            (24, "November", "2026-11-04", 23),
            (25, "Oktober", "2026-10-04", 54),
            (26, "September", "2026-09-04", 84),
            (27, "August", "2026-08-04", 115),
            (28, "Juli", "2026-07-04", 146),
            (29, "Juni", "2026-06-04", 176),
            (30, "Mai", "2026-05-04", 207),
            (31, "April", "2026-04-04", 237),
            (32, "März", "2026-03-04", 268),
            (33, "Februar", "2026-02-04", 296),
        ];
        for (number, month, stamp, days) in months {
            read.earlier.push(earlier(
                number,
                &format!("Ihre Abschlagsrechnung {month}"),
                at(days, 9, 0),
                &format!("{stamp} Stadtwerke Nord Abschlag {month}.pdf"),
            ));
        }
        read.earlier.push(earlier(
            34,
            "Ihre Jahresabrechnung 2025",
            at(319, 9, 0),
            "2026-01-12 Stadtwerke Nord Jahresabrechnung 2025.pdf",
        ));
        read.earlier.push(earlier(
            35,
            "Ihre Abschlagsrechnung Januar",
            at(327, 9, 0),
            "2026-01-04 Stadtwerke Nord Abschlag Januar.pdf",
        ));
        let mut gone = earlier(
            36,
            "Ihre Abschlagsrechnung Dezember",
            at(358, 9, 0),
            "2025-12-04 Stadtwerke Nord Abschlag Dezember.pdf",
        );
        gone.gone_since = Some(at(260, 9, 0));
        read.earlier.push(gone);
        for (number, month, stamp, days) in [
            (37, "November", "2025-11-04", 388),
            (38, "Oktober", "2025-10-04", 419),
            (39, "September", "2025-09-04", 449),
            (40, "August", "2025-08-04", 480),
        ] {
            read.earlier.push(earlier(
                number,
                &format!("Ihre Abschlagsrechnung {month}"),
                at(days, 9, 0),
                &format!("{stamp} Stadtwerke Nord Abschlag {month}.pdf"),
            ));
        }
    }
    let waiting = |file: AttachmentItem| AttachmentItem {
        filed_state: Some(HermesFileState::Inquiry),
        ..file
    };
    let mut petersen = body(
        15,
        "Kunde Petersen <einkauf@petersen-technik.example>",
        "rechnungen@firma.example",
        "Guten Tag,\n\nanbei das unterschriebene Angebot zurück, dazu unser Wartungsplan für 2027 und die Liste der Standorte. Bitte bestätigen Sie uns kurz den Starttermin.\n\nViele Grüße\nJens Petersen · Petersen Technik",
        vec![
            waiting(attachment("2", "Angebot_unterschrieben.pdf", 1_200_000)),
            waiting(attachment("3", "Wartungsplan_2027.xlsx", 38_000)),
            waiting(attachment("4", "Standorte_Petersen.pdf", 214_000)),
        ],
        at(5, 18, 5),
    );
    petersen.filing = Some(MailFiling {
        waiting: true,
        recognized: Some(Recognized {
            kind: Some("Vertrag".to_owned()),
            amount: Some("Wartungsvertrag".to_owned()),
            date: Some("Kunde Petersen".to_owned()),
        }),
        ..MailFiling::default()
    });
    source.bodies.insert(id(15), petersen);
    source
}

//! A mail source without a server: the mailboxes, mails and bodies are written down here, the
//! calls that change something are noted, and the messages are fed by hand.

#![allow(
    dead_code,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::too_many_arguments,
    clippy::unwrap_in_result,
    reason = "test support: each test file uses some of it; a failing unwrap is the signal"
)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use iced::futures::stream::BoxStream;
use iced::futures::StreamExt as _;
use ncrs_i18n::Language;
use ncrs_index::DocumentId;
use ncrs_mail_view::{
    list_job, open, run_job, update, AccountState, Action, AddressHint, AttachmentItem,
    AttachmentProblem, Ctx, FilingFacts, FilingSuggestion, Job, MailBody, MailEvent, MailItem,
    MailRef, MailSource, Mailbox, Message, RowEntry, Scope, SourceError, State,
};
use ncrs_ui_kit::hermes_state::HermesFileState;
use ncrs_ui_kit::page::keys::{PageKey, Step};
use ncrs_ui_kit::page::list_page::PageMessage;

pub const PRIVAT: &str = "privat";
pub const GMAIL: &str = "gmail";
pub const FIRMA: &str = "firma";
pub const INBOX: &str = "INBOX";
pub const INVOICES: &str = "Rechnungen";

const SENDERS_AND_SUBJECTS: [(&str, &str); 12] = [
    ("Stadtwerke Nord", "Ihre Abschlagsrechnung Dezember"),
    ("Telekom", "Ihre Rechnung für November"),
    (
        "Sparkasse Hamburg",
        "Kontoauszug Oktober liegt für Sie bereit",
    ),
    (
        "Dr. Albers Praxis",
        "Befund und Rückruf: bitte Termin für Übermorgen bestätigen",
    ),
    ("Vodafone", "Ihre Vodafone-Rechnung ist da"),
    ("Allianz", "Ihre Beitragsrechnung"),
    ("Steuerbüro Lange", "Rückfragen zur Steuererklärung 2025"),
    ("Hetzner", "Rechnung R0023318"),
    (
        "Deutsche Bahn",
        "Ihre Buchungsbestätigung: Hamburg – München",
    ),
    ("GitHub", "[ncrs] Your receipt for November"),
    ("Finanzamt Hamburg", "Bescheid über Einkommensteuer"),
    (
        "Kunde Petersen",
        "Re: Angebot Wartungsvertrag für die Anlagen in Halle 2, bitte um schnelle Rückmeldung",
    ),
];

pub fn now() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_795_785_600)
}

pub fn since() -> SystemTime {
    now() - Duration::from_secs(2 * 365 * 86_400)
}

pub fn id(number: i64) -> DocumentId {
    DocumentId::from_number(number)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Call {
    Delete(MailRef),
    Move(MailRef, String),
    Seen(MailRef),
    Restore(MailRef, Option<String>),
}

#[derive(Debug)]
pub struct Fake {
    pub boxes: Vec<Mailbox>,
    pub items: HashMap<(String, String), Vec<MailItem>>,
    pub calls: Mutex<Vec<Call>>,
    pub delete_error: Mutex<Option<SourceError>>,
    pub sent: Mutex<Vec<ncrs_mail::Outgoing>>,
    pub drafts: Mutex<Vec<ncrs_mail::Outgoing>>,
    pub send_failure: Mutex<Option<ncrs_mail::SendFailure>>,
    pub contacts: Vec<AddressHint>,
    /// Names every attachment of every mail this way, as a hostile sender would.
    pub attachment_name: Mutex<Option<String>>,
    /// What the filing would answer: one rule per mail, as the plan of its folder says.
    pub suggestions: Mutex<Vec<FilingSuggestion>>,
}

fn mailbox(
    account: &str,
    label: &str,
    address: &str,
    folder: &str,
    folder_label: &str,
    is_inbox: bool,
    counts: (usize, usize),
    state: AccountState,
) -> Mailbox {
    Mailbox {
        account: account.to_owned(),
        account_label: label.to_owned(),
        address: address.to_owned(),
        provider: match account {
            GMAIL => "Gmail",
            FIRMA => "IMAP",
            _ => "Outlook",
        }
        .to_owned(),
        folder: folder.to_owned(),
        folder_label: folder_label.to_owned(),
        is_inbox,
        total: counts.0,
        unread: counts.1,
        state,
    }
}

fn item(account: &str, label: &str, folder: &str, number: i64, age_hours: u64) -> MailItem {
    let (sender, subject) = SENDERS_AND_SUBJECTS[(number as usize) % SENDERS_AND_SUBJECTS.len()];
    let place = number as usize;
    let sent_at = now() - Duration::from_secs(age_hours * 3_600);
    let (status, note, detail) = hermes_of(kind_of(sender), sent_at);
    MailItem {
        id: id(number),
        account: account.to_owned(),
        account_label: label.to_owned(),
        folder: folder.to_owned(),
        sender: sender.to_owned(),
        subject: subject.to_owned(),
        sent_at: Some(sent_at),
        unread: place.is_multiple_of(7),
        answered: place.is_multiple_of(11),
        attachments: attachments_of(kind_of(sender)).len() as u32,
        gone_since: None,
        note: note.to_owned(),
        detail,
        status: Some(status),
    }
}

/// What Hermes says about the mails of a sender, from the Mailboxes board: the state and the
/// words behind its state word come from here and nowhere else, so they never contradict.
fn hermes_of(kind: usize, sent_at: SystemTime) -> (HermesFileState, &'static str, String) {
    let clock = ncrs_ui_kit::format::clock_minutes(Some(sent_at));
    match kind {
        0 => (
            HermesFileState::Filed,
            "",
            "Regel Stadtwerke Nord → ~/Documents/Rechnungen/2026 · Mail nach Privat › Rechnungen"
                .to_owned(),
        ),
        1 => (
            HermesFileState::Filed,
            "",
            "Erkannt: Rechnung · 64,00 € · Regel Telekom → ~/Documents/Rechnungen/2026 · Mail bleibt im Posteingang"
                .to_owned(),
        ),
        2 => (
            HermesFileState::Filed,
            "",
            "Regel Sparkasse → ~/Documents/Kontoauszüge/2026 · Mail bleibt im Posteingang"
                .to_owned(),
        ),
        3 => (
            HermesFileState::Error,
            ": Anhang verschlüsselt, nicht lesbar",
            "Befund_2026-11-20.pdf · steht unter Lesefehler"
                .to_owned(),
        ),
        4 => (
            HermesFileState::Planned,
            "",
            "Regel Vodafone (mit OK, OK 2 von 3) → ~/Documents/Rechnungen/2026 · im Plan"
                .to_owned(),
        ),
        5 => (
            HermesFileState::Planned,
            "",
            "Regel Allianz (mit OK, OK 2 von 3) → ~/Documents/Versicherung · im Plan".to_owned(),
        ),
        6 => (HermesFileState::Unread, "", format!("kam um {clock}")),
        7 => (
            HermesFileState::Filed,
            "",
            "→ ~/Documents/Rechnungen/2026/2026-11-21 Hetzner Rechnung R0023318.pdf".to_owned(),
        ),
        8 => (
            HermesFileState::Planned,
            "",
            "Regel Deutsche Bahn (mit OK, OK 1 von 3) → ~/Documents/Reisen/2026 · im Plan"
                .to_owned(),
        ),
        9 => (
            HermesFileState::Reading,
            "",
            "Text kommt in den Index".to_owned(),
        ),
        10 => (
            HermesFileState::Planned,
            "",
            "Regel Finanzamt Hamburg (mit OK, OK 0 von 3) → ~/Documents/Steuer/2025 · im Plan"
                .to_owned(),
        ),
        _ => (
            HermesFileState::Inquiry,
            ": keine Regel passt",
            "Antwort nicht gesendet, liegt in Entwürfe".to_owned(),
        ),
    }
}

const BODIES: [&str; 12] = [
    "Sehr geehrte Kundin, sehr geehrter Kunde,\n\nanbei erhalten Sie Ihre Abschlagsrechnung für Dezember 2026.\nAbschlag Strom und Gas: 122,00 €\nAbbuchung am 05.12.2026 per Lastschrift.\n\nDie Rechnung liegt als PDF im Anhang.\n\nFreundliche Grüße\nIhre Stadtwerke Nord · Kundenservice",
    "Guten Tag,\n\nIhre Rechnung für November ist da: 64,00 € für Mobilfunk und Internet.\nDer Betrag wird zum 03.12. von Ihrem Konto abgebucht.\n\nIhre Telekom",
    "Guten Tag,\n\nIhr Kontoauszug für Oktober 2026 liegt im Postfach bereit und ist als PDF angehängt.\n\nIhre Sparkasse Hamburg",
    "Guten Tag,\n\nder Befund vom 20.11. liegt vor. Bitte rufen Sie uns an oder bestätigen Sie den Termin am Donnerstag um 9:30 Uhr.\n\nDer Befund ist verschlüsselt, das Passwort nennen wir Ihnen am Telefon.\n\nPraxis Dr. Albers",
    "Hallo,\n\nIhre Vodafone-Rechnung für November steht in MeinVodafone bereit. Betrag: 39,99 €.\n\nIhr Vodafone-Team",
    "Sehr geehrte Damen und Herren,\n\nanbei die Beitragsrechnung für Ihre Hausratversicherung, fällig zum 01.01.2027: 212,40 €.\n\nAllianz Versicherung",
    "Guten Tag Herr Marc,\n\nfür die Steuererklärung 2025 fehlen uns noch zwei Belege:\n- Spendenbescheinigung Tierhilfe\n- Nachweis Fahrtkosten\n\nKönnen Sie die bis Freitag schicken?\n\nViele Grüße\nSteuerbüro Lange",
    "Hello,\n\nyour invoice R0023318 for the server in Falkenstein is attached.\nAmount: 5,83 € incl. VAT.\n\nHetzner Online GmbH",
    "Guten Tag,\n\nIhre Buchung Hamburg – München am 12.12. ist bestätigt. Ticket und Bahncard-Übersicht finden Sie im Anhang.\n\nDeutsche Bahn",
    "Thanks for your payment!\n\nYour receipt for November: $4.00 for GitHub Pro.\n\nGitHub",
    "Bescheid über Einkommensteuer 2025 vom 24.11.2026. Der Bescheid ist als PDF angehängt. Einspruch ist innerhalb eines Monats möglich.\n\nFinanzamt Hamburg",
    "Hallo Marc,\n\nwir hatten über den Wartungsvertrag für die Anlagen in Halle 2 gesprochen. Können Sie uns bis Freitag ein Angebot schicken? Die Prüfung läuft ab Januar.\n\nViele Grüße\nPetersen",
];

fn kind_of(sender: &str) -> usize {
    SENDERS_AND_SUBJECTS
        .iter()
        .position(|(name, _)| *name == sender)
        .unwrap_or_default()
}

fn pdf(part: &str, name: &str, size: u64) -> AttachmentItem {
    AttachmentItem {
        part: part.to_owned(),
        file_name: name.to_owned(),
        size,
        problem: None,
        filed_as: None,
        filed_state: None,
    }
}

fn attachments_of(kind: usize) -> Vec<AttachmentItem> {
    match kind {
        0 => vec![AttachmentItem {
            filed_as: Some(PathBuf::from(
                "/Users/marc/Documents/Rechnungen/2026/2026-11-27 Stadtwerke Nord Abschlag Dezember.pdf",
            )),
            filed_state: Some(HermesFileState::Filed),
            ..pdf("2", "Abschlag_2026-12.pdf", 184_000)
        }],
        1 => vec![pdf("2", "Rechnung_2026-11.pdf", 121_000)],
        2 => vec![pdf("2", "Kontoauszug_2026-10.pdf", 98_000)],
        3 => vec![AttachmentItem {
            problem: Some(AttachmentProblem::Encrypted),
            ..pdf("2", "Befund_2026-11-20.pdf", 91_000)
        }],
        5 => vec![pdf("2", "Beitragsrechnung_2027.pdf", 77_000)],
        7 => vec![pdf("2", "R0023318.pdf", 43_000)],
        8 => vec![
            pdf("2", "Buchung.pdf", 52_000),
            pdf("3", "Bahncard Übersicht.pdf", 33_000),
        ],
        10 => vec![pdf("2", "Bescheid_2025.pdf", 210_000)],
        _ => Vec::new(),
    }
}

fn body_of(item: &MailItem) -> MailBody {
    let kind = kind_of(&item.sender);
    MailBody {
        id: item.id,
        from: format!("{} <kontakt@example.test>", item.sender),
        to: "privat@outlook.de".to_owned(),
        text: BODIES.get(kind).copied().unwrap_or_default().to_owned(),
        attachments: attachments_of(kind),
        message_id: Some(format!("<mail-{}@example.test>", item.id.number())),
        references: Vec::new(),
        sent_at: item.sent_at,
        filing: (kind == 0).then(|| ncrs_mail_view::MailFiling {
            filed_at: Some(now()),
            automatic: Some(true),
            rule: None,
            rule_name: Some("Stadtwerke".to_owned()),
            rule_when: "Absender der Mail: rechnung@stadtwerke.example".to_owned(),
            recognized: Some(ncrs_mail_view::Recognized {
                kind: Some("Rechnung".to_owned()),
                amount: Some("122,00 EUR".to_owned()),
                date: None,
            }),
            waiting: false,
        }),
        earlier: if kind == 0 {
            vec![
                ncrs_mail_view::EarlierMail {
                    id: id(24),
                    subject: "Ihre Abschlagsrechnung November".to_owned(),
                    sent_at: Some(now() - Duration::from_secs(30 * 24 * 3_600)),
                    account: PRIVAT.to_owned(),
                    folder: INVOICES.to_owned(),
                    filed_state: Some(ncrs_ui_kit::hermes_state::HermesFileState::Filed),
                    filed_file: Some("Abschlag.pdf".to_owned()),
                    gone_since: None,
                },
                ncrs_mail_view::EarlierMail {
                    id: id(36),
                    subject: "Ihre Abschlagsrechnung Oktober".to_owned(),
                    sent_at: Some(now() - Duration::from_secs(60 * 24 * 3_600)),
                    account: PRIVAT.to_owned(),
                    folder: INVOICES.to_owned(),
                    filed_state: Some(ncrs_ui_kit::hermes_state::HermesFileState::Filed),
                    filed_file: Some("Abschlag.pdf".to_owned()),
                    gone_since: None,
                },
                ncrs_mail_view::EarlierMail {
                    id: id(48),
                    subject: "Jahresabrechnung 2025".to_owned(),
                    sent_at: Some(now() - Duration::from_secs(150 * 24 * 3_600)),
                    account: PRIVAT.to_owned(),
                    folder: INVOICES.to_owned(),
                    filed_state: Some(ncrs_ui_kit::hermes_state::HermesFileState::Filed),
                    filed_file: Some("Abschlag.pdf".to_owned()),
                    gone_since: None,
                },
            ]
        } else {
            Vec::new()
        },
        source_text: String::new(),
        remote_images: if kind == 0 { 3 } else { 0 },
    }
}

impl Fake {
    /// Privat (Outlook, seven folders in the real world, three here), Gmail with labels, and
    /// Firma whose password the server rejected. 45 + 18 + 5 mails; mail 40 of Privat is gone
    /// from the server.
    pub fn crowded() -> Self {
        let rejected = AccountState::PasswordRejected {
            since: now() - Duration::from_secs(22 * 60),
        };
        let ready = AccountState::Ready;
        let boxes = vec![
            mailbox(
                PRIVAT,
                "Privat",
                "privat@outlook.de",
                INBOX,
                "Posteingang",
                true,
                (2_876, 14),
                ready.clone(),
            ),
            mailbox(
                PRIVAT,
                "Privat",
                "privat@outlook.de",
                INVOICES,
                "Rechnungen",
                false,
                (12, 0),
                ready.clone(),
            ),
            mailbox(
                PRIVAT,
                "Privat",
                "privat@outlook.de",
                "Sent",
                "Gesendet",
                false,
                (30, 0),
                ready.clone(),
            ),
            mailbox(
                GMAIL,
                "Gmail",
                "name.privat@gmail.com",
                INBOX,
                "Posteingang",
                true,
                (2_204, 6),
                ready.clone(),
            ),
            mailbox(
                GMAIL,
                "Gmail",
                "name.privat@gmail.com",
                "Familie",
                "Familie",
                false,
                (9, 0),
                ready.clone(),
            ),
            mailbox(
                GMAIL,
                "Gmail",
                "name.privat@gmail.com",
                "Reisen",
                "Reisen",
                false,
                (4, 0),
                ready,
            ),
            mailbox(
                FIRMA,
                "Firma",
                "rechnungen@firma.example",
                INBOX,
                "Posteingang",
                true,
                (640, 3),
                rejected,
            ),
        ];
        let mut items: HashMap<(String, String), Vec<MailItem>> = HashMap::new();
        let mut privat: Vec<MailItem> = (1..=45)
            .map(|number| item(PRIVAT, "Privat", INBOX, number, number as u64 * 7))
            .collect();
        if let Some(gone) = privat.iter_mut().find(|mail| mail.id == id(40)) {
            gone.gone_since = Some(now() - Duration::from_secs(40 * 86_400));
        }
        items.insert((PRIVAT.to_owned(), INBOX.to_owned()), privat);
        items.insert(
            (PRIVAT.to_owned(), INVOICES.to_owned()),
            (60..=63)
                .map(|number| item(PRIVAT, "Privat", INVOICES, number, number as u64 * 5))
                .collect(),
        );
        items.insert(
            (GMAIL.to_owned(), INBOX.to_owned()),
            (101..=118)
                .map(|number| item(GMAIL, "Gmail", INBOX, number, (number as u64 - 100) * 9 + 3))
                .collect(),
        );
        items.insert(
            (FIRMA.to_owned(), INBOX.to_owned()),
            (201..=205)
                .map(|number| item(FIRMA, "Firma", INBOX, number, (number as u64 - 200) * 30))
                .collect(),
        );
        Self {
            boxes,
            items,
            calls: Mutex::new(Vec::new()),
            delete_error: Mutex::new(None),
            sent: Mutex::new(Vec::new()),
            drafts: Mutex::new(Vec::new()),
            send_failure: Mutex::new(None),
            attachment_name: Mutex::new(None),
            suggestions: Mutex::new(Vec::new()),
            contacts: vec![AddressHint {
                name: "Steuerbüro Lange".to_owned(),
                address: "kanzlei@lange.example".to_owned(),
                mails: 14,
            }],
        }
    }

    pub fn calls(&self) -> Vec<Call> {
        self.calls.lock().unwrap().clone()
    }
}

impl MailSource for Fake {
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
        self.items
            .values()
            .flatten()
            .find(|candidate| candidate.id == mail)
            .map(body_of)
            .map(|mut body| {
                if let Some(name) = self.attachment_name.lock().unwrap().clone() {
                    for attachment in &mut body.attachments {
                        attachment.file_name = name.clone();
                    }
                }
                body
            })
            .ok_or(SourceError::NotFound)
    }

    fn fetch_attachment(
        &self,
        _mail: &MailRef,
        part: &str,
        folder: &Path,
    ) -> Result<PathBuf, SourceError> {
        Ok(folder.join(part))
    }

    fn delete(&self, mail: &MailRef) -> Result<(), SourceError> {
        if let Some(error) = self.delete_error.lock().unwrap().clone() {
            return Err(error);
        }
        self.calls.lock().unwrap().push(Call::Delete(mail.clone()));
        Ok(())
    }

    fn move_to(&self, mail: &MailRef, folder: &str) -> Result<(), SourceError> {
        self.calls
            .lock()
            .unwrap()
            .push(Call::Move(mail.clone(), folder.to_owned()));
        Ok(())
    }

    fn restore(&self, mail: &MailRef, now_in: Option<&str>) -> Result<(), SourceError> {
        self.calls
            .lock()
            .unwrap()
            .push(Call::Restore(mail.clone(), now_in.map(str::to_owned)));
        Ok(())
    }

    fn mark_seen(&self, mail: &MailRef) -> Result<(), SourceError> {
        self.calls.lock().unwrap().push(Call::Seen(mail.clone()));
        Ok(())
    }

    fn suggest_filing(
        &self,
        mails: &[MailRef],
        _facts: &FilingFacts,
    ) -> Result<Vec<FilingSuggestion>, SourceError> {
        Ok(self
            .suggestions
            .lock()
            .unwrap()
            .iter()
            .filter(|suggestion| mails.iter().any(|mail| mail.id == suggestion.mail))
            .cloned()
            .collect())
    }

    fn watch(&self, _account: &str, _folder: &str) -> BoxStream<'static, MailEvent> {
        iced::futures::stream::empty().boxed()
    }

    fn send(
        &self,
        outgoing: &ncrs_mail::Outgoing,
        progress: &mut (dyn FnMut(u64, u64) + Send),
    ) -> Result<ncrs_mail::Sent, ncrs_mail::NotSent> {
        progress(1, 2);
        progress(2, 2);
        if let Some(failure) = self.send_failure.lock().unwrap().clone() {
            return Err(ncrs_mail::NotSent {
                failure,
                draft: Some(a_draft(1)),
            });
        }
        self.sent.lock().unwrap().push(outgoing.clone());
        Ok(ncrs_mail::Sent {
            at: 1_790_000_100,
            sent_folder: Some("Sent".to_owned()),
        })
    }

    fn save_draft(
        &self,
        outgoing: &ncrs_mail::Outgoing,
    ) -> Result<ncrs_mail::DraftRef, SourceError> {
        let mut drafts = self.drafts.lock().unwrap();
        drafts.push(outgoing.clone());
        Ok(a_draft(drafts.len()))
    }

    fn address_suggestions(&self, prefix: &str) -> Result<Vec<AddressHint>, SourceError> {
        Ok(self
            .contacts
            .iter()
            .filter(|hint| {
                hint.name.to_lowercase().contains(&prefix.to_lowercase())
                    || hint.address.contains(prefix)
            })
            .cloned()
            .collect())
    }
}

pub fn ctx_of(fake: &Arc<Fake>) -> Ctx {
    let source: Arc<dyn MailSource> = Arc::clone(fake) as Arc<dyn MailSource>;
    let mut ctx = Ctx::new(Language::German, source);
    ctx.now = now();
    ctx.since = since();
    ctx.home = std::path::PathBuf::from(ncrs_ui_kit::snapshot_support::native_separators(
        "/Users/marc",
    ));
    ctx
}

pub fn send(state: &mut State, message: Message, ctx: &Ctx) -> Vec<Action> {
    update(state, message, ctx).1
}

pub const UP: PageKey = PageKey::Move(Step::Up);
pub const DOWN: PageKey = PageKey::Move(Step::Down);
pub const TAB: PageKey = PageKey::NextStop { back: false };
pub const BACK_TAB: PageKey = PageKey::NextStop { back: true };

pub fn key(state: &mut State, pressed: PageKey, ctx: &Ctx) -> Vec<Action> {
    send(state, Message::key(pressed), ctx)
}

/// A click on the row of the mail at `place` of the list.
pub fn press_row(state: &mut State, place: usize, ctx: &Ctx) {
    let mail = state.items()[place].id;
    send(state, Message::Page(PageMessage::Pressed(mail)), ctx);
}

/// A click on `entry` of the menu that is open.
pub fn pick_entry(state: &mut State, entry: RowEntry, ctx: &Ctx) -> Vec<Action> {
    let place = state
        .page()
        .menu()
        .unwrap()
        .groups()
        .iter()
        .flatten()
        .position(
            |item| matches!(item.message, Some(Message::OnRow(offered, _)) if offered == entry),
        )
        .unwrap();
    send(state, Message::Page(PageMessage::MenuPressed(place)), ctx)
}

pub fn marked(state: &State) -> Vec<DocumentId> {
    let mails = state.items().iter().map(|mail| mail.id);
    mails.filter(|mail| state.is_marked(*mail)).collect()
}

pub fn place(state: &State) -> usize {
    state.current_place().unwrap()
}

/// Runs the job on the fake and feeds the answer back, as the worker of the tab does.
pub fn answer(state: &mut State, job: Job, fake: &Arc<Fake>, ctx: &Ctx) -> Vec<Action> {
    let message = run_job(fake.as_ref(), job);
    send(state, message, ctx)
}

/// The tab on `scope` with its mailboxes and list read, the cursor on the first mail and its
/// text read.
pub fn tab_on(scope: Scope, fake: &Arc<Fake>) -> (State, Ctx) {
    let ctx = ctx_of(fake);
    let (mut state, _task) = open(scope, &ctx);
    answer(&mut state, Job::Boxes, fake, &ctx);
    let job = list_job(&state);
    answer(&mut state, job, fake, &ctx);
    read_current(&mut state, fake, &ctx);
    (state, ctx)
}

pub fn read_current(state: &mut State, fake: &Arc<Fake>, ctx: &Ctx) {
    if let Some(current) = state.current() {
        let job = Job::Body(current.id);
        answer(state, job, fake, ctx);
    }
}

pub fn all_inboxes(fake: &Arc<Fake>) -> (State, Ctx) {
    tab_on(Scope::AllInboxes, fake)
}

pub fn index_of(state: &State, number: i64) -> usize {
    state
        .items()
        .iter()
        .position(|mail| mail.id == id(number))
        .unwrap()
}

/// Puts the cursor on mail `number` and reads its text.
pub fn go_to(state: &mut State, number: i64, fake: &Arc<Fake>, ctx: &Ctx) {
    press_row(state, index_of(state, number), ctx);
    read_current(state, fake, ctx);
}

/// The draft the server holds after the `number`th save.
pub fn a_draft(number: usize) -> ncrs_mail::DraftRef {
    ncrs_mail::DraftRef {
        folder: "Drafts".to_owned(),
        message_id: format!("draft-{number}@example.test"),
    }
}

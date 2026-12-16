//! The board "Watch": the mail plan of all inboxes with its eight mails, the targets as a tree,
//! the account that is locked out, and the rule that asks to run by itself.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use chrono::Utc;
use ncrs_filing::sorting::{AttachmentRow, MailPlanRow, RowPlace, RowState, Taken};
use ncrs_filing_view::{BlockedAccount, MailSession};
use ncrs_index::{
    Condition, ConditionKind, ContentHash, DocumentFields, DocumentId, Index, MailFacts, MailPlace,
    RuleConditions, RuleId, RuleMail, RuleOrigin, RuleSpec, RuleStage, TargetId,
};
use ncrs_intake::{MailSortSource, SortTarget};

use super::acceptance_a::{self as board, BoardClock};
use super::acceptance_c::local;
use crate::app::*;

const RULE_NAMES: [&str; 11] = [
    "Vodafone",
    "Allianz",
    "HUK-Coburg",
    "Finanzamt Hamburg",
    "Deutsche Bahn",
    "GitHub",
    "Meyer Rechnungen",
    "Mahnungen",
    "Stadtwerke Nord",
    "Telekom",
    "Sparkasse",
];
const TARGETS: [(&str, &str, &str); 7] = [
    ("t1", "Rechnungen", "Documents/Rechnungen"),
    ("t2", "Gehalt", "Documents/Gehalt"),
    ("t3", "Versicherung", "Documents/Versicherung"),
    ("t4", "Steuer", "Documents/Steuer"),
    ("t5", "Reisen", "Documents/Reisen"),
    ("t6", "Firma Rechnungen", "Firma/Rechnungen"),
    ("t7", "Firma Offen", "Firma/Offen"),
];

fn target(number: usize) -> TargetId {
    TargetId::new(TARGETS[number - 1].0).unwrap()
}

fn rule_ids() -> Vec<RuleId> {
    let dir = tempfile::tempdir().unwrap();
    let mut index = Index::create_plain(&dir.path().join("index.db")).unwrap();
    (0..RULE_NAMES.len())
        .map(|at| {
            let spec = RuleSpec {
                name: Some(format!("rule {at}")),
                conditions: RuleConditions::all_of(vec![Condition::new(
                    ConditionKind::Substring,
                    format!("rule {at}"),
                )]),
                extract_number: None,
                extract_date: None,
                extract_amount: None,
                kind: None,
                tags: BTreeSet::new(),
                filing_pattern: "x".to_owned(),
                confirmed: true,
                enabled: true,
            };
            index
                .create_rule_in(&spec, RuleOrigin::default(), &target(1))
                .unwrap()
        })
        .collect()
}

fn fields(kind: &str, number: Option<&str>, date: Option<(u32, u32)>) -> DocumentFields {
    DocumentFields {
        kind: Some(kind.to_owned()),
        number: number.map(str::to_owned),
        date: date.and_then(|(month, day)| chrono::NaiveDate::from_ymd_opt(2026, month, day)),
        ..DocumentFields::default()
    }
}

fn place(rule: RuleId, to: usize, relative: &str, fields: DocumentFields) -> RowPlace {
    RowPlace {
        target: target(to),
        rule,
        relative: PathBuf::from(relative),
        fields,
    }
}

fn attachment(number: i64, name: &str, state: RowState) -> AttachmentRow {
    AttachmentRow {
        document: DocumentId::from_number(1000 + number),
        part: "2".to_owned(),
        file_name: name.to_owned(),
        hash: ContentHash([u8::try_from(number).unwrap(); 32]),
        state,
    }
}

struct Mail<'a> {
    number: i64,
    account: &'a str,
    from: &'a str,
    subject: &'a str,
    sent: (u32, u32, u32, u32),
    rule: Option<RuleId>,
    folder: Option<&'a str>,
    stage: RuleStage,
    oks: u32,
    attachments: Vec<AttachmentRow>,
}

fn plan_row(mail: Mail<'_>) -> MailPlanRow {
    let (month, day, hour, minute) = mail.sent;
    MailPlanRow {
        mail: board::id(mail.number),
        place: MailPlace {
            account: mail.account.to_owned(),
            folder: "INBOX".to_owned(),
            uidvalidity: 1,
            uid: u32::try_from(mail.number).unwrap(),
        },
        facts: MailFacts {
            account: mail.account.to_owned(),
            folder: "INBOX".to_owned(),
            from: mail.from.to_owned(),
            subject: mail.subject.to_owned(),
            attachment_name: None,
        },
        sent_at: local(month, day, hour, minute).map(chrono::DateTime::<Utc>::from),
        unread: mail.from != "Allianz",
        answered: false,
        rule: mail.rule,
        rule_mail: RuleMail {
            move_to_folder: mail.folder.map(str::to_owned),
            stage: mail.stage,
            unchanged_oks: mail.oks,
        },
        attachments: mail.attachments,
    }
}

/// The names a folder holds already: the ones the board names, then `more` older ones named
/// after `words` (sender and kind of the document) over the first `months` months of `year`.
fn crowded(names: &[&str], more: usize, words: &[&str], year: u32, months: usize) -> Vec<String> {
    names
        .iter()
        .map(|name| (*name).to_owned())
        .chain((0..more).filter_map(|number| {
            let word = words.get(number.checked_rem(words.len())?)?;
            Some(format!(
                "{year}-{:02}-{:02} {word}.pdf",
                number.checked_rem(months)? + 1,
                number.div_euclid(months) + 3
            ))
        }))
        .collect()
}

/// The plan of the board: six mails for the OK, two that wait, three rules that run by themselves.
pub(in crate::app) fn watch_session() -> MailSession {
    let rules = rule_ids();
    let (privat, gmail, firma) = (board::PRIVAT, board::GMAIL, board::FIRMA);
    let accounts = vec![
        (privat.to_owned(), "Privat".to_owned()),
        (gmail.to_owned(), "Gmail".to_owned()),
        (firma.to_owned(), "Firma".to_owned()),
    ];
    let source = MailSortSource {
        account: privat.to_owned(),
        folder: "INBOX".to_owned(),
        include: "*.pdf".to_owned(),
        exclude: String::new(),
        targets: [1, 3, 4, 5, 6, 7].map(target).to_vec(),
        watch: true,
    };
    let mut session = MailSession::new(source, accounts);
    session.targets = TARGETS
        .iter()
        .map(|(id, name, path)| SortTarget {
            id: TargetId::new(id).unwrap(),
            name: (*name).to_owned(),
            path: Path::new(board::HOME).join(path),
            own_volume: Some(false),
        })
        .collect();
    session.rule_names = rules
        .iter()
        .zip(RULE_NAMES)
        .map(|(rule, name)| (*rule, name.to_owned()))
        .collect();
    session.moves = rules
        .iter()
        .zip([
            "Rechnungen",
            "Verträge",
            "Verträge",
            "",
            "Reisen",
            "Projekte",
            "Rechnungen",
            "Offen",
        ])
        .map(|(rule, folder)| (*rule, (!folder.is_empty()).then(|| folder.to_owned())))
        .collect();
    session.rows = vec![
        plan_row(Mail {
            number: 1,
            account: privat,
            from: "Vodafone",
            subject: "Mobilfunkrechnung 11/2026",
            sent: (11, 25, 9, 0),
            rule: Some(rules[0]),
            folder: Some("Rechnungen"),
            stage: RuleStage::WithOk,
            oks: 2,
            attachments: vec![attachment(
                1,
                "Rechnung_11_2026.pdf",
                RowState::Place(place(
                    rules[0],
                    1,
                    "2026/2026-11-25 Vodafone Mobilfunkrechnung 11-2026.pdf",
                    fields("Rechnung · November", None, None),
                )),
            )],
        }),
        plan_row(Mail {
            number: 2,
            account: privat,
            from: "Allianz",
            subject: "Ihre Beitragsrechnung",
            sent: (11, 27, 11, 20),
            rule: Some(rules[1]),
            folder: Some("Verträge"),
            stage: RuleStage::WithOk,
            oks: 2,
            attachments: vec![attachment(
                2,
                "Beitragsrechnung.pdf",
                RowState::AlreadyThere {
                    target: target(3),
                    path: Path::new(board::HOME)
                        .join("Documents/Versicherung/2026-11-24 Allianz Beitragsrechnung.pdf"),
                },
            )],
        }),
        plan_row(Mail {
            number: 3,
            account: privat,
            from: "HUK-Coburg",
            subject: "Kfz-Versicherung: neue Beiträge",
            sent: (11, 23, 9, 0),
            rule: Some(rules[2]),
            folder: Some("Verträge"),
            stage: RuleStage::WithOk,
            oks: 1,
            attachments: vec![attachment(
                3,
                "Beitragsanpassung_2027.pdf",
                RowState::Place(place(
                    rules[2],
                    3,
                    "2026-11-23 HUK-Coburg Kfz-Versicherung Beiträge.pdf",
                    fields("Beitragsänderung Kfz", None, None),
                )),
            )],
        }),
        plan_row(Mail {
            number: 4,
            account: privat,
            from: "Finanzamt Hamburg",
            subject: "Bescheid über Einkommensteuer 2025",
            sent: (11, 27, 8, 15),
            rule: Some(rules[3]),
            folder: None,
            stage: RuleStage::WithOk,
            oks: 0,
            attachments: vec![attachment(
                4,
                "Bescheid_ESt_2025.pdf",
                RowState::Place(place(
                    rules[3],
                    4,
                    "2025/2026-11-27 Finanzamt Hamburg Bescheid Einkommensteuer 2025.pdf",
                    fields("Steuerbescheid 2025", None, None),
                )),
            )],
        }),
        plan_row(Mail {
            number: 5,
            account: gmail,
            from: "Deutsche Bahn",
            subject: "Ihre Fahrkarte Hamburg – Berlin",
            sent: (11, 27, 13, 40),
            rule: Some(rules[4]),
            folder: Some("Reisen"),
            stage: RuleStage::WithOk,
            oks: 1,
            attachments: vec![
                attachment(
                    5,
                    "Fahrkarte_Hamburg_Berlin.pdf",
                    RowState::NameTaken {
                        place: place(
                            rules[4],
                            5,
                            "2026/2026-11-27 Deutsche Bahn Fahrkarte Hamburg-Berlin.pdf",
                            fields("Fahrkarte Hamburg – Berlin", None, None),
                        ),
                        by: Taken::OnDisk,
                    },
                ),
                attachment(
                    6,
                    "Rechnung_DB.pdf",
                    RowState::Place(place(
                        rules[1],
                        1,
                        "2026/2026-11-27 Deutsche Bahn Rechnung.pdf",
                        DocumentFields::default(),
                    )),
                ),
            ],
        }),
        plan_row(Mail {
            number: 6,
            account: gmail,
            from: "GitHub",
            subject: "[ncrs] Your receipt for November",
            sent: (11, 27, 11, 58),
            rule: Some(rules[5]),
            folder: Some("Projekte"),
            stage: RuleStage::WithOk,
            oks: 2,
            attachments: vec![attachment(
                7,
                "receipt-2026-11.pdf",
                RowState::Place(place(
                    rules[5],
                    1,
                    "2026/2026-11-27 GitHub Receipt November.pdf",
                    fields("Quittung November", None, None),
                )),
            )],
        }),
        plan_row(Mail {
            number: 7,
            account: firma,
            from: "Lieferant Meyer GmbH",
            subject: "Mahnung RE-2026-1102",
            sent: (11, 25, 9, 0),
            rule: Some(rules[6]),
            folder: Some("Rechnungen"),
            stage: RuleStage::WithOk,
            oks: 0,
            attachments: vec![attachment(
                8,
                "Mahnung_RE-2026-1102.pdf",
                RowState::Several(vec![
                    place(
                        rules[6],
                        6,
                        "2026-11-25 Meyer Mahnung RE-2026-1102.pdf",
                        fields("Mahnung", Some("RE-2026-1102"), Some((11, 25))),
                    ),
                    place(
                        rules[7],
                        7,
                        "2026-11-25 Meyer Mahnung RE-2026-1102.pdf",
                        fields("Mahnung", Some("RE-2026-1102"), Some((11, 25))),
                    ),
                ]),
            )],
        }),
        plan_row(Mail {
            number: 8,
            account: firma,
            from: "Kunde Petersen",
            subject: "Re: Angebot Wartungsvertrag",
            sent: (11, 22, 9, 0),
            rule: None,
            folder: None,
            stage: RuleStage::WithOk,
            oks: 0,
            attachments: Vec::new(),
        }),
    ];
    for (offset, (from, name, rule)) in [
        ("Stadtwerke Nord", "Abschlagsrechnung Dezember.pdf", 8),
        ("Telekom", "Rechnung November.pdf", 9),
        ("Sparkasse", "Kontoauszug.pdf", 10),
    ]
    .into_iter()
    .enumerate()
    {
        let number = 20 + i64::try_from(offset).unwrap();
        session.rows.push(plan_row(Mail {
            number,
            account: privat,
            from,
            subject: name,
            sent: (11, 26, 9, 0),
            rule: Some(rules[rule]),
            folder: None,
            stage: RuleStage::Automatic,
            oks: 3,
            attachments: vec![attachment(
                number,
                name,
                RowState::Place(place(
                    rules[rule],
                    1,
                    &format!("2026/{name}"),
                    DocumentFields::default(),
                )),
            )],
        }));
    }
    session.existing.insert(
        (target(1), PathBuf::from("2026")),
        crowded(
            &[
                "2026-11-27 Stadtwerke Nord Abschlag Dezember.pdf",
                "2026-11-26 Telekom Rechnung November.pdf",
                "2026-11-24 GitHub Receipt November.pdf",
                "2026-11-21 IKEA Rechnung.pdf",
                "2026-11-21 Hetzner Rechnung R0023318.pdf",
                "2026-11-20 ADAC Beitrag 2027.pdf",
                "2026-10-27 GitHub Receipt Oktober.pdf",
                "2026-10-25 Vodafone Mobilfunkrechnung 10-2026.pdf",
            ],
            99,
            &[
                "Telekom Rechnung",
                "Amazon Rechnung",
                "Hetzner Rechnung",
                "IKEA Rechnung",
                "Vodafone Mobilfunkrechnung",
            ],
            2026,
            9,
        ),
    );
    session.existing.insert(
        (target(3), PathBuf::new()),
        crowded(
            &[
                "2026-11-24 HUK-Coburg Beitragsrechnung.pdf",
                "2026-11-24 Allianz Versicherungsschein.pdf",
                "2026-11-20 Allianz Beitragsrechnung.pdf",
                "2026-11-15 TK Beitragsbescheinigung.pdf",
                "2026-10-20 Allianz Beitragsrechnung.pdf",
                "2026-10-21 Allianz Beitragsrechnung.pdf",
                "2026-09-21 Allianz Beitragsrechnung.pdf",
                "2025-11-24 HUK-Coburg Kfz-Versicherung Beiträge.pdf",
            ],
            27,
            &[
                "Allianz Beitragsrechnung",
                "HUK-Coburg Beitragsrechnung",
                "TK Beitragsbescheinigung",
            ],
            2025,
            12,
        ),
    );
    session.existing.insert(
        (target(4), PathBuf::from("2025")),
        crowded(
            &[
                "2026-07-14 Steuerbüro Lange Erklärung 2025.pdf",
                "2026-03-02 Techniker Krankenkasse Bescheinigung 2025.pdf",
            ],
            14,
            &[
                "Finanzamt Hamburg Bescheid",
                "Steuerbüro Lange Rechnung",
                "Finanzamt Hamburg Vorauszahlung",
            ],
            2025,
            12,
        ),
    );
    session.existing.insert(
        (target(5), PathBuf::from("2026")),
        crowded(
            &["2026-11-27 Deutsche Bahn Fahrkarte Hamburg-Berlin.pdf"],
            21,
            &[
                "Deutsche Bahn Fahrkarte",
                "Lufthansa Buchung",
                "Booking.com Buchungsbestätigung",
            ],
            2026,
            9,
        ),
    );
    session.planned = true;
    session.blocked = vec![BlockedAccount {
        account: firma.to_owned(),
        since: local(11, 27, 13, 58).unwrap(),
    }];
    session.today = local(11, 27, 14, 20).unwrap();
    session.selected = Some(board::id(1));
    session.tagged.insert(board::id(3));
    session
}

/// The window on the filing tab with the plan of the board, 1740×1130, 14:20.
pub(in crate::app) fn watch_app() -> App {
    let mut app = super::shots::mail_board_app();
    app.wall_clock = std::sync::Arc::new(BoardClock);
    drop(app.update(Message::WindowResized(iced::Size::new(1740.0, 1130.0))));
    app.mail_accounts = crate::config::from_text(board::THREE_ACCOUNTS)
        .unwrap()
        .mail_accounts;
    app.home = PathBuf::from(board::HOME);
    app.filing_explanation_hidden = true;
    app.filing_view = ncrs_filing_view::State {
        split: Default::default(),
        bar_has_focus: false,
        session: None,
        mail: Some(watch_session()),
    };
    let mut mail_state = ncrs_mail_view::State::new(
        ncrs_mail_view::Scope::AllInboxes,
        ncrs_mail_view::Mode::List,
    );
    mail_state.outbox.push(petersen_answer_not_sent());
    app.mail = Some(mail_state);
    app.shown_tab = ShownTab::Filing;
    app.sync_unsent_drafts();
    app
}

/// The answer to Petersen that did not go out and lies in the drafts folder.
pub(in crate::app) fn petersen_answer_not_sent() -> ncrs_mail_view::Outbox {
    let reply_to = ncrs_mail_view::MailRef {
        id: board::id(8),
        account: board::FIRMA.to_owned(),
        folder: "INBOX".to_owned(),
    };
    let mut form = ncrs_mail_view::Compose::new(ncrs_mail_view::Mode::List);
    form.reply_to = Some(reply_to.clone());
    form.phase = ncrs_mail_view::ComposePhase::NotSent {
        failure: ncrs_mail_view::SendFailureKind::PasswordRejected,
        draft_folder: Some("Entwürfe".to_owned()),
    };
    ncrs_mail_view::Outbox { reply_to, form }
}

fn rule_named(session: &MailSession, name: &str) -> RuleId {
    *session
        .rule_names
        .iter()
        .find(|(_, known)| known.as_str() == name)
        .map(|(rule, _)| rule)
        .unwrap()
}

/// The run of the board went through the filing: five mails filed, the GitHub mail changed since
/// the plan, and the rule of Vodafone confirmed for the third time.
pub(in crate::app) fn after_the_run(app: &mut App) {
    use ncrs_filing::sorting::{MailOutcome, MailRunReport};
    let session = app.filing_view.mail.as_ref().unwrap();
    let session_id = session.id;
    let vodafone = rule_named(session, "Vodafone");
    let allianz = rule_named(session, "Allianz");
    let filed = |number: i64| {
        (
            board::id(number),
            MailOutcome::Filed {
                files: 1,
                moved: true,
                placed: Vec::new(),
            },
        )
    };
    let report = MailRunReport {
        run: None,
        entries: vec![
            filed(1),
            filed(2),
            filed(3),
            filed(4),
            filed(5),
            (board::id(6), MailOutcome::GoneOnServer),
        ],
        ask_automatic: vec![(vodafone, 3), (allianz, 3)],
    };
    drop(app.update_filing_tab(ncrs_filing_view::Message::Mail(
        ncrs_filing_view::MailMessage::AnswerTaken(
            board::id(5),
            ncrs_filing::sorting::NameAnswer::Suffix,
        ),
    )));
    drop(app.update_filing_tab(ncrs_filing_view::Message::Mail(
        ncrs_filing_view::MailMessage::Ran(session_id, Ok(Box::new(report))),
    )));
    // The test has no index to plan again with: the rows stay as before the run.
    let planned = app.filing_view.mail.as_mut().unwrap();
    planned.error = None;
    planned.selected = Some(board::id(6));
    planned.last_run = Some(ncrs_index::BatchId::from_number(7));
}

/// One minute after the board time: the run that the board says ended at 14:21.
#[derive(Debug)]
struct MinuteLater;

impl ncrs_pipeline::Clock for MinuteLater {
    fn now(&self) -> std::time::SystemTime {
        board::board_now() + std::time::Duration::from_secs(60)
    }
}

/// The count of new mails of every mailbox is the number of its unread rows: the header of the
/// list and the dots in it say the same.
pub(in crate::app) fn counting_the_dots(mut source: board::BoardSource) -> board::BoardSource {
    for mailbox in &mut source.boxes {
        mailbox.unread = source
            .items
            .get(&(mailbox.account.clone(), mailbox.folder.clone()))
            .map_or(0, |items| items.iter().filter(|item| item.unread).count());
    }
    source
}

/// The mail tab on all inboxes of the board, the first two accounts sources of the filing, and
/// the cursor on the mail Hermes filed by itself.
pub(in crate::app) fn list_app(source: board::BoardSource) -> App {
    let shared = counting_the_dots(source).shared();
    let mut app = super::shots::mail_board_app();
    app.wall_clock = std::sync::Arc::new(BoardClock);
    drop(app.update(Message::WindowResized(iced::Size::new(1740.0, 1130.0))));
    app.mail_accounts = crate::config::from_text(board::THREE_ACCOUNTS)
        .unwrap()
        .mail_accounts;
    app.hermes.filing_config.mail_sources = [board::PRIVAT, board::GMAIL]
        .into_iter()
        .map(|account| ncrs_config::config::MailSourceSetting {
            source: MailSortSource {
                account: account.to_owned(),
                folder: board::INBOX.to_owned(),
                include: String::new(),
                exclude: String::new(),
                targets: vec![target(1)],
                watch: true,
            },
            paused: None,
        })
        .collect();
    app.mail_source = Some(std::sync::Arc::clone(&shared));
    app.mail = Some(ncrs_mail_view::State::new(
        ncrs_mail_view::Scope::AllInboxes,
        ncrs_mail_view::Mode::List,
    ));
    app.filing_view.mail = Some(watch_session());
    app.shown_tab = ShownTab::Panels;
    app.mail_side = PanelSide::Left;
    app.panels.active = PanelSide::Left;
    if let Some(state) = app.mail.as_mut() {
        state.preview_open = true;
    }
    app.publish_key_state();
    let feed = |target: &mut App, job| {
        drop(target.update_mail(ncrs_mail_view::run_job(shared.as_ref(), job)));
    };
    feed(&mut app, ncrs_mail_view::Job::Boxes);
    let list = ncrs_mail_view::list_job(app.mail.as_ref().unwrap());
    feed(&mut app, list);
    let current_id = app.mail.as_ref().unwrap().current().map(|mail| mail.id);
    if let Some(shown) = current_id {
        feed(&mut app, ncrs_mail_view::Job::Body(shown));
    }
    drop(app.update_mail(ncrs_mail_view::Message::FiledToday(1)));
    app.mail.as_mut().unwrap().synced_at = Some(board::at(0, 14, 19));
    app
}

/// The board source after the run: what the plan moved is no longer in the inboxes.
pub(in crate::app) fn source_after_the_run() -> board::BoardSource {
    let mut source = board::all_inboxes_board();
    let stays_in_the_inbox = board::id(10);
    let moved_out = |item: &&ncrs_mail_view::MailItem| {
        item.unread && item.status == Some(ncrs_ui_kit::hermes_state::HermesFileState::Planned)
    };
    for mailbox in &mut source.boxes {
        let moved = source
            .items
            .values()
            .flatten()
            .filter(|item| item.account == mailbox.account)
            .filter(moved_out)
            .count();
        mailbox.unread = mailbox.unread.saturating_sub(moved);
    }
    source.items.values_mut().for_each(|items| {
        for item in items
            .iter_mut()
            .filter(|item| item.id == stays_in_the_inbox)
        {
            item.status = Some(ncrs_ui_kit::hermes_state::HermesFileState::Filed);
            item.note = " mit OK".to_owned();
            item.detail =
                "Regel Finanzamt Hamburg → ~/Documents/Steuer/2025 · Mail bleibt im Posteingang"
                    .to_owned();
        }
        for locked in items.iter_mut().filter(|item| {
            item.account == board::FIRMA
                && item.status == Some(ncrs_ui_kit::hermes_state::HermesFileState::Inquiry)
        }) {
            locked.detail = "gesperrt: Passwort abgelehnt".to_owned();
        }
        items.retain(|item| {
            item.status != Some(ncrs_ui_kit::hermes_state::HermesFileState::Planned)
        });
    });
    source
}

/// The run of the board ended: the filing tab tells the mail list how many mails it filed.
pub(in crate::app) fn tell_the_list_about_the_run(app: &mut App) {
    app.wall_clock = std::sync::Arc::new(MinuteLater);
    app.mail.as_mut().unwrap().synced_at = Some(board::at(0, 14, 21));
    app.filing_view = ncrs_filing_view::State {
        split: Default::default(),
        bar_has_focus: false,
        session: None,
        mail: Some(watch_session()),
    };
    drop(app.run_filing_action(ncrs_filing_view::Action::Filed {
        source: PathBuf::new(),
        transfer: ncrs_intake::LocationTransfer::Move,
        filed: 5,
        left: 3,
        batch: None,
    }));
}

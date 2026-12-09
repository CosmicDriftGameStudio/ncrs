use std::collections::HashMap;
use std::sync::Mutex;

use chrono::{TimeZone as _, Utc};
use ncrs_index::{ContentHash, DocumentId, MailPlace, NewMail, RuleStage};
use ncrs_intake::{hash_path, MailSortSource};

use super::*;
use crate::sorting::mail_sorting::{
    automatic_entries, plan_mail, run_mail, undo_mail_item, undo_mail_run, AttachmentRow,
    MailOutcome, MailPlan, MailPlanRow, MailRunAttachment, MailRunEntry, MailRunRequest,
    MailServer, MailServerError, NameAnswer,
};
mod automatic;
mod conflict;
mod filed_by_hand;

const ACCOUNT: &str = "work";

fn mail_place(folder: &str, uid: u32) -> MailPlace {
    MailPlace {
        account: ACCOUNT.to_owned(),
        folder: folder.to_owned(),
        uidvalidity: 7,
        uid,
    }
}

#[derive(Default)]
struct FakeServer {
    /// By uid and part.
    parts: HashMap<(u32, String), Vec<u8>>,
    moves: Mutex<Vec<(MailPlace, String)>>,
    refuses_moves: bool,
}

impl FakeServer {
    fn moves(&self) -> Vec<(MailPlace, String)> {
        self.moves.lock().unwrap().clone()
    }
}

impl MailServer for FakeServer {
    fn fetch_attachment(&self, place: &MailPlace, part: &str) -> Result<Vec<u8>, MailServerError> {
        self.parts
            .get(&(place.uid, part.to_owned()))
            .cloned()
            .ok_or(MailServerError::Gone)
    }

    fn move_mail(
        &self,
        place: &MailPlace,
        to_folder: &str,
    ) -> Result<Option<MailPlace>, MailServerError> {
        if self.refuses_moves {
            return Err(MailServerError::Failed("refused".to_owned()));
        }
        self.moves
            .lock()
            .map_err(|_poisoned| MailServerError::Failed("poisoned".to_owned()))?
            .push((place.clone(), to_folder.to_owned()));
        Ok(Some(MailPlace {
            folder: to_folder.to_owned(),
            uid: place.uid + 100,
            ..place.clone()
        }))
    }
}

fn hash_of(setup: &Setup, content: &str) -> ContentHash {
    let probe = setup.write("probe.bin", content);
    hash_path(&probe).unwrap()
}

/// A mail of the day `uid` in the inbox, its attachments `(name, content)`
/// held by the server; the content is the text of the attachment, too.
fn add_mail(
    setup: &Setup,
    server: &mut FakeServer,
    uid: u32,
    subject: &str,
    files: &[(&str, &str)],
) -> DocumentId {
    let mail = setup.index_mut(|index| {
        index
            .insert_mail(&NewMail {
                hash: ContentHash([u8::try_from(uid).unwrap(); 32]),
                place: mail_place("INBOX", uid),
                message_id: Some(format!("<{uid}@example.org>")),
                sender: "Ada <ada@example.org>".to_owned(),
                recipients: "me@example.org".to_owned(),
                subject: subject.to_owned(),
                sent_at: Some(Utc.with_ymd_and_hms(2026, 5, uid, 8, 0, 0).unwrap()),
                flags: String::new(),
                received_at: Utc.with_ymd_and_hms(2026, 5, 20, 8, 0, 0).unwrap(),
                text: format!("{subject} body"),
            })
            .unwrap()
            .id
    });
    for (at, (name, content)) in files.iter().enumerate() {
        let part = (at + 1).to_string();
        server
            .parts
            .insert((uid, part.clone()), content.as_bytes().to_vec());
        let hash = hash_of(setup, content);
        let size = u64::try_from(content.len()).unwrap();
        setup.index_mut(|index| {
            index
                .link_attachment(mail, &part, name, &hash, size, content)
                .unwrap()
        });
    }
    mail
}

fn mail_source(folder: &str, targets: &[&str]) -> MailSortSource {
    MailSortSource {
        account: ACCOUNT.to_owned(),
        folder: folder.to_owned(),
        include: String::new(),
        exclude: String::new(),
        targets: targets.iter().map(|name| id(name)).collect(),
        watch: true,
    }
}

fn plan_of(setup: &Setup, source: &MailSortSource) -> MailPlan {
    plan_mail(&setup.access, source).unwrap()
}

fn row_of(plan: &MailPlan, mail: DocumentId) -> &MailPlanRow {
    plan.rows
        .iter()
        .find(|row| row.mail == mail)
        .unwrap_or_else(|| panic!("no row for the mail in {plan:?}"))
}

fn attachment_of<'a>(row: &'a MailPlanRow, name: &str) -> &'a AttachmentRow {
    row.attachments
        .iter()
        .find(|attachment| attachment.file_name == name)
        .unwrap_or_else(|| panic!("no attachment {name} in {row:?}"))
}

/// What the plan has a place for, for the given mails; all when none are given.
fn request_of_plan(plan: &MailPlan, only: &[DocumentId], automatic: bool) -> MailRunRequest {
    let entries = plan
        .rows
        .iter()
        .filter(|row| only.is_empty() || only.contains(&row.mail))
        .filter_map(|row| {
            let attachments: Vec<MailRunAttachment> = row
                .attachments
                .iter()
                .filter_map(|attachment| match &attachment.state {
                    RowState::Place(place) => Some(MailRunAttachment {
                        document: attachment.document,
                        part: attachment.part.clone(),
                        hash: attachment.hash,
                        places: vec![(place.target.clone(), place.relative.clone())],
                        on_taken: None,
                    }),
                    _ => None,
                })
                .collect();
            if attachments.is_empty() && row.rule_mail.move_to_folder.is_none() {
                return None;
            }
            Some(MailRunEntry {
                mail: row.mail,
                place: row.place.clone(),
                rule: row.rule,
                changed: false,
                attachments,
                move_to_folder: row.rule_mail.move_to_folder.clone(),
            })
        })
        .collect();
    MailRunRequest {
        name: "mail".to_owned(),
        source: plan.source.clone(),
        automatic,
        entries,
    }
}

fn run_plan(
    setup: &Setup,
    server: &FakeServer,
    request: &MailRunRequest,
) -> crate::sorting::MailRunReport {
    run_mail(&setup.access, server, request, &mut Counting).unwrap()
}

fn invoice_rule(setup: &Setup) -> RuleId {
    setup.rule_on("t1", ConditionKind::Subject, "Invoice", "Invoices/{number}")
}

#[test]
fn a_rule_by_subject_or_by_attachment_name_decides_and_the_newest_mail_comes_first() {
    let setup = Setup::new();
    let mut server = FakeServer::default();
    let by_subject = invoice_rule(&setup);
    let by_name = setup.rule_on(
        "t2",
        ConditionKind::AttachmentName,
        "*.csv",
        "Tables/{number}",
    );
    let invoice = add_mail(
        &setup,
        &mut server,
        1,
        "Invoice May",
        &[("inv.txt", "Ref A1 pay")],
    );
    let table = add_mail(
        &setup,
        &mut server,
        2,
        "Numbers",
        &[("data.csv", "Ref B2 data")],
    );
    let hello = add_mail(
        &setup,
        &mut server,
        3,
        "Hello",
        &[("note.txt", "Ref C3 hi")],
    );

    let plan = plan_of(&setup, &mail_source("INBOX", &["t1", "t2"]));

    let order: Vec<DocumentId> = plan.rows.iter().map(|row| row.mail).collect();
    assert_eq!(order, [hello, table, invoice]);
    let invoice_row = row_of(&plan, invoice);
    assert_eq!(invoice_row.rule, Some(by_subject));
    assert!(matches!(
        &attachment_of(invoice_row, "inv.txt").state,
        RowState::Place(place) if place.relative.ends_with("A1.txt") && place.target == id("t1")
    ));
    let table_row = row_of(&plan, table);
    assert_eq!(table_row.rule, Some(by_name));
    assert!(matches!(
        &attachment_of(table_row, "data.csv").state,
        RowState::Place(place) if place.target == id("t2")
    ));
    let hello_row = row_of(&plan, hello);
    assert_eq!(hello_row.rule, None);
    assert_eq!(attachment_of(hello_row, "note.txt").state, RowState::NoRule);
    assert_eq!(hello_row.facts.attachment_name, None);
    assert_eq!(hello_row.facts.subject, "Hello");
}

#[test]
fn the_globs_leave_attachments_out_but_the_mail_stays_a_row_and_a_mail_without_one_has_its_rule() {
    let setup = Setup::new();
    let mut server = FakeServer::default();
    let rule = invoice_rule(&setup);
    setup.index(|index| index.set_rule_mail_move_to(rule, Some("Filed")).unwrap());
    let mixed = add_mail(
        &setup,
        &mut server,
        1,
        "Invoice mixed",
        &[
            ("a.txt", "Ref A1"),
            ("skip-me.txt", "Ref A2"),
            ("b.pdf", "Ref A3"),
        ],
    );
    let bare = add_mail(&setup, &mut server, 2, "Invoice bare", &[]);
    let mut source = mail_source("INBOX", &["t1"]);
    source.include = "*.txt".to_owned();
    source.exclude = "skip*".to_owned();

    let plan = plan_of(&setup, &source);

    let names: Vec<&str> = row_of(&plan, mixed)
        .attachments
        .iter()
        .map(|attachment| attachment.file_name.as_str())
        .collect();
    assert_eq!(names, ["a.txt"]);
    let bare_row = row_of(&plan, bare);
    assert!(bare_row.attachments.is_empty());
    assert_eq!(bare_row.rule, Some(rule));
    assert_eq!(bare_row.rule_mail.move_to_folder.as_deref(), Some("Filed"));
}

#[test]
fn a_file_there_already_is_known_and_another_one_under_the_name_holds_it() {
    let setup = Setup::new();
    let mut server = FakeServer::default();
    invoice_rule(&setup);
    let same = add_mail(
        &setup,
        &mut server,
        1,
        "Invoice one",
        &[("x.txt", "Ref A1 pay")],
    );
    let other = add_mail(
        &setup,
        &mut server,
        2,
        "Invoice two",
        &[("y.txt", "Ref A2 pay")],
    );
    let twin_one = add_mail(
        &setup,
        &mut server,
        3,
        "Invoice three",
        &[("z.txt", "Ref A3 pay")],
    );
    let twin_two = add_mail(
        &setup,
        &mut server,
        4,
        "Invoice four",
        &[("z.txt", "Ref A3 other")],
    );
    setup.write("T1/Invoices/A1.txt", "Ref A1 pay");
    setup.write("T1/Invoices/A2.txt", "something else");

    let plan = plan_of(&setup, &mail_source("INBOX", &["t1"]));

    assert!(matches!(
        attachment_of(row_of(&plan, same), "x.txt").state,
        RowState::AlreadyThere { .. }
    ));
    assert!(matches!(
        attachment_of(row_of(&plan, other), "y.txt").state,
        RowState::NameTaken {
            by: Taken::OnDisk,
            ..
        }
    ));
    // The newer mail of the plan comes first and keeps the name.
    assert!(matches!(
        attachment_of(row_of(&plan, twin_two), "z.txt").state,
        RowState::Place(_)
    ));
    assert!(matches!(
        attachment_of(row_of(&plan, twin_one), "z.txt").state,
        RowState::NameTaken {
            by: Taken::InPlan,
            ..
        }
    ));
}

#[test]
fn a_mail_with_two_labels_is_a_row_once_per_source_and_a_gone_mail_is_none() {
    let setup = Setup::new();
    let mut server = FakeServer::default();
    invoice_rule(&setup);
    let labelled = add_mail(
        &setup,
        &mut server,
        1,
        "Invoice one",
        &[("x.txt", "Ref A1")],
    );
    let lost = add_mail(
        &setup,
        &mut server,
        2,
        "Invoice two",
        &[("y.txt", "Ref A2")],
    );
    setup.index(|index| {
        index
            .add_location(labelled, &mail_place("Archive", 5))
            .unwrap();
        index.mark_gone(lost, Utc::now()).unwrap();
    });

    let inbox = plan_of(&setup, &mail_source("INBOX", &["t1"]));
    let archive = plan_of(&setup, &mail_source("Archive", &["t1"]));

    assert_eq!(inbox.rows.len(), 1);
    assert_eq!(inbox.rows.first().map(|row| row.place.uid), Some(1));
    assert_eq!(archive.rows.len(), 1);
    let in_archive = archive.rows.first().unwrap();
    assert_eq!((in_archive.mail, in_archive.place.uid), (labelled, 5));
}

#[test]
fn a_run_files_the_attachment_and_moves_the_mail() {
    let setup = Setup::new();
    let mut server = FakeServer::default();
    let rule = invoice_rule(&setup);
    setup.index(|index| index.set_rule_mail_move_to(rule, Some("Filed")).unwrap());
    let mail = add_mail(
        &setup,
        &mut server,
        1,
        "Invoice May",
        &[("inv.txt", "Ref A1 pay")],
    );
    let plan = plan_of(&setup, &mail_source("INBOX", &["t1"]));

    let report = run_plan(&setup, &server, &request_of_plan(&plan, &[], false));

    assert_eq!(
        report.entries,
        [(
            mail,
            MailOutcome::Filed {
                files: 1,
                moved: true,
                placed: vec![setup.path("T1/Invoices/A1.txt")]
            }
        )]
    );
    assert_eq!(
        fs::read_to_string(setup.path("T1/Invoices/A1.txt")).unwrap(),
        "Ref A1 pay"
    );
    assert_eq!(
        server.moves(),
        [(mail_place("INBOX", 1), "Filed".to_owned())]
    );
    setup.index(|index| {
        assert!(index.mails_in(ACCOUNT, "INBOX").unwrap().is_empty());
        let filed = index.mails_in(ACCOUNT, "Filed").unwrap();
        assert_eq!(filed.first().map(|found| found.place.uid), Some(101));
        let run = report.run.unwrap();
        assert_eq!(index.mail_run_is_automatic(run).unwrap(), Some(false));
        assert_eq!(index.mail_run_rules(run).unwrap(), [rule]);
        assert!(!index.recent_batches(5).unwrap().is_empty());
    });
}

#[test]
fn a_mail_without_a_rule_is_filed_once_to_a_chosen_target_and_undone() {
    let setup = Setup::new();
    let mut server = FakeServer::default();
    invoice_rule(&setup);
    let mail = add_mail(&setup, &mut server, 1, "Hello", &[("note.txt", "no rule")]);
    let plan = plan_of(&setup, &mail_source("INBOX", &["t1"]));
    let row = row_of(&plan, mail);
    assert!(row.rule.is_none());
    let attachment = row.attachments.first().unwrap();
    let request = MailRunRequest {
        name: "mail".to_owned(),
        source: plan.source.clone(),
        automatic: false,
        entries: vec![MailRunEntry {
            mail,
            place: row.place.clone(),
            rule: None,
            changed: true,
            attachments: vec![MailRunAttachment {
                document: attachment.document,
                part: attachment.part.clone(),
                hash: attachment.hash,
                places: vec![(plan.source.targets[0].clone(), "Once/note.txt".into())],
                on_taken: None,
            }],
            move_to_folder: Some("Filed".to_owned()),
        }],
    };

    let report = run_plan(&setup, &server, &request);

    let placed = setup.path("T1/Once/note.txt");
    assert_eq!(
        report.entries,
        [(
            mail,
            MailOutcome::Filed {
                files: 1,
                moved: true,
                placed: vec![placed.clone()]
            }
        )]
    );
    assert_eq!(fs::read_to_string(&placed).unwrap(), "no rule");
    assert_eq!(
        server.moves(),
        [(mail_place("INBOX", 1), "Filed".to_owned())]
    );
    let undone = undo_mail_run(&setup.access, &server, report.run.unwrap()).unwrap();
    assert!(!placed.exists(), "the undo takes the file back: {undone:?}");
}

#[test]
fn filing_a_mail_by_hand_puts_the_attachments_under_their_names_and_moves_the_mail() {
    let setup = Setup::new();
    let mut server = FakeServer::default();
    let mail = add_mail(&setup, &mut server, 1, "Hello", &[("note.txt", "no rule")]);

    let placed = crate::sorting::file_mail_once(
        &setup.access,
        &server,
        (ACCOUNT, "INBOX", mail),
        (&id("t1"), std::path::Path::new("")),
        Some("Filed".to_owned()),
        "by hand".to_owned(),
    )
    .unwrap();

    let file = setup.path("T1/note.txt");
    assert_eq!(placed, std::slice::from_ref(&file));
    assert_eq!(fs::read_to_string(&file).unwrap(), "no rule");
    assert_eq!(
        server.moves(),
        [(mail_place("INBOX", 1), "Filed".to_owned())]
    );
}

#[test]
fn filing_a_mail_that_is_not_in_the_folder_says_so() {
    let setup = Setup::new();
    let server = FakeServer::default();
    let missing = crate::sorting::file_mail_once(
        &setup.access,
        &server,
        (ACCOUNT, "INBOX", DocumentId::from_number(99)),
        (&id("t1"), std::path::Path::new("")),
        None,
        "by hand".to_owned(),
    );
    assert_eq!(missing, Err(crate::sorting::FileOnceError::NotFound));
}

#[test]
fn a_mail_that_changed_since_the_plan_begins_nothing() {
    let setup = Setup::new();
    let mut server = FakeServer::default();
    invoice_rule(&setup);
    let changed = add_mail(
        &setup,
        &mut server,
        1,
        "Invoice one",
        &[("x.txt", "Ref A1")],
    );
    let lost = add_mail(
        &setup,
        &mut server,
        2,
        "Invoice two",
        &[("y.txt", "Ref A2")],
    );
    let plan = plan_of(&setup, &mail_source("INBOX", &["t1"]));
    server
        .parts
        .insert((1, "1".to_owned()), b"Ref A1, but altered".to_vec());
    setup.index(|index| index.mark_gone(lost, Utc::now()).unwrap());

    let report = run_plan(&setup, &server, &request_of_plan(&plan, &[], false));

    assert_eq!(
        report.entries,
        [
            (lost, MailOutcome::MovedAway),
            (changed, MailOutcome::AttachmentChanged)
        ]
    );
    assert!(!setup.path("T1/Invoices/A1.txt").exists());
    assert!(!setup.path("T1/Invoices/A2.txt").exists());
    assert_eq!(report.run, None);
}

#[test]
fn a_move_the_server_refuses_leaves_the_file_filed_and_says_so() {
    let setup = Setup::new();
    let mut server = FakeServer::default();
    let rule = invoice_rule(&setup);
    setup.index(|index| index.set_rule_mail_move_to(rule, Some("Filed")).unwrap());
    let mail = add_mail(
        &setup,
        &mut server,
        1,
        "Invoice May",
        &[("inv.txt", "Ref A1 pay")],
    );
    let plan = plan_of(&setup, &mail_source("INBOX", &["t1"]));
    server.refuses_moves = true;

    let report = run_plan(&setup, &server, &request_of_plan(&plan, &[], false));

    assert_eq!(
        report.entries,
        [(mail, MailOutcome::MoveFailed("refused".to_owned()))]
    );
    assert!(setup.path("T1/Invoices/A1.txt").exists());
    setup.index(|index| assert_eq!(index.mails_in(ACCOUNT, "INBOX").unwrap().len(), 1));
    #[cfg(target_os = "macos")]
    {
        let marked = std::process::Command::new("xattr")
            .args(["-p", "com.apple.quarantine"])
            .arg(setup.path("T1/Invoices/A1.txt"))
            .output()
            .expect("xattr");
        assert!(
            marked.status.success(),
            "a filed attachment lost its quarantine"
        );
    }
}

#[test]
fn an_undo_takes_the_file_away_and_moves_the_mail_back() {
    let setup = Setup::new();
    let mut server = FakeServer::default();
    let rule = invoice_rule(&setup);
    setup.index(|index| index.set_rule_mail_move_to(rule, Some("Filed")).unwrap());
    let mail = add_mail(
        &setup,
        &mut server,
        1,
        "Invoice May",
        &[("inv.txt", "Ref A1 pay")],
    );
    let plan = plan_of(&setup, &mail_source("INBOX", &["t1"]));
    let report = run_plan(&setup, &server, &request_of_plan(&plan, &[], false));
    assert!(setup.path("T1/Invoices/A1.txt").exists());

    let undone = undo_mail_run(&setup.access, &server, report.run.unwrap()).unwrap();

    assert_eq!((undone.files.undone, undone.files.left), (1, 0));
    assert_eq!(undone.mails_moved_back, 1);
    assert!(undone.mails_left.is_empty());
    assert!(!setup.path("T1/Invoices/A1.txt").exists());
    assert_eq!(
        server.moves().last(),
        Some(&(mail_place("Filed", 101), "INBOX".to_owned()))
    );
    setup.index(|index| {
        let inbox = index.mails_in(ACCOUNT, "INBOX").unwrap();
        assert_eq!(
            inbox
                .first()
                .map(|found| (found.header.id, found.place.uid)),
            Some((mail, 201))
        );
        assert!(index.mails_in(ACCOUNT, "Filed").unwrap().is_empty());
    });
    // A second undo has nothing left to move.
    let again = undo_mail_run(&setup.access, &server, report.run.unwrap()).unwrap();
    assert_eq!(again.mails_moved_back, 0);
}

#[test]
fn undoing_one_mail_moves_only_that_mail_back_and_leaves_the_run_open() {
    let setup = Setup::new();
    let mut server = FakeServer::default();
    let rule = invoice_rule(&setup);
    setup.index(|index| index.set_rule_mail_move_to(rule, Some("Filed")).unwrap());
    let first = add_mail(
        &setup,
        &mut server,
        1,
        "Invoice one",
        &[("x.txt", "Ref A1 pay")],
    );
    add_mail(
        &setup,
        &mut server,
        2,
        "Invoice two",
        &[("y.txt", "Ref A2 pay")],
    );
    let plan = plan_of(&setup, &mail_source("INBOX", &["t1"]));
    let report = run_plan(&setup, &server, &request_of_plan(&plan, &[], false));
    let run = report.run.unwrap();
    assert!(setup.path("T1/Invoices/A1.txt").exists());
    assert!(setup.path("T1/Invoices/A2.txt").exists());

    let undone = undo_mail_item(&setup.access, &server, run, first).unwrap();

    assert_eq!((undone.files.undone, undone.files.left), (1, 0));
    assert_eq!(undone.mails_moved_back, 1);
    assert!(!setup.path("T1/Invoices/A1.txt").exists());
    assert!(setup.path("T1/Invoices/A2.txt").exists());
    setup.index(|index| {
        assert!(index.batch_info(run).unwrap().unwrap().undone_at.is_none());
        let moves = index.mail_moves_of(run).unwrap();
        assert_eq!(moves.iter().filter(|moved| moved.is_undone).count(), 1);
    });
}

#[test]
fn a_mail_without_a_file_to_file_is_only_moved_and_moved_back() {
    let setup = Setup::new();
    let mut server = FakeServer::default();
    let rule = invoice_rule(&setup);
    setup.index(|index| index.set_rule_mail_move_to(rule, Some("Filed")).unwrap());
    let bare = add_mail(&setup, &mut server, 1, "Invoice bare", &[]);
    let plan = plan_of(&setup, &mail_source("INBOX", &["t1"]));

    let report = run_plan(&setup, &server, &request_of_plan(&plan, &[], false));

    assert_eq!(
        report.entries,
        [(
            bare,
            MailOutcome::Filed {
                files: 0,
                moved: true,
                placed: Vec::new()
            }
        )]
    );
    let run = report.run.unwrap();
    setup.index(|index| {
        let shown = index.recent_activity(5).unwrap();
        assert_eq!(
            shown.iter().map(|(id, _, _)| *id).collect::<Vec<_>>(),
            [run]
        );
        assert_eq!(index.mail_run_rules(run).unwrap(), [rule]);
    });
    let undone = undo_mail_run(&setup.access, &server, run).unwrap();
    assert_eq!(undone.mails_moved_back, 1);
}

#[test]
fn three_unchanged_oks_ask_for_automatic_and_a_changed_row_starts_over() {
    let setup = Setup::new();
    let mut server = FakeServer::default();
    let rule = invoice_rule(&setup);
    let mails: Vec<DocumentId> = (1..=4)
        .map(|uid| {
            let name = format!("f{uid}.txt");
            let content = format!("Ref A{uid}");
            add_mail(&setup, &mut server, uid, "Invoice", &[(&name, &content)])
        })
        .collect();
    let plan = plan_of(&setup, &mail_source("INBOX", &["t1"]));
    let oks = || setup.index(|index| index.rule_mail(rule).unwrap().unchanged_oks);

    let mut asked = Vec::new();
    for mail in mails.iter().take(3) {
        let report = run_plan(&setup, &server, &request_of_plan(&plan, &[*mail], false));
        asked.push(report.ask_automatic);
    }
    assert_eq!(asked, [vec![], vec![], vec![(rule, 3)]]);
    assert_eq!(oks(), 3);

    let mut changed = request_of_plan(&plan, &mails[3..], false);
    changed
        .entries
        .iter_mut()
        .for_each(|entry| entry.changed = true);
    let report = run_plan(&setup, &server, &changed);
    assert!(report.ask_automatic.is_empty());
    assert_eq!(oks(), 0);
}

#[test]
fn an_automatic_run_counts_no_ok() {
    let setup = Setup::new();
    let mut server = FakeServer::default();
    let rule = invoice_rule(&setup);
    add_mail(&setup, &mut server, 1, "Invoice", &[("a.txt", "Ref A1")]);
    let plan = plan_of(&setup, &mail_source("INBOX", &["t1"]));

    let report = run_plan(&setup, &server, &request_of_plan(&plan, &[], true));

    assert!(report.ask_automatic.is_empty());
    setup.index(|index| {
        assert_eq!(index.rule_mail(rule).unwrap().unchanged_oks, 0);
        assert_eq!(
            index.mail_run_is_automatic(report.run.unwrap()).unwrap(),
            Some(true)
        );
    });
}

#[test]
fn the_automatic_entries_are_the_sure_rows_of_the_rules_that_run_by_themselves() {
    let setup = Setup::new();
    let mut server = FakeServer::default();
    let auto = setup.rule_on("t1", ConditionKind::Subject, "Auto", "Auto/{number}");
    setup.rule_on("t2", ConditionKind::Subject, "four", "Four/{number}");
    setup.index(|index| {
        index.set_rule_stage(auto, RuleStage::Automatic).unwrap();
        index.set_rule_mail_move_to(auto, Some("Filed")).unwrap();
    });
    let sure = add_mail(&setup, &mut server, 1, "Auto one", &[("a.txt", "Ref A1")]);
    let taken = add_mail(&setup, &mut server, 2, "Auto two", &[("b.txt", "Ref B2")]);
    let twins = add_mail(
        &setup,
        &mut server,
        3,
        "Auto three",
        &[("c.txt", "Ref C3"), ("d.txt", "Ref C3 again")],
    );
    let several = add_mail(&setup, &mut server, 4, "Auto four", &[("e.txt", "Ref E4")]);
    let unruled = add_mail(&setup, &mut server, 5, "Other", &[("f.txt", "Ref F5")]);
    let bare = add_mail(&setup, &mut server, 6, "Auto six", &[]);
    setup.write("T1/Auto/B2.txt", "something else");
    let plan = plan_of(&setup, &mail_source("INBOX", &["t1", "t2"]));
    assert!(matches!(
        attachment_of(row_of(&plan, several), "e.txt").state,
        RowState::Several(_)
    ));
    assert!(matches!(
        attachment_of(row_of(&plan, taken), "b.txt").state,
        RowState::NameTaken { .. }
    ));
    assert!(matches!(
        attachment_of(row_of(&plan, twins), "d.txt").state,
        RowState::NameTaken { .. }
    ));
    assert_eq!(
        attachment_of(row_of(&plan, unruled), "f.txt").state,
        RowState::NoRule
    );

    let entries = automatic_entries(&plan);

    let chosen: Vec<DocumentId> = entries.iter().map(|entry| entry.mail).collect();
    assert_eq!(chosen, [bare, sure]);
    assert!(entries
        .iter()
        .all(|entry| entry.move_to_folder.as_deref() == Some("Filed")));
    assert!(entries
        .iter()
        .all(|entry| !entry.changed && entry.rule == Some(auto)));
    let sure_entry = entries.iter().find(|entry| entry.mail == sure).unwrap();
    assert_eq!(sure_entry.attachments.len(), 1);
}

#[test]
fn the_preview_names_the_file_the_run_writes_and_a_file_that_lies_there_already() {
    let setup = Setup::new();
    let mut server = FakeServer::default();
    invoice_rule(&setup);
    let mail = add_mail(
        &setup,
        &mut server,
        1,
        "Invoice May",
        &[("inv.txt", "Ref A1 pay")],
    );
    let plan = plan_of(&setup, &mail_source("INBOX", &["t1"]));
    let previewed = crate::sorting::planned_files(&setup.access, row_of(&plan, mail));
    assert_eq!(
        previewed
            .iter()
            .map(|file| (&file.file, file.already_there, &file.target_folder))
            .collect::<Vec<_>>(),
        [(&setup.path("T1/Invoices/A1.txt"), false, &setup.path("T1"))]
    );

    let report = run_plan(&setup, &server, &request_of_plan(&plan, &[], false));
    let Some((_, MailOutcome::Filed { placed, .. })) = report.entries.first() else {
        panic!("not filed: {report:?}");
    };
    assert_eq!(
        previewed.iter().map(|file| &file.file).collect::<Vec<_>>(),
        placed.iter().collect::<Vec<_>>()
    );

    let again = plan_of(&setup, &mail_source("INBOX", &["t1"]));
    let kept = crate::sorting::planned_files(&setup.access, row_of(&again, mail));
    assert_eq!(
        kept.iter()
            .map(|file| file.already_there)
            .collect::<Vec<_>>(),
        [true]
    );
}

#[test]
fn filing_a_mail_by_hand_into_a_subfolder_puts_the_attachment_there() {
    let setup = Setup::new();
    let mut server = FakeServer::default();
    let mail = add_mail(&setup, &mut server, 1, "Hello", &[("note.txt", "no rule")]);

    let placed = crate::sorting::file_mail_once(
        &setup.access,
        &server,
        (ACCOUNT, "INBOX", mail),
        (&id("t1"), std::path::Path::new("Wohnung/Nebenkosten")),
        None,
        "by hand".to_owned(),
    )
    .unwrap();

    let file = setup.path("T1/Wohnung/Nebenkosten/note.txt");
    assert_eq!(placed, std::slice::from_ref(&file));
    assert_eq!(fs::read_to_string(&file).unwrap(), "no rule");
}

#[test]
fn the_dry_run_of_a_rule_lists_its_mails_and_files_and_counts_what_the_old_one_took() {
    use crate::sorting::{try_mail_rule, MailCandidate};
    use ncrs_index::{Condition, RuleConditions, RuleSpec};

    let setup = Setup::new();
    let mut server = FakeServer::default();
    for (uid, subject) in [
        (1, "Invoice Termin"),
        (2, "Invoice Termin 2"),
        (3, "Invoice Other"),
    ] {
        add_mail(
            &setup,
            &mut server,
            uid,
            subject,
            &[("a.txt", &format!("Ref N{uid} pay"))],
        );
    }
    let spec = |extra: Option<&str>| {
        let mut conditions = vec![Condition::new(ConditionKind::Subject, "Invoice")];
        conditions.extend(extra.map(|word| Condition::new(ConditionKind::Subject, word)));
        RuleSpec {
            conditions: RuleConditions::all_of(conditions),
            confirmed: false,
            ..crate::sorting::test_support::rule_spec(
                ConditionKind::Subject,
                "Invoice",
                "Gesundheit/{number}",
            )
        }
    };
    let candidate = MailCandidate {
        target: id("t1"),
        replaces: None,
        spec: spec(Some("Termin")),
    };

    let tried = try_mail_rule(
        &setup.access,
        &[mail_source("INBOX", &["t1"])],
        ACCOUNT,
        &candidate,
        &spec(None),
    )
    .unwrap();

    assert_eq!(tried.mails.len(), 2);
    assert_eq!(tried.before, 3);
    assert_eq!(tried.file_count(), 2);
    assert!(tried.mails[0].files[0].file.ends_with("Gesundheit/N2.txt"));
    assert_eq!(tried.mails[0].subject, "Invoice Termin 2");
}

#[test]
fn the_dry_run_counts_the_mails_whose_files_lie_in_the_target_already() {
    use crate::sorting::{try_mail_rule, MailCandidate};
    use ncrs_index::{Condition, RuleConditions, RuleSpec};

    let setup = Setup::new();
    let mut server = FakeServer::default();
    for (uid, subject) in [
        (1, "Invoice Termin"),
        (2, "Invoice Termin 2"),
        (3, "Invoice Other"),
    ] {
        add_mail(
            &setup,
            &mut server,
            uid,
            subject,
            &[("a.txt", &format!("Ref N{uid} pay"))],
        );
    }
    setup.write("T1/Gesundheit/N2.txt", "Ref N2 pay");
    setup.write("T1/Gesundheit/N3.txt", "Ref N3 pay");
    let spec = |extra: Option<&str>| {
        let mut conditions = vec![Condition::new(ConditionKind::Subject, "Invoice")];
        conditions.extend(extra.map(|word| Condition::new(ConditionKind::Subject, word)));
        RuleSpec {
            conditions: RuleConditions::all_of(conditions),
            confirmed: false,
            ..crate::sorting::test_support::rule_spec(
                ConditionKind::Subject,
                "Invoice",
                "Gesundheit/{number}",
            )
        }
    };
    let candidate = MailCandidate {
        target: id("t1"),
        replaces: None,
        spec: spec(Some("Termin")),
    };

    let tried = try_mail_rule(
        &setup.access,
        &[mail_source("INBOX", &["t1"])],
        ACCOUNT,
        &candidate,
        &spec(None),
    )
    .unwrap();

    assert_eq!((tried.mails.len(), tried.lying), (2, 1));
    assert_eq!((tried.before, tried.before_lying), (3, 2));
}

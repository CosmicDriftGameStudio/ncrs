use super::*;
use crate::execute::SkipReason;
use crate::sorting::reread_mail;
use crate::sorting::run::PlaceOutcome;

/// The run of one mail whose attachment found its name taken, with the user's answer.
fn request_with_answer(
    plan: &MailPlan,
    mail: DocumentId,
    answer: Option<NameAnswer>,
) -> MailRunRequest {
    let row = row_of(plan, mail);
    let attachments = row
        .attachments
        .iter()
        .filter_map(|attachment| match &attachment.state {
            RowState::NameTaken { place, .. } => Some(MailRunAttachment {
                document: attachment.document,
                part: attachment.part.clone(),
                hash: attachment.hash,
                places: vec![(place.target.clone(), place.relative.clone())],
                on_taken: answer,
            }),
            _ => None,
        })
        .collect();
    MailRunRequest {
        name: "mail".to_owned(),
        source: plan.source.clone(),
        automatic: false,
        entries: vec![MailRunEntry {
            mail,
            place: row.place.clone(),
            rule: row.rule,
            changed: true,
            attachments,
            move_to_folder: None,
        }],
    }
}

fn taken_setup() -> (Setup, FakeServer, DocumentId) {
    let setup = Setup::new();
    let mut server = FakeServer::default();
    invoice_rule(&setup);
    let mail = add_mail(
        &setup,
        &mut server,
        1,
        "Invoice one",
        &[("y.txt", "Ref A1 new")],
    );
    setup.write("T1/Invoices/A1.txt", "old content");
    (setup, server, mail)
}

#[test]
fn without_an_answer_a_taken_name_leaves_the_mail_and_the_file_alone() {
    let (setup, server, mail) = taken_setup();
    let plan = plan_of(&setup, &mail_source("INBOX", &["t1"]));

    let report = run_plan(&setup, &server, &request_with_answer(&plan, mail, None));

    assert!(matches!(
        report.entries[0].1,
        MailOutcome::Incomplete(PlaceOutcome::Skipped(SkipReason::TargetExists))
    ));
    assert_eq!(
        fs::read_to_string(setup.path("T1/Invoices/A1.txt")).unwrap(),
        "old content"
    );
    assert!(!setup.path("T1/Invoices/A1 (2).txt").exists());
}

#[test]
fn the_suffix_answer_files_beside_the_old_file_with_the_next_free_number() {
    let (setup, server, mail) = taken_setup();
    setup.write("T1/Invoices/A1 (2).txt", "second");
    let plan = plan_of(&setup, &mail_source("INBOX", &["t1"]));

    let report = run_plan(
        &setup,
        &server,
        &request_with_answer(&plan, mail, Some(NameAnswer::Suffix)),
    );

    assert_eq!(
        report.entries[0].1,
        MailOutcome::Filed {
            files: 1,
            moved: false,
            placed: vec![setup.path("T1/Invoices/A1 (3).txt")]
        }
    );
    assert_eq!(
        fs::read_to_string(setup.path("T1/Invoices/A1.txt")).unwrap(),
        "old content"
    );
    assert_eq!(
        fs::read_to_string(setup.path("T1/Invoices/A1 (3).txt")).unwrap(),
        "Ref A1 new"
    );
}

#[test]
fn the_replace_answer_trashes_the_old_file_and_the_undo_puts_it_back() {
    let (setup, server, mail) = taken_setup();
    let plan = plan_of(&setup, &mail_source("INBOX", &["t1"]));

    let report = run_plan(
        &setup,
        &server,
        &request_with_answer(&plan, mail, Some(NameAnswer::Replace)),
    );

    assert!(matches!(
        report.entries[0].1,
        MailOutcome::Filed { files: 1, .. }
    ));
    assert_eq!(
        fs::read_to_string(setup.path("T1/Invoices/A1.txt")).unwrap(),
        "Ref A1 new"
    );

    let undone = undo_mail_run(&setup.access, &server, report.run.unwrap()).unwrap();

    assert_eq!(undone.files.left, 0);
    assert_eq!(
        fs::read_to_string(setup.path("T1/Invoices/A1.txt")).unwrap(),
        "old content"
    );
}

#[test]
fn undoing_one_replaced_mail_puts_its_old_file_back_too() {
    let (setup, server, mail) = taken_setup();
    let plan = plan_of(&setup, &mail_source("INBOX", &["t1"]));
    let report = run_plan(
        &setup,
        &server,
        &request_with_answer(&plan, mail, Some(NameAnswer::Replace)),
    );

    let undone = undo_mail_item(&setup.access, &server, report.run.unwrap(), mail).unwrap();

    assert_eq!(undone.files.left, 0);
    assert_eq!(
        fs::read_to_string(setup.path("T1/Invoices/A1.txt")).unwrap(),
        "old content"
    );
}

#[test]
fn the_three_causes_of_a_changed_mail_come_out_apart() {
    let setup = Setup::new();
    let mut server = FakeServer::default();
    invoice_rule(&setup);
    let moved = add_mail(
        &setup,
        &mut server,
        1,
        "Invoice one",
        &[("x.txt", "Ref A1")],
    );
    let gone = add_mail(
        &setup,
        &mut server,
        2,
        "Invoice two",
        &[("y.txt", "Ref A2")],
    );
    let altered = add_mail(
        &setup,
        &mut server,
        3,
        "Invoice three",
        &[("z.txt", "Ref A3")],
    );
    let plan = plan_of(&setup, &mail_source("INBOX", &["t1"]));
    setup.index(|index| index.mark_gone(moved, Utc::now()).unwrap());
    server.parts.remove(&(2, "1".to_owned()));
    server
        .parts
        .insert((3, "1".to_owned()), b"Ref A3 altered".to_vec());

    let report = run_plan(&setup, &server, &request_of_plan(&plan, &[], false));

    let outcome_of = |mail| {
        report
            .entries
            .iter()
            .find(|(id, _)| *id == mail)
            .unwrap()
            .1
            .clone()
    };
    assert_eq!(outcome_of(moved), MailOutcome::MovedAway);
    assert_eq!(outcome_of(gone), MailOutcome::GoneOnServer);
    assert_eq!(outcome_of(altered), MailOutcome::AttachmentChanged);
}

#[test]
fn reading_a_mail_again_replaces_what_the_plan_knows_of_its_attachment() {
    let setup = Setup::new();
    let mut server = FakeServer::default();
    invoice_rule(&setup);
    let mail = add_mail(
        &setup,
        &mut server,
        1,
        "Invoice one",
        &[("x.txt", "Ref A1 old")],
    );
    let source = mail_source("INBOX", &["t1"]);
    let before = attachment_of(row_of(&plan_of(&setup, &source), mail), "x.txt").hash;
    server
        .parts
        .insert((1, "1".to_owned()), b"Ref A1 new".to_vec());

    let read = reread_mail(&setup.access, &server, &mail_place("INBOX", 1), mail).unwrap();

    assert_eq!(read, 1);
    let after = attachment_of(row_of(&plan_of(&setup, &source), mail), "x.txt").hash;
    assert_ne!(after, before);
    assert_eq!(after, hash_of(&setup, "Ref A1 new"));
}

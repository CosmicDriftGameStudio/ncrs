use super::*;

#[test]
fn a_mail_with_an_attachment_of_a_rule_that_asks_first_is_not_filed_automatically() {
    let setup = Setup::new();
    let mut server = FakeServer::default();
    let automatic = setup.rule_on(
        "t1",
        ConditionKind::AttachmentName,
        "*.csv",
        "Tables/{number}",
    );
    let asking = setup.rule_on(
        "t2",
        ConditionKind::AttachmentName,
        "*.pdf",
        "Scans/{number}",
    );
    setup.index(|index| {
        index
            .set_rule_stage(automatic, RuleStage::Automatic)
            .unwrap();
        index.set_rule_stage(asking, RuleStage::WithOk).unwrap();
    });
    let only_automatic = add_mail(&setup, &mut server, 1, "Numbers", &[("a.csv", "Ref A1")]);
    let mixed = add_mail(
        &setup,
        &mut server,
        2,
        "Mixed",
        &[("b.csv", "Ref B2"), ("c.pdf", "Ref C3")],
    );
    let plan = plan_of(&setup, &mail_source("INBOX", &["t1", "t2"]));
    assert_eq!(row_of(&plan, mixed).rule, Some(automatic));
    assert!(matches!(
        &attachment_of(row_of(&plan, mixed), "c.pdf").state,
        RowState::Place(place) if place.rule == asking
    ));

    let chosen: Vec<DocumentId> = automatic_entries(&plan)
        .iter()
        .map(|entry| entry.mail)
        .collect();

    assert_eq!(chosen, [only_automatic]);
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
fn a_mail_whose_file_name_cannot_be_made_gets_no_rule_of_its_own() {
    let setup = Setup::new();
    let mut server = FakeServer::default();
    let original = setup.rule_on(
        "t1",
        ConditionKind::Subject,
        "Invoice",
        "Invoices/{original}",
    );
    let dated = setup.rule_on("t2", ConditionKind::Subject, "Letter", "{year}/{original}");
    setup.index(|index| {
        index
            .set_rule_stage(original, RuleStage::Automatic)
            .unwrap();
        index
            .set_rule_mail_move_to(original, Some("Filed"))
            .unwrap();
    });
    let nameless = add_mail(&setup, &mut server, 1, "Invoice Ref A1", &[]);
    let undated = add_mail(&setup, &mut server, 2, "Letter Ref B2", &[]);

    let plan = plan_of(&setup, &mail_source("INBOX", &["t1", "t2"]));

    assert_eq!(row_of(&plan, nameless).rule, None);
    assert_eq!(row_of(&plan, undated).rule, Some(dated));
    assert!(automatic_entries(&plan).is_empty());
}

use super::*;

fn hits(setup: &Setup, rule: RuleId) -> u64 {
    let all = setup.index(|index| index.rule_hits().unwrap());
    all.get(&rule).copied().unwrap_or(0)
}

#[test]
fn every_attachment_counts_for_its_own_rule_until_the_run_is_taken_back() {
    let setup = Setup::new();
    let mut server = FakeServer::default();
    let tables = setup.rule_on(
        "t1",
        ConditionKind::AttachmentName,
        "*.csv",
        "Tables/{number}",
    );
    let scans = setup.rule_on(
        "t2",
        ConditionKind::AttachmentName,
        "*.pdf",
        "Scans/{number}",
    );
    add_mail(
        &setup,
        &mut server,
        1,
        "Mixed",
        &[("b.csv", "Ref B2"), ("c.pdf", "Ref C3")],
    );
    let plan = plan_of(&setup, &mail_source("INBOX", &["t1", "t2"]));

    let report = run_plan(&setup, &server, &request_of_plan(&plan, &[], false));

    assert_eq!((hits(&setup, tables), hits(&setup, scans)), (1, 1));

    undo_mail_run(&setup.access, &server, report.run.unwrap(), None).unwrap();

    assert_eq!((hits(&setup, tables), hits(&setup, scans)), (0, 0));
}

#[test]
fn an_attachment_filed_by_an_automatic_run_counts_for_its_rule() {
    let setup = Setup::new();
    let mut server = FakeServer::default();
    let rule = invoice_rule(&setup);
    setup.index(|index| index.set_rule_stage(rule, RuleStage::Automatic).unwrap());
    add_mail(&setup, &mut server, 1, "Invoice", &[("a.txt", "Ref A1")]);
    let source = mail_source("INBOX", &["t1"]);
    let entries = automatic_entries(&plan_of(&setup, &source));
    assert_eq!(entries.len(), 1);

    run_plan(
        &setup,
        &server,
        &MailRunRequest {
            name: "mail".to_owned(),
            source,
            automatic: true,
            entries,
        },
    );

    assert_eq!(hits(&setup, rule), 1);
}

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

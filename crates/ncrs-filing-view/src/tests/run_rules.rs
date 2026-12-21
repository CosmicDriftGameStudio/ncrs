use super::*;

#[test]
fn only_a_place_the_rule_named_goes_into_the_run_with_its_rule() {
    let setup = setup();
    setup.write("Inbox/kept.txt", "invoice Ref A1");
    setup.write("Inbox/renamed.txt", "invoice Ref A2");
    setup.write("Inbox/moved.txt", "invoice Ref A3");
    let mut state = setup.planned();
    let shown = state.session.as_mut().unwrap();
    shown.changes.insert(
        PathBuf::from("renamed.txt"),
        Change::Places(vec![in_target("t1", "Invoices", "mine.txt")]),
    );
    shown.changes.insert(
        PathBuf::from("moved.txt"),
        Change::Places(vec![in_target("t2", "Letters", "A3.txt")]),
    );

    let entries = session(&state).entries();

    let rule_of = |name: &str| {
        let entry = entries.iter().find(|entry| entry.path.ends_with(name));
        entry.unwrap().places[0].rule
    };
    assert!(rule_of("kept.txt").is_some());
    assert_eq!(rule_of("renamed.txt"), rule_of("kept.txt"));
    assert_eq!(rule_of("moved.txt"), None);
}

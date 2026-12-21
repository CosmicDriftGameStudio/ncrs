use super::*;

fn hits(setup: &Setup, rule: RuleId) -> u64 {
    let all = setup.index(|index| index.rule_hits().unwrap());
    all.get(&rule).copied().unwrap_or(0)
}

#[test]
fn a_run_counts_for_the_rule_that_gave_the_place_until_it_is_taken_back() {
    let setup = Setup::new();
    let used = setup.rule("t1", "acme", "Acme/{number}");
    let unused = setup.rule("t1", "zorg", "Zorg/{number}");
    setup.write("Q1/a.txt", "acme Ref A1");
    let source = setup.source("Q1", &["t1"]);

    let report = setup.run(&source).unwrap();

    assert_eq!((hits(&setup, used), hits(&setup, unused)), (1, 0));

    setup.access.undo(report.run.unwrap()).unwrap();

    assert_eq!(hits(&setup, used), 0);
}

#[test]
fn a_run_of_the_watcher_counts_for_its_rule() {
    let setup = Setup::new();
    let rule = setup.rule("t1", "acme", "Acme/{number}");
    let source = setup.source("Q1", &["t1"]);
    setup.watch(&source);
    setup.write("Q1/a.txt", "acme Ref A1");

    setup.watch_after_reading(&source);

    assert!(setup.path("T1/Acme/A1.txt").exists());
    assert_eq!(hits(&setup, rule), 1);
}

#[test]
fn an_answered_question_counts_for_the_chosen_rule() {
    let setup = Setup::new();
    let other = setup.rule("t1", "acme", "Acme/{number}");
    let chosen = setup.rule("t2", "acme", "Both/{number}");
    let source = setup.source("Q1", &["t1", "t2"]);
    setup.watch(&source);
    setup.write("Q1/a.txt", "acme Ref A1");
    setup.watch_after_reading(&source);
    let question = open_questions(&setup.access, &source).unwrap().remove(0);

    let report = answer(
        &setup.access,
        &source,
        question.document,
        vec![(id("t2"), Path::new("Both").join("A1.txt"))],
        "answered",
        &mut Counting,
    )
    .unwrap();

    assert_eq!(report.done(), 1);
    assert_eq!((hits(&setup, chosen), hits(&setup, other)), (1, 0));
}

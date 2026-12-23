use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use chrono::NaiveDate;
use ncrs_index::{
    Condition, ConditionKind, FieldOrigin, FieldOrigins, KindLanguage, RuleConditions, RuleSpec,
};

use super::*;
use crate::sorting::{LocationTransfer, OnNoText, OnSeveralTargets, SortSource};

const PATTERN: &str = "{year}/{sender}/{date}_{number}";

/// Rule ids are only handed out by the index; the conditions are put in after
/// the index has stored a placeholder, so any spec can be tried.
fn rules_from(specs: &[RuleSpec]) -> Vec<Rule> {
    let dir = tempfile::TempDir::new().unwrap();
    let mut index = ncrs_index::Index::create_plain(&dir.path().join("index.db")).unwrap();
    for spec in specs {
        index
            .create_rule(&RuleSpec {
                conditions: RuleConditions::all_of(vec![Condition::new(
                    ConditionKind::Word,
                    "placeholder",
                )]),
                ..spec.clone()
            })
            .unwrap();
    }
    let mut rules = index.rules().unwrap();
    for (rule, spec) in rules.iter_mut().zip(specs) {
        rule.spec = spec.clone();
    }
    rules
}

fn spec(condition: Condition, pattern: &str) -> RuleSpec {
    RuleSpec {
        name: None,
        conditions: RuleConditions::all_of(vec![condition]),
        extract_number: None,
        extract_date: None,
        extract_amount: None,
        kind: None,
        tags: BTreeSet::new(),
        filing_pattern: pattern.to_owned(),
        confirmed: true,
        enabled: true,
    }
}

fn mentions(word: &str, pattern: &str) -> RuleSpec {
    spec(Condition::new(ConditionKind::Substring, word), pattern)
}

fn target(id: &str) -> SortTarget {
    SortTarget {
        id: TargetId::new(id).unwrap(),
        name: id.to_owned(),
        path: PathBuf::from(format!("/archive/{id}")),
        own_volume: None,
    }
}

fn id(text: &str) -> TargetId {
    TargetId::new(text).unwrap()
}

fn source(targets: &[&str]) -> SortSource {
    SortSource {
        path: PathBuf::from("/inbox"),
        include: String::new(),
        exclude: String::new(),
        targets: targets.iter().map(|text| id(text)).collect(),
        watch: true,
        transfer: LocationTransfer::Move,
        no_text: OnNoText::Ask,
        several: OnSeveralTargets::Ask,
        own_volume: None,
    }
}

fn letter() -> DocumentFields {
    DocumentFields {
        sender: Some("Acme".to_owned()),
        kind: Some("invoice".to_owned()),
        date: NaiveDate::from_ymd_opt(2026, 3, 1),
        number: Some("4711".to_owned()),
        ..DocumentFields::default()
    }
}

const TEXT: &str = "Acme Ltd, invoice 4711";

struct Case {
    text: Option<&'static str>,
    fields: DocumentFields,
    origins: FieldOrigins,
    known_at: Vec<PathBuf>,
    extension: &'static str,
    relative: &'static str,
}

fn case() -> Case {
    Case {
        text: Some(TEXT),
        fields: letter(),
        origins: FieldOrigins::default(),
        known_at: Vec::new(),
        extension: "pdf",
        relative: "scan.pdf",
    }
}

/// `per_target`: the target id and the specs of its rules, in order.
fn decide_case(case: &Case, source: &SortSource, per_target: &[(&str, Vec<RuleSpec>)]) -> RowState {
    let targets: Vec<(SortTarget, Vec<Rule>)> = per_target
        .iter()
        .map(|(name, specs)| (target(name), rules_from(specs)))
        .collect();
    let words = Words {
        kinds: Kinds::built_in(KindLanguage::English),
        sender_aliases: SenderAliases::default(),
    };
    let relative = Path::new(case.relative).with_extension(case.extension);
    let subject = Subject {
        relative: &relative,
        text: case.text,
        fields: &case.fields,
        origins: &case.origins,
        known_at: &case.known_at,
        mail: None,
    };
    let rules = targets
        .iter()
        .map(|(target, rules)| (target, rules.as_slice()));
    decide(&subject, &source.path, &source.targets, rules, &words)
}

fn fits(pattern: &str) -> Vec<(&'static str, Vec<RuleSpec>)> {
    vec![("t1", vec![mentions("acme", pattern)])]
}

fn placed(decision: RowState) -> Place {
    match decision {
        RowState::Place(place) => place,
        other => panic!("expected a file, got {other:?}"),
    }
}

#[test]
fn decide_gives_every_decision() {
    let one = source(&["t1"]);
    let two = source(&["t1", "t2"]);

    let filed = placed(decide_case(&case(), &one, &fits(PATTERN)));
    assert_eq!(filed.target, id("t1"));
    assert_eq!(filed.relative, Path::new("2026/Acme/2026-03-01_4711.pdf"));

    let both = vec![
        ("t1", vec![mentions("acme", "{year}/{sender}")]),
        ("t2", vec![mentions("invoice", "{kind}/{year}")]),
    ];
    match decide_case(&case(), &two, &both) {
        RowState::Several(places) => {
            let targets: Vec<_> = places.iter().map(|place| place.target.clone()).collect();
            assert_eq!(targets, [id("t1"), id("t2")]);
        }
        other => panic!("expected several, got {other:?}"),
    }

    assert_eq!(
        decide_case(&case(), &one, &[("t1", vec![mentions("zzz", PATTERN)])]),
        RowState::NoRule
    );

    let empty = Case {
        text: Some(""),
        ..case()
    };
    assert_eq!(decide_case(&empty, &one, &fits(PATTERN)), RowState::NoText);

    let unread = Case {
        text: None,
        ..case()
    };
    assert_eq!(
        decide_case(&unread, &one, &fits(PATTERN)),
        RowState::NotRead(ReadProblem::Unknown)
    );

    let numberless = Case {
        fields: DocumentFields {
            number: None,
            ..letter()
        },
        ..case()
    };
    assert!(matches!(
        decide_case(&numberless, &one, &fits(PATTERN)),
        RowState::MissingValue { target, field: Field::Number, .. } if target == id("t1")
    ));

    assert!(matches!(
        decide_case(&case(), &one, &fits("CON.{year}")),
        RowState::BadName { target, .. } if target == id("t1")
    ));

    let there = Case {
        known_at: vec![PathBuf::from("/archive/t1/2026/old.pdf")],
        ..case()
    };
    assert_eq!(
        decide_case(&there, &one, &fits(PATTERN)),
        RowState::AlreadyThere {
            target: id("t1"),
            path: PathBuf::from("/archive/t1/2026/old.pdf")
        }
    );
}

#[test]
fn a_negated_condition_on_a_file_without_text_is_no_text_not_a_match() {
    let not_paid = Condition {
        negated: true,
        ..Condition::new(ConditionKind::Substring, "paid")
    };
    let empty = Case {
        text: Some(""),
        ..case()
    };
    assert_eq!(
        decide_case(
            &empty,
            &source(&["t1"]),
            &[("t1", vec![spec(not_paid, PATTERN)])]
        ),
        RowState::NoText
    );
}

#[test]
fn a_missing_value_for_one_target_is_not_hidden_by_the_other_target() {
    let numberless = Case {
        fields: DocumentFields {
            number: None,
            ..letter()
        },
        ..case()
    };
    let both = vec![
        ("t1", vec![mentions("acme", "{year}/{number}")]),
        ("t2", vec![mentions("acme", "{year}/{sender}")]),
    ];
    assert!(matches!(
        decide_case(&numberless, &source(&["t1", "t2"]), &both),
        RowState::MissingValue { target, field: Field::Number, .. } if target == id("t1")
    ));
}

#[test]
fn a_value_a_model_read_triggers_no_condition() {
    let by_sender = vec![(
        "t1",
        vec![spec(Condition::new(ConditionKind::Sender, "Acme"), PATTERN)],
    )];
    let one = source(&["t1"]);
    let by_model = Case {
        text: Some("a letter without the name"),
        origins: FieldOrigins::default().with(
            Field::Sender,
            FieldOrigin::Ai {
                confidence_percent: 99,
            },
        ),
        ..case()
    };
    assert_eq!(decide_case(&by_model, &one, &by_sender), RowState::NoRule);

    let detected = Case {
        origins: FieldOrigins::default().with(Field::Sender, FieldOrigin::Detected),
        ..by_model
    };
    placed(decide_case(&detected, &one, &by_sender));
}

#[test]
fn a_model_value_fills_the_file_name_but_never_a_folder() {
    let by_model = Case {
        origins: FieldOrigins::default().with(
            Field::Sender,
            FieldOrigin::Ai {
                confidence_percent: 90,
            },
        ),
        ..case()
    };
    let one = source(&["t1"]);
    assert!(matches!(
        decide_case(&by_model, &one, &fits("{sender}/{date}")),
        RowState::MissingValue {
            field: Field::Sender,
            ..
        }
    ));
    let in_name = placed(decide_case(
        &by_model,
        &one,
        &fits("{year}/{date}_{sender}"),
    ));
    assert_eq!(in_name.relative, Path::new("2026/2026-03-01_Acme.pdf"));

    let unsure = Case {
        origins: FieldOrigins::default().with(
            Field::Sender,
            FieldOrigin::Ai {
                confidence_percent: 79,
            },
        ),
        ..by_model
    };
    assert!(matches!(
        decide_case(&unsure, &one, &fits("{year}/{date}_{sender}")),
        RowState::MissingValue {
            field: Field::Sender,
            ..
        }
    ));
}

#[test]
fn already_there_counts_per_target() {
    let there = Case {
        known_at: vec![PathBuf::from("/archive/t1/x.pdf")],
        ..case()
    };
    let only_first = vec![
        ("t1", vec![mentions("acme", "{year}")]),
        ("t2", vec![mentions("zzz", "{year}")]),
    ];
    assert!(matches!(
        decide_case(&there, &source(&["t1", "t2"]), &only_first),
        RowState::AlreadyThere { target, .. } if target == id("t1")
    ));

    let both = vec![
        ("t1", vec![mentions("acme", "{year}")]),
        ("t2", vec![mentions("acme", "{year}")]),
    ];
    let new_place = placed(decide_case(&there, &source(&["t1", "t2"]), &both));
    assert_eq!(new_place.target, id("t2"));
}

#[test]
fn only_the_targets_of_the_source_count_and_no_target_means_paused() {
    let both = vec![
        ("t1", vec![mentions("acme", "{year}")]),
        ("t2", vec![mentions("acme", "{year}")]),
    ];
    assert_eq!(
        placed(decide_case(&case(), &source(&["t2"]), &both)).target,
        id("t2")
    );
    assert_eq!(decide_case(&case(), &source(&[]), &both), RowState::NoRule);
}

#[test]
fn the_first_matching_rule_of_a_target_wins_and_the_rest_do_not_decide() {
    let rules = vec![(
        "t1",
        vec![
            mentions("zzz", "Z/{year}"),
            mentions("acme", "First/{year}"),
            mentions("acme", "Second/{year}"),
        ],
    )];
    let place = placed(decide_case(&case(), &source(&["t1"]), &rules));
    assert_eq!(place.relative, Path::new("First/2026.pdf"));
}

#[test]
fn an_unconfirmed_or_switched_off_rule_decides_nothing() {
    let unconfirmed = RuleSpec {
        confirmed: false,
        ..mentions("acme", PATTERN)
    };
    let off = RuleSpec {
        enabled: false,
        ..mentions("acme", PATTERN)
    };
    let one = source(&["t1"]);
    for rule in [unconfirmed, off] {
        assert_eq!(
            decide_case(&case(), &one, &[("t1", vec![rule])]),
            RowState::NoRule
        );
    }
}

#[test]
fn the_file_keeps_its_own_extension() {
    let one = source(&["t1"]);
    let cases = [
        ("pdf", "{year}/{number}.pdf", "2026/4711.pdf"),
        ("PDF", "{year}/{number}.pdf", "2026/4711.PDF"),
        ("PDF", "{year}/{number}", "2026/4711.PDF"),
        ("jpg", "{year}/{number}.pdf", "2026/4711.jpg"),
        ("jpg", "{year}/{number}", "2026/4711.jpg"),
        ("pdf", "{year}/Nr. {number}", "2026/Nr. 4711.pdf"),
        ("pdf", "{year}/v1.2_{number}", "2026/v1.2_4711.pdf"),
        ("pdf", "{year}/", "2026/2026-03-01_Acme_4711.pdf"),
    ];
    for (extension, pattern, expected) in cases {
        let with = Case {
            extension,
            ..case()
        };
        let place = placed(decide_case(&with, &one, &fits(pattern)));
        assert_eq!(place.relative, Path::new(expected), "{extension} {pattern}");
    }
}

#[test]
fn a_pattern_is_filled_as_typed_and_never_leaves_a_piece_out() {
    let one = source(&["t1"]);
    let long = "Bank/{sender}/{year}/{year}{month}{day}_{kind}_{number}.pdf";
    let place = placed(decide_case(&case(), &one, &fits(long)));
    assert_eq!(
        place.relative,
        Path::new("Bank/Acme/2026/20260301_Invoice_4711.pdf")
    );

    let numberless = Case {
        fields: DocumentFields {
            number: None,
            ..letter()
        },
        ..case()
    };
    assert!(matches!(
        decide_case(&numberless, &one, &fits(long)),
        RowState::MissingValue {
            field: Field::Number,
            ..
        }
    ));
    let dateless = Case {
        fields: DocumentFields {
            date: None,
            ..letter()
        },
        ..case()
    };
    assert!(matches!(
        decide_case(&dateless, &one, &fits("{sender}/")),
        RowState::MissingValue {
            field: Field::Date,
            ..
        }
    ));
}

#[test]
fn the_original_name_stays_in_the_file_name_and_never_in_a_folder() {
    let one = source(&["t1"]);
    let scan = Case {
        relative: "inbox/Scan 0042.pdf",
        ..case()
    };
    assert_eq!(
        placed(decide_case(&scan, &one, &fits("Bank/dkb/{original}"))).relative,
        Path::new("Bank/dkb/Scan 0042.pdf")
    );
    assert_eq!(
        placed(decide_case(&scan, &one, &fits("Bank/{date}_{original}"))).relative,
        Path::new("Bank/2026-03-01_Scan 0042.pdf")
    );
    assert!(matches!(
        decide_case(&scan, &one, &fits("{original}/{date}")),
        RowState::BadName { .. }
    ));
}

#[test]
fn a_day_in_iso_form_in_the_file_name_is_the_date_even_in_a_folder() {
    let one = source(&["t1"]);
    let name = "2024-04-06_Kontoauszug_9_2024_vom_05.04.2024.pdf";
    let model_date = Case {
        relative: name,
        fields: DocumentFields {
            date: NaiveDate::from_ymd_opt(2024, 9, 30),
            ..letter()
        },
        origins: FieldOrigins::default().with(
            Field::Date,
            FieldOrigin::Ai {
                confidence_percent: 90,
            },
        ),
        ..case()
    };
    assert_eq!(
        placed(decide_case(
            &model_date,
            &one,
            &fits("Bank/dkb/{year}/{original}")
        ))
        .relative,
        Path::new("Bank/dkb/2024/2024-04-06_Kontoauszug_9_2024_vom_05.04.2024.pdf")
    );

    let without_iso = Case {
        relative: "Kontoauszug_vom_05.04.2024.pdf",
        ..model_date
    };
    assert!(matches!(
        decide_case(&without_iso, &one, &fits("Bank/dkb/{year}/{original}")),
        RowState::MissingValue {
            field: Field::Date,
            ..
        }
    ));

    let dated_in_text = Case {
        text: Some("Acme Ltd\nRechnungsdatum: 05.04.2025\n"),
        ..without_iso
    };
    assert_eq!(
        placed(decide_case(
            &dated_in_text,
            &one,
            &fits("Bank/dkb/{year}/{original}")
        ))
        .relative,
        Path::new("Bank/dkb/2025/Kontoauszug_vom_05.04.2024.pdf")
    );
}

#[test]
fn a_date_the_user_set_is_not_replaced_by_the_day_in_the_file_name() {
    let one = source(&["t1"]);
    let set_by_user = Case {
        relative: "2024-04-06_Kontoauszug.pdf",
        fields: DocumentFields {
            date: NaiveDate::from_ymd_opt(2024, 9, 30),
            ..letter()
        },
        ..case()
    };
    let filed = placed(decide_case(
        &set_by_user,
        &one,
        &fits("Bank/{year}/{original}"),
    ));
    assert_eq!(
        filed.relative,
        Path::new("Bank/2024/2024-04-06_Kontoauszug.pdf")
    );
    assert_eq!(filed.fields.date, NaiveDate::from_ymd_opt(2024, 9, 30));

    let set_to_another_year = Case {
        fields: DocumentFields {
            date: NaiveDate::from_ymd_opt(2025, 1, 2),
            ..letter()
        },
        ..set_by_user
    };
    assert_eq!(
        placed(decide_case(
            &set_to_another_year,
            &one,
            &fits("Bank/{year}/{original}")
        ))
        .relative,
        Path::new("Bank/2025/2024-04-06_Kontoauszug.pdf")
    );
}

#[test]
fn the_day_in_the_file_name_is_stored_as_the_date_and_beats_the_text() {
    let one = source(&["t1"]);
    let model_date = Case {
        relative: "2024-04-06_Kontoauszug.pdf",
        text: Some("Acme Ltd\nRechnungsdatum: 05.04.2025\n"),
        fields: DocumentFields {
            date: NaiveDate::from_ymd_opt(2024, 9, 30),
            ..letter()
        },
        origins: FieldOrigins::default().with(
            Field::Date,
            FieldOrigin::Ai {
                confidence_percent: 90,
            },
        ),
        ..case()
    };
    let filed = placed(decide_case(
        &model_date,
        &one,
        &fits("Bank/{year}/{original}"),
    ));
    assert_eq!(
        filed.relative,
        Path::new("Bank/2024/2024-04-06_Kontoauszug.pdf")
    );
    assert_eq!(filed.fields.date, NaiveDate::from_ymd_opt(2024, 4, 6));

    let from_text = Case {
        relative: "Kontoauszug.pdf",
        ..model_date
    };
    let from_text_filed = placed(decide_case(
        &from_text,
        &one,
        &fits("Bank/{year}/{original}"),
    ));
    assert_eq!(
        from_text_filed.relative,
        Path::new("Bank/2025/Kontoauszug.pdf")
    );
    assert_eq!(
        from_text_filed.fields.date,
        NaiveDate::from_ymd_opt(2025, 4, 5)
    );
}

#[test]
fn a_long_original_name_is_kept_whole() {
    let one = source(&["t1"]);
    let name = "Kosteninformation zu Wertpapier MAINFIRST - GERMANY FUND INHABER-ANTEILE A O.N.  vom 09.12.2019, 19_30 zu Depot 500853973";
    let long = Case {
        relative: "Kosteninformation zu Wertpapier MAINFIRST - GERMANY FUND INHABER-ANTEILE A O.N.  vom 09.12.2019, 19_30 zu Depot 500853973.pdf",
        ..case()
    };
    assert_eq!(
        placed(decide_case(&long, &one, &fits("Bank/dkb/{original}"))).relative,
        Path::new("Bank/dkb").join(format!("{name}.pdf"))
    );
}

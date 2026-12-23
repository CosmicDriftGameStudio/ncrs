use super::*;
use crate::condition_editor::ConditionEdit;
use crate::rules_page::fixtures::rule_id;
use ncrs_index::KindLanguage;

fn stored_rule() -> Rule {
    Rule {
        id: rule_id(1),
        position: 1,
        origin: RuleOrigin::Suggestion,
        target: TargetId::main(),
        spec: RuleSpec {
            name: Some("Rent".to_owned()),
            conditions: RuleConditions::any_of(vec![
                Condition::new(ConditionKind::Word, "rent"),
                Condition::not(ConditionKind::Sender, "Agency B"),
            ]),
            extract_number: None,
            extract_date: Some(r"\d{4}-\d{2}-\d{2}".to_owned()),
            extract_amount: None,
            kind: Some("Invoice".to_owned()),
            tags: BTreeSet::from(["tax".to_owned(), "office".to_owned()]),
            filing_pattern: "{year}/{sender}/".to_owned(),
            confirmed: true,
            enabled: false,
        },
    }
}

fn second_target() -> TargetId {
    TargetId::new("t2").unwrap()
}

fn filled_new() -> RuleForm {
    let mut form = RuleForm::new();
    form.update(RuleFormMessage::Condition(ConditionEdit::Value(
        0,
        "  Telekom ".to_owned(),
    )));
    form.update(RuleFormMessage::Pattern("{year}/{sender}/".to_owned()));
    form
}

#[test]
fn a_new_form_starts_with_one_empty_word_row_and_no_pattern() {
    let form = RuleForm::new();

    assert_eq!(form.conditions.rows.len(), 1);
    assert_eq!(form.conditions.rows[0].kind, ConditionKind::Word);
    assert_eq!(form.conditions.rows[0].value, "");
    assert_eq!(form.pattern, "");
    assert_eq!(form.destination, TargetId::main());
    assert!(!form.is_valid());
}

#[test]
fn a_form_is_valid_only_with_a_row_and_good_values() {
    let edits = [
        ConditionEdit::Value(0, " ".to_owned()),
        ConditionEdit::Kind(0, ConditionKind::Regex),
        ConditionEdit::Kind(0, ConditionKind::Iban),
        ConditionEdit::Remove(0),
    ];
    for edit in edits {
        let mut form = filled_new();
        form.update(RuleFormMessage::Condition(ConditionEdit::Value(
            0,
            "[".to_owned(),
        )));
        assert!(form.is_valid(), "a bracket is a word");
        form.update(RuleFormMessage::Condition(edit.clone()));
        assert!(!form.is_valid(), "{edit:?}");
    }
}

#[test]
fn an_edit_form_starts_from_the_rule_and_its_target() {
    let mut rule = stored_rule();
    rule.target = second_target();
    let form = RuleForm::edit(&rule);

    assert_eq!(form.name, "Rent");
    assert_eq!(form.destination, second_target());
    assert_eq!(form.pattern, "{year}/{sender}/");
    assert_eq!(
        form.tags,
        BTreeSet::from(["office".to_owned(), "tax".to_owned()])
    );
    assert_eq!(form.conditions.rows.len(), 2);
    assert!(form.is_valid());
}

#[test]
fn nothing_is_reported_before_the_first_save_attempt() {
    let mut form = RuleForm::new();
    assert!(!form.problems().no_target);

    assert_eq!(form.save_request(), None);

    let problems = form.problems();
    assert!(problems.no_target);
    assert_eq!(problems.conditions, vec![Some(ConditionProblem::Empty)]);
}

#[test]
fn a_rule_without_a_condition_cannot_be_saved() {
    let mut form = filled_new();
    form.update(RuleFormMessage::Condition(ConditionEdit::Remove(0)));

    assert_eq!(form.save_request(), None);
    assert!(form.problems().no_condition);
}

#[test]
fn a_rule_without_a_pattern_cannot_be_saved() {
    let mut form = filled_new();
    form.update(RuleFormMessage::Pattern("  ".to_owned()));

    assert_eq!(form.save_request(), None);
    assert!(form.problems().no_target);
}

#[test]
fn a_pattern_with_an_unknown_block_names_it_and_blocks_save_and_try() {
    let mut form = filled_new();
    form.update(RuleFormMessage::Pattern("{year}/{colour}".to_owned()));

    assert_eq!(
        form.problems().unknown_placeholder.as_deref(),
        Some("colour")
    );
    let generation = form.restart_try();
    assert_eq!(form.try_request(generation), None);
    assert_eq!(form.live_try.status, TryStatus::Idle);
    assert_eq!(form.save_request(), None);
}

#[test]
fn a_chip_adds_its_block_to_the_pattern() {
    let mut form = RuleForm::new();

    form.update(RuleFormMessage::PatternChip("year"));
    form.update(RuleFormMessage::Pattern(format!("{}/", form.pattern)));
    form.update(RuleFormMessage::PatternChip("sender"));

    assert_eq!(form.pattern, "{year}/{sender}");
    assert_eq!(form.problems().unknown_placeholder, None);
}

#[test]
fn tags_are_added_normalised_and_removed() {
    let mut form = RuleForm::new();

    form.update(RuleFormMessage::TagInput("  Steuer ".to_owned()));
    form.update(RuleFormMessage::AddTag);
    form.update(RuleFormMessage::TagInput("steuer".to_owned()));
    form.update(RuleFormMessage::AddTag);
    form.update(RuleFormMessage::TagInput("  ".to_owned()));
    form.update(RuleFormMessage::AddTag);
    form.update(RuleFormMessage::TagInput("Büro".to_owned()));
    form.update(RuleFormMessage::AddTag);

    assert_eq!(form.tags.len(), 2);
    assert_eq!(form.tag_input, "");
    let first = form.tags.iter().next().cloned().unwrap();
    form.update(RuleFormMessage::RemoveTag(first));
    assert_eq!(form.tags.len(), 1);
}

#[test]
fn a_new_form_saves_a_confirmed_enabled_rule_in_its_target_once() {
    let mut form = filled_new().in_target(second_target());
    form.update(RuleFormMessage::Name("  Telekom bills ".to_owned()));

    let first = form.save_request().unwrap();
    let second = form.save_request();

    assert_eq!(second, None);
    let RuleSave::Create {
        spec,
        origin,
        target,
    } = first
    else {
        panic!("not a create");
    };
    assert_eq!(origin, RuleOrigin::Hand);
    assert_eq!(target, second_target());
    assert_eq!(
        spec.conditions,
        RuleConditions::all_of(vec![Condition::new(ConditionKind::Word, "Telekom")])
    );
    assert_eq!(spec.name.as_deref(), Some("Telekom bills"));
    assert_eq!(spec.kind, None);
    assert_eq!(spec.filing_pattern, "{year}/{sender}/");
    assert!(spec.confirmed && spec.enabled);
    assert!(spec.extract_date.is_none() && spec.extract_number.is_none());
}

#[test]
fn a_blank_name_is_no_name() {
    let mut form = filled_new();
    form.update(RuleFormMessage::Name("   ".to_owned()));

    let RuleSave::Create { spec, .. } = form.save_request().unwrap() else {
        panic!("not a create");
    };

    assert_eq!(spec.name, None);
}

#[test]
fn changing_the_target_of_an_edit_asks_for_the_move_and_the_same_target_does_not() {
    let rule = stored_rule();
    let mut form = RuleForm::edit(&rule);
    let RuleSave::Update(_, _, unchanged) = form.save_request().unwrap() else {
        panic!("not an update");
    };
    assert_eq!(unchanged, None);

    let mut moved = RuleForm::edit(&rule);
    moved.update(RuleFormMessage::Destination(second_target()));
    let RuleSave::Update(_, _, target) = moved.save_request().unwrap() else {
        panic!("not an update");
    };

    assert_eq!(target, Some(second_target()));
}

#[test]
fn a_read_folder_condition_survives_opening_and_saving_the_form() {
    for negated in [false, true] {
        let mut rule = stored_rule();
        let condition = Condition {
            kind: ConditionKind::ReadFolder,
            value: "/Users/alex/Scans".to_owned(),
            negated,
        };
        rule.spec.conditions = RuleConditions::all_of(vec![condition.clone()]);
        let mut form = RuleForm::edit(&rule);
        assert!(form
            .conditions
            .kind_choices(0)
            .contains(&ConditionKind::ReadFolder));

        let RuleSave::Update(_, spec, _) = form.save_request().unwrap() else {
            panic!("not an update");
        };

        assert_eq!(spec.conditions, RuleConditions::all_of(vec![condition]));
    }
}

#[test]
fn an_edit_form_keeps_what_it_does_not_show() {
    let rule = stored_rule();
    let mut form = RuleForm::edit(&rule);
    form.update(RuleFormMessage::PatternChip("month"));
    form.update(RuleFormMessage::TagInput("home".to_owned()));
    form.update(RuleFormMessage::AddTag);

    let RuleSave::Update(id, spec, _) = form.save_request().unwrap() else {
        panic!("not an update");
    };

    assert_eq!(id, rule.id);
    assert_eq!(spec.filing_pattern, "{year}/{sender}/{month}");
    assert_eq!(spec.kind.as_deref(), Some("Invoice"));
    assert_eq!(spec.tags.len(), 3);
    assert_eq!(spec.extract_date, rule.spec.extract_date);
    assert_eq!(spec.conditions, rule.spec.conditions);
    assert!(!spec.enabled && spec.confirmed);
}

#[test]
fn a_failed_save_keeps_the_form_and_allows_another_try() {
    let mut form = filled_new();
    form.save_request().unwrap();

    form.save_failed("invalid regex".to_owned());

    assert_eq!(form.failure.as_deref(), Some("invalid regex"));
    assert!(form.save_request().is_some());
    assert_eq!(form.failure, None);
}

fn prefill() -> RulePrefill {
    RulePrefill {
        sender: "Company A".to_owned(),
        kind: "Invoice".to_owned(),
        tags: BTreeSet::from(["tax".to_owned()]),
        pattern: "Firma A/{year}/{sender}/".to_owned(),
    }
}

#[test]
fn a_form_from_a_document_asks_for_the_words_the_document_really_has() {
    let form = RuleForm::from_document(
        prefill(),
        &Kinds::built_in(KindLanguage::English),
        Some("Invoice 4711 of COMPANY A, thank you"),
    );

    assert_eq!(form.target, RuleFormTarget::FromDocument);
    assert_eq!(
        form.conditions.conditions(),
        RuleConditions::all_of(vec![
            Condition::new(ConditionKind::Word, "Company A"),
            Condition::new(ConditionKind::Word, "Invoice"),
        ])
    );
    assert_eq!(form.name, "Company A");
    assert_eq!(form.tags, BTreeSet::from(["tax".to_owned()]));
    assert_eq!(form.pattern, "Firma A/{year}/{sender}/");
    assert!(form.is_valid());
}

#[test]
fn a_form_from_a_document_leaves_out_what_the_text_does_not_say() {
    let form = RuleForm::from_document(
        prefill(),
        &Kinds::built_in(KindLanguage::English),
        Some("Statement of company a"),
    );

    assert_eq!(
        form.conditions.conditions(),
        RuleConditions::all_of(vec![Condition::new(ConditionKind::Word, "Company A")])
    );
}

#[test]
fn a_form_from_a_document_without_its_text_asks_for_the_tags_in_the_language() {
    let mut form = RuleForm::from_document(prefill(), &Kinds::built_in(KindLanguage::German), None);

    assert_eq!(
        form.conditions.conditions(),
        RuleConditions::all_of(vec![
            Condition::new(ConditionKind::Tag, "rechnung"),
            Condition::new(ConditionKind::Tag, "company-a"),
        ])
    );
    let RuleSave::Create { spec, .. } = form.save_request().unwrap() else {
        panic!("not a create");
    };
    assert_eq!(spec.kind.as_deref(), Some("invoice"));
}

#[test]
fn a_form_from_a_document_without_a_pattern_has_none_and_cannot_be_saved() {
    let mut form = RuleForm::from_document(
        RulePrefill {
            pattern: "  ".to_owned(),
            sender: String::new(),
            kind: String::new(),
            ..prefill()
        },
        &Kinds::built_in(KindLanguage::English),
        None,
    );

    assert_eq!(form.pattern, "");
    assert_eq!(form.conditions.rows.len(), 1);
    assert_eq!(form.conditions.rows[0].value, "");
    assert_eq!(form.save_request(), None);
}

#[test]
fn a_form_from_a_document_saves_a_rule_with_the_origin_filing_and_its_kind() {
    let mut form =
        RuleForm::from_document(prefill(), &Kinds::built_in(KindLanguage::English), None);

    let RuleSave::Create { spec, origin, .. } = form.save_request().unwrap() else {
        panic!("not a create");
    };

    assert_eq!(origin, RuleOrigin::Filing);
    assert!(spec.confirmed && spec.enabled);
    assert_eq!(spec.kind.as_deref(), Some("invoice"));
    assert_eq!(spec.tags, BTreeSet::from(["tax".to_owned()]));
}

#[test]
fn a_form_from_a_suggestion_confirms_it_and_keeps_what_it_does_not_show() {
    let rule = stored_rule();
    let mut form = RuleForm::from_suggestion(&rule);
    assert_eq!(form.target, RuleFormTarget::FromSuggestion(rule.clone()));
    form.update(RuleFormMessage::Pattern("{year}/".to_owned()));

    let RuleSave::ConfirmSuggestion(id, spec, _) = form.save_request().unwrap() else {
        panic!("not a confirmation");
    };

    assert_eq!(id, rule.id);
    assert_eq!(spec.filing_pattern, "{year}/");
    assert_eq!(spec.extract_date, rule.spec.extract_date);
    assert_eq!(spec.conditions, rule.spec.conditions);
}

#[test]
fn an_edit_waits_and_only_the_latest_generation_sends_a_request_for_its_target() {
    let mut form = filled_new().in_target(second_target());
    let first = form.restart_try();
    assert_eq!(form.live_try.status, TryStatus::Waiting);
    form.update(RuleFormMessage::Pattern("{year}/".to_owned()));
    let second = form.restart_try();

    assert_ne!(first, second);
    assert_eq!(form.try_request(first), None);
    assert_eq!(form.live_try.status, TryStatus::Waiting);
    let request = form.try_request(second).unwrap();
    assert_eq!(form.live_try.status, TryStatus::Running);
    assert_eq!(request.target, second_target());
    assert_eq!(request.rule.replaces, None);
    assert_eq!(request.rule.spec.filing_pattern, "{year}/");
    assert!(request.rule.spec.confirmed && request.rule.spec.enabled);
    assert!(!form.conditions.show_empty_problems);
}

#[test]
fn an_answer_of_an_older_generation_is_dropped() {
    let mut form = filled_new();
    let first = form.restart_try();
    form.try_request(first).unwrap();
    let second = form.restart_try();

    form.try_answered(first, Ok(SortTry::default()));
    assert_eq!(form.live_try.status, TryStatus::Waiting);
    form.try_request(second).unwrap();
    form.try_answered(second, Ok(SortTry::default()));

    assert_eq!(form.live_try.status, TryStatus::Ready(SortTry::default()));
    form.try_answered(first, Err("late".to_owned()));
    assert_eq!(form.live_try.status, TryStatus::Ready(SortTry::default()));
}

#[test]
fn conditions_that_cannot_be_tried_send_nothing() {
    let mut empty_row = RuleForm::new();
    let generation = empty_row.restart_try();
    assert_eq!(empty_row.try_request(generation), None);
    assert_eq!(empty_row.live_try.status, TryStatus::Idle);

    let mut broken_regex = filled_new();
    broken_regex.update(RuleFormMessage::Condition(ConditionEdit::Kind(
        0,
        ConditionKind::Regex,
    )));
    broken_regex.update(RuleFormMessage::Condition(ConditionEdit::Value(
        0,
        "(".to_owned(),
    )));
    let broken_generation = broken_regex.restart_try();
    assert_eq!(broken_regex.try_request(broken_generation), None);
    assert_eq!(broken_regex.live_try.status, TryStatus::Idle);
}

#[test]
fn the_try_of_an_edit_replaces_the_stored_rule() {
    let rule = stored_rule();
    let mut form = RuleForm::edit(&rule);
    let generation = form.restart_try();

    let request = form.try_request(generation).unwrap();

    assert_eq!(request.rule.replaces, Some(rule.id));
    assert_eq!(request.rule.spec.extract_date, rule.spec.extract_date);
}

fn mail_of(folder: Option<&str>, stage: RuleStage, oks: u32) -> RuleMail {
    RuleMail {
        move_to_folder: folder.map(str::to_owned),
        stage,
        unchanged_oks: oks,
    }
}

#[test]
fn an_unchanged_mail_part_writes_nothing_and_is_no_edit() {
    let form =
        RuleForm::edit(&stored_rule()).with_mail(&mail_of(Some("Filed"), RuleStage::WithOk, 1));

    assert_eq!(form.mail_write(), MailWrite::default());
    assert!(!form.is_edited());
    assert!(!form.is_changed());
}

#[test]
fn a_changed_folder_or_stage_is_written_and_counts_as_an_edit() {
    let mut form =
        RuleForm::edit(&stored_rule()).with_mail(&mail_of(Some("Filed"), RuleStage::WithOk, 3));

    form.update(RuleFormMessage::MailMoveTo("  Archive ".to_owned()));
    form.update(RuleFormMessage::SetStage(RuleStage::Automatic));

    assert_eq!(
        form.mail_write(),
        MailWrite {
            move_to: Some(Some("Archive".to_owned())),
            stage: Some(RuleStage::Automatic),
        }
    );
    assert!(form.is_edited());
    assert!(form.is_changed());
}

#[test]
fn an_emptied_folder_leaves_the_mail_where_it_is() {
    let mut form =
        RuleForm::edit(&stored_rule()).with_mail(&mail_of(Some("Filed"), RuleStage::WithOk, 0));

    form.update(RuleFormMessage::MailMoveTo(String::new()));

    assert_eq!(
        form.mail_write(),
        MailWrite {
            move_to: Some(None),
            stage: None,
        }
    );
}

#[test]
fn automatic_with_too_few_oks_asks_first_and_the_question_can_be_backed_out_of() {
    let mut form = RuleForm::edit(&stored_rule()).with_mail(&mail_of(None, RuleStage::WithOk, 1));

    form.update(RuleFormMessage::SetStage(RuleStage::Automatic));
    assert!(form.confirming_automatic);
    assert_eq!(form.stage, RuleStage::WithOk);

    form.update(RuleFormMessage::CancelAutomatic);
    assert!(!form.confirming_automatic);
    assert_eq!(form.stage, RuleStage::WithOk);

    form.update(RuleFormMessage::SetStage(RuleStage::Automatic));
    form.update(RuleFormMessage::ConfirmAutomatic);
    assert!(!form.confirming_automatic);
    assert_eq!(form.stage, RuleStage::Automatic);
    assert_eq!(form.mail_write().stage, Some(RuleStage::Automatic));
}

#[test]
fn automatic_after_enough_oks_switches_without_asking_and_back_to_ok_never_asks() {
    let mut form = RuleForm::edit(&stored_rule()).with_mail(&mail_of(
        None,
        RuleStage::WithOk,
        UNCHANGED_OKS_FOR_AUTOMATIC,
    ));

    form.update(RuleFormMessage::SetStage(RuleStage::Automatic));
    assert!(!form.confirming_automatic);
    assert_eq!(form.stage, RuleStage::Automatic);

    form.update(RuleFormMessage::SetStage(RuleStage::WithOk));
    assert!(!form.confirming_automatic);
    assert_eq!(form.stage, RuleStage::WithOk);
}

#[test]
fn switching_the_mail_move_off_leaves_the_mail_and_keeps_the_folder_text() {
    let mut form =
        RuleForm::edit(&stored_rule()).with_mail(&mail_of(Some("Filed"), RuleStage::WithOk, 0));
    assert!(form.mail_move_on);

    form.update(RuleFormMessage::MailMoveOn(false));

    assert_eq!(
        form.mail_write(),
        MailWrite {
            move_to: Some(None),
            stage: None,
        }
    );
    form.update(RuleFormMessage::MailMoveOn(true));
    assert_eq!(form.mail_write(), MailWrite::default());
    assert_eq!(form.mail_move_to, "Filed");
}

#[test]
fn the_button_of_an_unknown_block_puts_the_block_it_meant_in_its_place() {
    let mut form = filled_new();
    form.update(RuleFormMessage::Pattern("{year}/{absender}".to_owned()));
    assert_eq!(form.error_count(), 1);

    form.update(RuleFormMessage::FixUnknownBlock("sender"));

    assert_eq!(form.pattern, "{year}/{sender}");
    assert_eq!(form.error_count(), 0);
}

#[test]
fn every_red_place_of_the_form_counts_once() {
    let mut form = filled_new();
    form.update(RuleFormMessage::Pattern("{nope}".to_owned()));
    form.update(RuleFormMessage::Condition(ConditionEdit::Value(
        0,
        String::new(),
    )));
    assert!(form.save_request().is_none());

    assert!(form.error_count() >= 2, "{}", form.error_count());
}

#[test]
fn a_refused_save_points_to_the_first_red_place_and_enter_goes_on_to_the_next() {
    let mut form = filled_new();
    form.update(RuleFormMessage::Pattern("{nope}".to_owned()));
    form.update(RuleFormMessage::Condition(ConditionEdit::Value(
        0,
        String::new(),
    )));
    assert_eq!(form.red_spots(), vec![RedSpot::Pattern]);
    assert!(form.save_request().is_none());

    assert_eq!(
        form.red_spots(),
        vec![RedSpot::Condition(0), RedSpot::Pattern]
    );
    assert_eq!(form.first_red_spot(), Some(RedSpot::Condition(0)));
    assert_eq!(form.next_red_spot(), Some(RedSpot::Condition(0)));
    assert_eq!(form.next_red_spot(), Some(RedSpot::Pattern));
    assert_eq!(form.next_red_spot(), Some(RedSpot::Condition(0)));
}

#[test]
fn a_form_without_a_red_place_points_nowhere() {
    let mut form = filled_new();
    assert!(form.save_request().is_some());

    assert_eq!(form.first_red_spot(), None);
    assert_eq!(form.next_red_spot(), None);
}

#[test]
fn the_folders_offered_are_those_of_the_account_the_rule_is_about() {
    let choice = |account: &str, folder: &str| MailFolderChoice {
        account: account.to_owned(),
        folder: folder.to_owned(),
        label: folder.to_owned(),
    };
    let all = [choice("privat", "Arzt"), choice("firma", "Belege")];
    let mut form = RuleForm::new();
    form.offer_mail_folders(&all);
    assert!(form.mail_folders.is_empty());

    form.update(RuleFormMessage::Condition(ConditionEdit::Kind(
        0,
        ConditionKind::Account,
    )));
    form.update(RuleFormMessage::Condition(ConditionEdit::Value(
        0,
        "privat".to_owned(),
    )));
    form.offer_mail_folders(&all);

    assert_eq!(form.mail_folders, vec![choice("privat", "Arzt")]);
}

#[test]
fn a_subfolder_goes_in_front_of_the_pattern_of_the_saved_rule() {
    let mut form = filled_new();
    form.update(RuleFormMessage::Subfolder(
        " Versicherung\\Kfz/ ".to_owned(),
    ));

    let save = form.save_request().unwrap();

    let RuleSave::Create { spec, .. } = save else {
        panic!("a new rule is created");
    };
    assert_eq!(spec.filing_pattern, "Versicherung/Kfz/{year}/{sender}/");
}

#[test]
fn a_subfolder_without_a_pattern_does_not_make_a_rule() {
    let mut form = RuleForm::new();
    form.update(RuleFormMessage::Condition(ConditionEdit::Value(
        0,
        "Telekom".to_owned(),
    )));
    form.update(RuleFormMessage::Subfolder("Versicherung".to_owned()));

    assert!(!form.is_valid());
}

#[test]
fn the_trial_of_a_form_tries_the_subfolder_too() {
    let mut form = filled_new();
    form.update(RuleFormMessage::Subfolder("Versicherung/Kfz".to_owned()));
    let generation = form.restart_try();

    let request = form.try_request(generation).unwrap();

    assert_eq!(
        request.rule.spec.filing_pattern,
        "Versicherung/Kfz/{year}/{sender}/"
    );
}

#[test]
fn a_stored_rule_opens_with_its_leading_folders_as_the_subfolder() {
    let mut rule = stored_rule();
    rule.spec.filing_pattern = "Versicherung/Kfz/{year}/{sender}".to_owned();

    let form = RuleForm::edit(&rule);

    assert_eq!(form.subfolder, "Versicherung/Kfz");
    assert_eq!(form.pattern, "{year}/{sender}");
    assert!(!form.is_changed());
}

#[test]
fn a_folder_picked_in_the_target_becomes_the_relative_subfolder() {
    let root = std::path::Path::new("/archive/Z1");
    let mut form = filled_new();

    assert!(form.subfolder_picked(root, &root.join("Versicherung").join("Kfz")));
    assert_eq!(form.subfolder, "Versicherung/Kfz");

    assert!(!form.subfolder_picked(root, std::path::Path::new("/elsewhere/Kfz")));
    assert_eq!(form.subfolder, "Versicherung/Kfz");
}

#[test]
fn leading_folders_are_only_split_off_while_a_file_name_part_is_left() {
    assert_eq!(
        subfolder::split("Steuer/"),
        (String::new(), "Steuer/".to_owned())
    );
    assert_eq!(
        subfolder::split("Rechnung"),
        (String::new(), "Rechnung".to_owned())
    );
    assert_eq!(
        subfolder::split("A/{year}/B/{sender}"),
        ("A".to_owned(), "{year}/B/{sender}".to_owned())
    );
}

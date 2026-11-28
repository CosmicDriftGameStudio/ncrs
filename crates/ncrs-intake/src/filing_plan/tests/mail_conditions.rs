use super::conditions::with_conditions;
use super::*;

fn facts(attachment_name: Option<&str>) -> MailFacts {
    MailFacts {
        account: "work".to_owned(),
        folder: "INBOX".to_owned(),
        from: "Anna Meier <anna@example.com>".to_owned(),
        subject: "Invoice for October".to_owned(),
        attachment_name: attachment_name.map(str::to_owned),
    }
}

/// The rule found the mail; the text does not matter here.
fn matched_mail(condition: Condition, mail: Option<&MailFacts>) -> bool {
    let rules = rules_from(&[with_conditions(Combinator::AllOf, vec![condition])]);
    let fields = DocumentFields::default();
    let planning = plan(
        &rules,
        &PlanInput {
            text: "",
            fields: &fields,
            path: None,
            location: None,
            mail,
            sender_aliases: &SenderAliases::default(),
            manual_fields: &[],
            kinds: &Kinds::built_in(KindLanguage::English),
        },
    );
    !matches!(
        planning,
        Planning::Review {
            reason: ReviewReason::NoMatchingRule,
            ..
        }
    )
}

fn kind(kind: ConditionKind, value: &str) -> Condition {
    Condition::new(kind, value)
}

#[test]
fn a_subject_and_a_sender_condition_find_a_part_of_the_text_in_any_case() {
    let mail = facts(None);

    assert!(matched_mail(
        kind(ConditionKind::Subject, "INVOICE for"),
        Some(&mail)
    ));
    assert!(!matched_mail(
        kind(ConditionKind::Subject, "reminder"),
        Some(&mail)
    ));
    assert!(matched_mail(
        kind(ConditionKind::MailFrom, "ANNA@example"),
        Some(&mail)
    ));
    assert!(matched_mail(
        kind(ConditionKind::MailFrom, "meier"),
        Some(&mail)
    ));
    assert!(!matched_mail(
        kind(ConditionKind::MailFrom, "bob"),
        Some(&mail)
    ));
}

#[test]
fn an_attachment_name_condition_takes_a_glob_in_any_case() {
    let mail = facts(Some("Rechnung-2026.PDF"));

    assert!(matched_mail(
        kind(ConditionKind::AttachmentName, "*.pdf"),
        Some(&mail)
    ));
    assert!(matched_mail(
        kind(ConditionKind::AttachmentName, "*.txt;rechnung*"),
        Some(&mail)
    ));
    assert!(!matched_mail(
        kind(ConditionKind::AttachmentName, "*.docx"),
        Some(&mail)
    ));
}

#[test]
fn an_attachment_name_condition_does_not_match_the_mail_text_itself() {
    let mail = facts(None);

    assert!(!matched_mail(
        kind(ConditionKind::AttachmentName, "*"),
        Some(&mail)
    ));
    assert!(!matched_mail(
        Condition::not(ConditionKind::AttachmentName, "*.pdf"),
        Some(&mail)
    ));
}

#[test]
fn an_account_and_a_folder_condition_need_the_same_name_in_any_ascii_case() {
    let mail = facts(None);

    assert!(matched_mail(
        kind(ConditionKind::Account, "WORK"),
        Some(&mail)
    ));
    assert!(!matched_mail(
        kind(ConditionKind::Account, "wor"),
        Some(&mail)
    ));
    assert!(matched_mail(
        kind(ConditionKind::MailFolder, "inbox"),
        Some(&mail)
    ));
    assert!(!matched_mail(
        kind(ConditionKind::MailFolder, "INBO"),
        Some(&mail)
    ));
}

#[test]
fn a_negated_mail_condition_holds_where_the_plain_one_does_not() {
    let mail = facts(Some("a.pdf"));

    assert!(matched_mail(
        Condition::not(ConditionKind::Subject, "reminder"),
        Some(&mail)
    ));
    assert!(!matched_mail(
        Condition::not(ConditionKind::Subject, "invoice"),
        Some(&mail)
    ));
    assert!(matched_mail(
        Condition::not(ConditionKind::AttachmentName, "*.docx"),
        Some(&mail)
    ));
}

#[test]
fn every_mail_condition_is_unusable_without_a_mail_also_when_negated() {
    for (mail_kind, value) in [
        (ConditionKind::Subject, "invoice"),
        (ConditionKind::MailFrom, "anna"),
        (ConditionKind::AttachmentName, "*.pdf"),
        (ConditionKind::Account, "work"),
        (ConditionKind::MailFolder, "INBOX"),
    ] {
        assert!(!matched_mail(kind(mail_kind, value), None), "{mail_kind:?}");
        assert!(
            !matched_mail(Condition::not(mail_kind, value), None),
            "not {mail_kind:?}"
        );
    }
}

#[test]
fn an_attachment_condition_with_an_invalid_glob_is_unusable() {
    let mail = facts(Some("a.pdf"));

    assert!(!matched_mail(
        kind(ConditionKind::AttachmentName, "[a"),
        Some(&mail)
    ));
    assert!(!matched_mail(
        Condition::not(ConditionKind::AttachmentName, "[a"),
        Some(&mail)
    ));
}

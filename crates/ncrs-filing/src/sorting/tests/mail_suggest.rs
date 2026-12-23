use chrono::{NaiveDate, TimeZone as _, Utc};
use ncrs_ai::{AiError, Levels, LocalModelStatus, ScriptedChatModel};
use ncrs_index::{
    ConditionKind, ContentHash, DocumentFields, FieldOrigin, KindLanguage, MailPlace,
    MailSuggestionKey, MailSuggestionState, NewMail, RuleStage,
};
use ncrs_intake::{hash_path, MailSortSource};

use super::*;
use crate::sorting::{
    adopt_mail_suggestions, decide_mail_suggestion, suggest_mail_again, suggest_mail_rules,
    MailSuggestions, MisfitReason,
};

const ACCOUNT: &str = "work";
const SENDER: &str = "Shop <billing@shop.example>";
const PATTERN: &str = "Rechnungen/{year}/{date}_{kind}";

fn levels() -> Levels {
    Levels::from_pattern(PATTERN).unwrap()
}

fn model() -> ScriptedChatModel {
    let model = ScriptedChatModel::new(LocalModelStatus::NotLoadedYet, []);
    for _ in 0..4 {
        model.push_levels(Ok(levels()));
    }
    model
}

fn mail_source() -> MailSortSource {
    MailSortSource {
        account: ACCOUNT.to_owned(),
        folder: "INBOX".to_owned(),
        include: String::new(),
        exclude: String::new(),
        targets: vec![id("t1")],
        watch: true,
    }
}

/// Four invoices filed into the target, known to the index with kind and date.
/// The hash of each is the hash of the attachment of one mail.
fn filed_invoices(setup: &Setup) -> Vec<ContentHash> {
    filed_invoices_of_kind(setup, "Sonderfall", "Sonderfall")
}

fn filed_invoices_of_kind(setup: &Setup, kind: &str, file_word: &str) -> Vec<ContentHash> {
    let mut hashes = Vec::new();
    for day in 1..=4 {
        let relative = format!("T1/Rechnungen/2026/2026-07-0{day}_{file_word}.txt");
        setup.write(&relative, &format!("Rechnung Nummer {day} vom Shop"));
        hashes.push(hash_path(&setup.path(&relative)).unwrap());
    }
    setup.plan(&setup.source("T1", &["t1"]));
    for day in 1..=4 {
        let path = setup.path(&format!(
            "T1/Rechnungen/2026/2026-07-0{day}_{file_word}.txt"
        ));
        let fields = DocumentFields {
            kind: Some(kind.to_owned()),
            date: NaiveDate::from_ymd_opt(2026, 7, day),
            ..DocumentFields::default()
        };
        setup.set_fields(&path, &fields, FieldOrigin::Manual);
    }
    hashes
}

fn add_mail(setup: &Setup, uid: u32, sender: &str, folder: &str, attachment: Option<&ContentHash>) {
    let mail = setup.index_mut(|index| {
        index
            .insert_mail(&NewMail {
                hash: ContentHash([u8::try_from(uid).unwrap(); 32]),
                place: MailPlace {
                    account: ACCOUNT.to_owned(),
                    folder: folder.to_owned(),
                    uidvalidity: 7,
                    uid,
                },
                message_id: Some(format!("<{uid}@example.org>")),
                references: Vec::new(),
                sender: sender.to_owned(),
                recipients: "me@example.org".to_owned(),
                subject: format!("Mail {uid}"),
                sent_at: Some(Utc.with_ymd_and_hms(2026, 7, uid.min(28), 8, 0, 0).unwrap()),
                flags: String::new(),
                received_at: Utc.with_ymd_and_hms(2026, 7, 30, 8, 0, 0).unwrap(),
                text: if attachment.is_some() {
                    format!("Mail {uid} body Termin")
                } else {
                    format!("Mail {uid} body")
                },
            })
            .unwrap()
            .id
    });
    if let Some(hash) = attachment {
        setup.index_mut(|index| {
            index
                .link_attachment(mail, "1", "rechnung.txt", hash, 10, "Rechnung")
                .unwrap()
        });
    }
}

/// Four mails of the shop with an invoice each, moved to "Belege", and one
/// that says only that the parcel arrived.
fn shop_mails(setup: &Setup, hashes: &[ContentHash]) {
    for (at, hash) in hashes.iter().enumerate() {
        add_mail(
            setup,
            u32::try_from(at).unwrap() + 1,
            SENDER,
            "Belege",
            Some(hash),
        );
    }
    add_mail(setup, 5, SENDER, "INBOX", None);
}

fn suggestions(setup: &Setup, model: Option<&ScriptedChatModel>) -> MailSuggestions {
    suggest_mail_rules(
        &setup.access,
        model.map(|scripted| scripted as &dyn ncrs_ai::ChatModel),
        &[mail_source()],
        &[],
        learning_day(),
        None,
    )
    .unwrap()
}

fn key() -> MailSuggestionKey {
    MailSuggestionKey {
        account: ACCOUNT.to_owned(),
        sender: "billing@shop.example".to_owned(),
    }
}

#[test]
fn the_rule_name_words_a_known_kind_in_the_kind_language() {
    let mut setup = Setup::new();
    let hashes = filed_invoices_of_kind(&setup, "Invoice", "Rechnung");
    shop_mails(&setup, &hashes);
    setup.access.own.kind_language = KindLanguage::German;
    let scripted = model();

    assert_eq!(
        suggestions(&setup, Some(&scripted)).fresh[0].name,
        "Shop Rechnung"
    );
}

#[test]
fn a_sender_whose_mails_nearly_all_lie_in_one_target_becomes_a_rule() {
    let setup = Setup::new();
    let hashes = filed_invoices(&setup);
    shop_mails(&setup, &hashes);
    let scripted = model();

    let found = suggestions(&setup, Some(&scripted));

    assert_eq!(found.fresh.len(), 1, "{found:?}");
    let rule = &found.fresh[0];
    assert_eq!((rule.matching, rule.total), (4, 5));
    assert_eq!(rule.key, key());
    assert_eq!(rule.sender_name, "Shop");
    assert_eq!(rule.name, "Shop Sonderfall");
    assert_eq!(rule.target, id("t1"));
    assert_eq!(rule.spec.filing_pattern, PATTERN);
    assert!(!rule.spec.confirmed);
    let conditions: Vec<_> = rule
        .spec
        .conditions
        .list
        .iter()
        .map(|condition| (condition.kind, condition.value.as_str()))
        .collect();
    assert_eq!(
        conditions,
        [
            (ConditionKind::MailFrom, "billing@shop.example"),
            (ConditionKind::Account, ACCOUNT)
        ]
    );
    assert_eq!(rule.move_to_folder.as_deref(), Some("Belege"));
    assert_eq!(rule.filed_in, ["Rechnungen/2026"]);
    assert!(rule
        .example
        .as_deref()
        .unwrap()
        .starts_with("Rechnungen/2026/"));
    assert_eq!(rule.examples.len(), 4);
    assert_eq!(rule.misfits.len(), 1);
    assert_eq!(rule.misfits[0].reason, MisfitReason::NoAttachment);
    assert_eq!((found.accounts, found.mails_read), (1, 5));
    assert_eq!(found.learned_since, NaiveDate::from_ymd_opt(2026, 7, 1));
}

#[test]
fn a_sender_below_the_threshold_is_left_out() {
    let setup = Setup::new();
    let hashes = filed_invoices(&setup);
    // Two filed mails of two are too few; the shop has three of seven, under half.
    add_mail(
        &setup,
        1,
        "Few <few@example.org>",
        "INBOX",
        Some(&hashes[0]),
    );
    add_mail(
        &setup,
        2,
        "Few <few@example.org>",
        "INBOX",
        Some(&hashes[1]),
    );
    for uid in 3..=5 {
        add_mail(
            &setup,
            uid,
            SENDER,
            "INBOX",
            Some(&hashes[usize::try_from(uid).unwrap() - 2]),
        );
    }
    for uid in 6..=9 {
        add_mail(&setup, uid, SENDER, "INBOX", None);
    }
    let scripted = model();

    let found = suggestions(&setup, Some(&scripted));

    assert!(found.fresh.is_empty(), "{found:?}");
    assert!(scripted.recognized().is_empty());
}

#[test]
fn a_sender_that_a_rule_covers_is_left_out_without_asking_the_model() {
    let setup = Setup::new();
    let hashes = filed_invoices(&setup);
    shop_mails(&setup, &hashes);
    setup.rule_on(
        "t1",
        ConditionKind::MailFrom,
        "billing@shop.example",
        "Rechnungen/{year}/",
    );
    let scripted = model();

    let found = suggestions(&setup, Some(&scripted));

    assert!(found.fresh.is_empty(), "{found:?}");
    assert!(scripted.recognized().is_empty());
    assert_eq!(found.rules_existing, 1);
}

#[test]
fn without_a_model_nothing_is_suggested() {
    let setup = Setup::new();
    let hashes = filed_invoices(&setup);
    shop_mails(&setup, &hashes);

    let found = suggestions(&setup, None);
    assert!(found.fresh.is_empty());
    assert_eq!(found.model, ModelNote::NotAvailable);

    let failing = ScriptedChatModel::new(LocalModelStatus::NotLoadedYet, []);
    failing.push_levels(Err(AiError::Model("down")));
    let failed = suggestions(&setup, Some(&failing));
    assert!(failed.fresh.is_empty());
    assert!(matches!(failed.model, ModelNote::Failed(_)));
}

#[test]
fn a_turned_down_suggestion_is_not_offered_again_until_the_user_asks() {
    let setup = Setup::new();
    let hashes = filed_invoices(&setup);
    shop_mails(&setup, &hashes);
    let scripted = model();
    let found = suggestions(&setup, Some(&scripted));

    for turned_down in &found.fresh {
        let (key, name) = (&turned_down.key, &turned_down.name);
        decide_mail_suggestion(&setup.access, key, name, MailSuggestionState::Dismissed).unwrap();
    }
    let after = suggestions(&setup, Some(&scripted));
    assert!(after.fresh.is_empty());
    assert_eq!(after.dismissed.len(), 1);
    assert_eq!(after.dismissed[0].key, key());

    suggest_mail_again(&setup.access, &key()).unwrap();
    let again = suggestions(&setup, Some(&scripted));
    assert_eq!(again.fresh.len(), 1);
    assert!(again.dismissed.is_empty());
}

#[test]
fn never_suggested_is_neither_offered_nor_listed() {
    let setup = Setup::new();
    let hashes = filed_invoices(&setup);
    shop_mails(&setup, &hashes);
    let scripted = model();

    decide_mail_suggestion(&setup.access, &key(), "Shop", MailSuggestionState::Never).unwrap();
    let found = suggestions(&setup, Some(&scripted));

    assert!(found.fresh.is_empty());
    assert!(found.dismissed.is_empty() && found.taken.is_empty());
}

#[test]
fn taking_a_suggestion_makes_a_rule_that_starts_with_ok() {
    let setup = Setup::new();
    let hashes = filed_invoices(&setup);
    shop_mails(&setup, &hashes);
    let scripted = model();
    let found = suggestions(&setup, Some(&scripted));

    let made = adopt_mail_suggestions(&setup.access, &found.fresh).unwrap();

    assert_eq!(made.len(), 1);
    let (rule, mail) = setup.index(|index| {
        (
            index.rule(made[0]).unwrap().unwrap(),
            index.rule_mail(made[0]).unwrap(),
        )
    });
    assert!(rule.spec.confirmed);
    assert_eq!(rule.target, id("t1"));
    assert_eq!(mail.stage, RuleStage::WithOk);
    assert_eq!(mail.move_to_folder.as_deref(), Some("Belege"));
    let after = suggestions(&setup, Some(&scripted));
    assert!(after.fresh.is_empty());
    assert_eq!(after.taken.len(), 1);
    assert_eq!(after.taken[0].rule, Some(made[0]));
}

#[test]
fn a_rule_made_by_hand_from_a_suggestion_counts_as_taken() {
    let setup = Setup::new();
    let hashes = filed_invoices(&setup);
    shop_mails(&setup, &hashes);
    let found = suggestions(&setup, Some(&model()));

    let (key, name) = (&found.fresh[0].key, &found.fresh[0].name);
    decide_mail_suggestion(&setup.access, key, name, MailSuggestionState::Taken).unwrap();

    let after = suggestions(&setup, Some(&model()));
    assert!(after.fresh.is_empty());
    assert_eq!(after.taken.len(), 1);
    assert_eq!(after.taken[0].rule, None);
}

#[test]
fn an_account_with_learning_off_gets_no_suggestions() {
    let setup = Setup::new();
    let hashes = filed_invoices(&setup);
    shop_mails(&setup, &hashes);
    let scripted = model();

    let found = suggest_mail_rules(
        &setup.access,
        Some(&scripted as &dyn ncrs_ai::ChatModel),
        &[mail_source()],
        &[ACCOUNT.to_owned()],
        learning_day(),
        None,
    )
    .unwrap();

    assert!(found.fresh.is_empty(), "{found:?}");
    assert_eq!((found.accounts, found.mails_read), (0, 0));
}

#[test]
fn a_rule_that_moves_the_mail_to_the_trash_deletes_mail() {
    let setup = Setup::new();
    let hashes = filed_invoices(&setup);
    shop_mails(&setup, &hashes);
    let scripted = model();
    let mut rule = suggestions(&setup, Some(&scripted)).fresh.remove(0);

    assert!(!rule.deletes_mail());
    for folder in [
        "Papierkorb",
        "[Gmail]/Trash",
        "Deleted Items",
        "INBOX.Trash",
    ] {
        rule.move_to_folder = Some(folder.to_owned());
        assert!(rule.deletes_mail(), "{folder}");
    }
    rule.move_to_folder = None;
    assert!(!rule.deletes_mail());
}

fn learning_day() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 10, 2, 9, 0, 0).unwrap()
}

#[test]
fn a_look_at_the_mail_counts_the_waiting_suggestions_of_the_account() {
    let setup = Setup::new();
    let hashes = filed_invoices(&setup);
    shop_mails(&setup, &hashes);
    let scripted = model();

    let found = suggestions(&setup, Some(&scripted));
    adopt_mail_suggestions(&setup.access, &found.fresh).unwrap();
    let again = suggestions(&setup, Some(&model()));

    let stats = setup
        .access
        .with_index(|index| Ok(index.mail_learning_stats().unwrap()))
        .unwrap();
    assert!(again.fresh.is_empty());
    assert_eq!(stats.len(), 1);
    assert_eq!(stats[0].since, learning_day());
    assert_eq!(
        (stats[0].proposals, stats[0].taken, stats[0].fresh),
        (1, 1, 0)
    );
    assert_eq!((stats[0].with_ok, stats[0].automatic), (1, 0));
}

#[test]
fn a_sender_with_more_unfiled_mails_than_filed_ones_is_listed_as_too_unsure() {
    let setup = Setup::new();
    let hashes = filed_invoices(&setup);
    for uid in 1..=3 {
        add_mail(
            &setup,
            uid,
            SENDER,
            "INBOX",
            Some(&hashes[usize::try_from(uid).unwrap() - 1]),
        );
    }
    for uid in 4..=5 {
        add_mail(&setup, uid, SENDER, "INBOX", None);
    }

    let found = suggestions(&setup, Some(&model()));

    assert_eq!(found.fresh.len(), 1, "{found:?}");
    assert_eq!((found.fresh[0].matching, found.fresh[0].total), (3, 5));
}

#[test]
fn a_name_that_says_the_kind_already_does_not_say_it_twice() {
    let setup = Setup::new();
    let hashes = filed_invoices(&setup);
    for (at, hash) in hashes.iter().enumerate() {
        add_mail(
            &setup,
            u32::try_from(at).unwrap() + 1,
            "Sonder.Fall Post <post@shop.example>",
            "Belege",
            Some(hash),
        );
    }

    let found = suggestions(&setup, Some(&model()));

    assert_eq!(found.fresh.len(), 1, "{found:?}");
    assert_eq!(found.fresh[0].name, "Sonder.Fall Post");
}

#[test]
fn the_proposals_of_an_account_come_with_the_weakest_evidence_first() {
    let setup = Setup::new();
    let hashes = filed_invoices(&setup);
    shop_mails(&setup, &hashes);
    for (at, hash) in hashes.iter().take(3).enumerate() {
        add_mail(
            &setup,
            u32::try_from(at).unwrap() + 10,
            "Aaa <aaa@shop.example>",
            "Belege",
            Some(hash),
        );
    }

    let found = suggestions(&setup, Some(&model()));

    let order: Vec<_> = found
        .fresh
        .iter()
        .map(|one| one.sender_name.as_str())
        .collect();
    assert_eq!(order, ["Shop", "Aaa"], "{found:?}");
}

fn three_of_five_filed(setup: &Setup) {
    let hashes = filed_invoices(setup);
    for uid in 1..=3 {
        add_mail(
            setup,
            uid,
            SENDER,
            "INBOX",
            Some(&hashes[usize::try_from(uid).unwrap() - 1]),
        );
    }
    for uid in 4..=5 {
        add_mail(setup, uid, SENDER, "INBOX", None);
    }
}

fn text_conditions(rule: &MailSuggestion) -> Vec<String> {
    rule.spec
        .conditions
        .list
        .iter()
        .filter(|condition| condition.kind == ConditionKind::Substring)
        .map(|condition| condition.value.clone())
        .collect()
}

#[test]
fn an_unsure_sender_gets_the_text_word_of_the_model_as_a_condition() {
    let setup = Setup::new();
    three_of_five_filed(&setup);
    let scripted = model();
    scripted.push_condition(Ok(Some("Termin".to_owned())));

    let found = suggestions(&setup, Some(&scripted));

    assert_eq!(text_conditions(&found.fresh[0]), ["Termin"]);
    let asked = scripted.condition_asked();
    assert_eq!((asked[0].fitting.len(), asked[0].others.len()), (3, 2));
}

#[test]
fn a_word_that_the_other_mails_have_too_is_not_taken() {
    let setup = Setup::new();
    three_of_five_filed(&setup);
    let scripted = model();
    scripted.push_condition(Ok(Some("body".to_owned())));

    let found = suggestions(&setup, Some(&scripted));

    assert!(text_conditions(&found.fresh[0]).is_empty());
}

#[test]
fn a_sure_sender_is_not_asked_for_a_word() {
    let setup = Setup::new();
    let hashes = filed_invoices(&setup);
    shop_mails(&setup, &hashes);
    let scripted = model();

    suggestions(&setup, Some(&scripted));

    assert!(scripted.condition_asked().is_empty());
}

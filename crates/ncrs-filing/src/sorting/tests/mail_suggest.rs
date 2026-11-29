use chrono::{NaiveDate, TimeZone as _, Utc};
use ncrs_ai::{AiError, Levels, LocalModelStatus, ScriptedChatModel};
use ncrs_index::{
    ConditionKind, ContentHash, DocumentFields, FieldOrigin, MailPlace, MailSuggestionKey, NewMail,
    RuleStage,
};
use ncrs_intake::{hash_path, MailSortSource};

use super::*;
use crate::sorting::{
    adopt_mail_suggestions, dismiss_mail_suggestions, mark_mail_suggestion_taken,
    never_suggest_mail, suggest_mail_again, suggest_mail_rules, MailSuggestions, MisfitReason,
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
    let mut hashes = Vec::new();
    for day in 1..=4 {
        let relative = format!("T1/Rechnungen/2026/2026-07-0{day}_Sonderfall.txt");
        setup.write(&relative, &format!("Rechnung Nummer {day} vom Shop"));
        hashes.push(hash_path(&setup.path(&relative)).unwrap());
    }
    setup.plan(&setup.source("T1", &["t1"]));
    for day in 1..=4 {
        let path = setup.path(&format!("T1/Rechnungen/2026/2026-07-0{day}_Sonderfall.txt"));
        let fields = DocumentFields {
            kind: Some("Sonderfall".to_owned()),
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
                sender: sender.to_owned(),
                recipients: "me@example.org".to_owned(),
                subject: format!("Mail {uid}"),
                sent_at: Some(Utc.with_ymd_and_hms(2026, 7, uid.min(28), 8, 0, 0).unwrap()),
                flags: String::new(),
                received_at: Utc.with_ymd_and_hms(2026, 7, 30, 8, 0, 0).unwrap(),
                text: format!("Mail {uid} body"),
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
    // Two filed mails of three are too few; the shop has three of five.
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
    for uid in 6..=7 {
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

    dismiss_mail_suggestions(&setup.access, &found.fresh).unwrap();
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

    never_suggest_mail(&setup.access, &key(), "Shop").unwrap();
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

    mark_mail_suggestion_taken(&setup.access, &found.fresh[0]).unwrap();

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

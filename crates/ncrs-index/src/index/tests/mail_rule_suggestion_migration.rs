use super::super::*;
use super::keys::*;
use super::releases::*;
use crate::mail_suggestion::{MailSuggestionKey, MailSuggestionState};

/// Steps before the mail rule suggestion one: it is the 41st.
const STEPS_BEFORE_MAIL_RULE_SUGGESTION: usize = 40;

fn key() -> MailSuggestionKey {
    MailSuggestionKey {
        account: "work".to_owned(),
        sender: "billing@example.org".to_owned(),
    }
}

#[test]
fn the_step_adds_an_empty_table_and_keeps_every_rule() {
    let (_dir, path, store) = copy_of_the_v1_7_0_index();
    let rules_before = {
        let index = Index::open_with_migrations(
            &path,
            &store,
            &MIGRATIONS[..STEPS_BEFORE_MAIL_RULE_SUGGESTION],
        )
        .unwrap();
        index.rules().unwrap()
    };

    let index = Index::open_with_migrations(&path, &store, MIGRATIONS).unwrap();

    assert_eq!(user_version(&index), latest_version());
    assert!(index.mail_suggestion_records().unwrap().is_empty());
    assert_eq!(index.rules().unwrap(), rules_before);
}

#[test]
fn a_decision_is_replaced_by_the_next_and_forgotten_on_request() {
    let (_dir, path, store) = copy_of_the_v1_7_0_index();
    let index = Index::open_with_migrations(&path, &store, MIGRATIONS).unwrap();

    index
        .set_mail_suggestion_state(&key(), "Billing", MailSuggestionState::Dismissed, None)
        .unwrap();
    index
        .set_mail_suggestion_state(&key(), "Billing", MailSuggestionState::Never, None)
        .unwrap();
    let records = index.mail_suggestion_records().unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].state, MailSuggestionState::Never);

    assert!(index.forget_mail_suggestion(&key()).unwrap());
    assert!(index.mail_suggestion_records().unwrap().is_empty());
    assert!(!index.forget_mail_suggestion(&key()).unwrap());
}

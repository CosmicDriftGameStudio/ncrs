//! "Einsortieren…" over one mail: the places the filing suggests with their reason, the way out
//! to a folder of the user's own choice, and the rule made from the mail.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod common;

use std::sync::Arc;

use ncrs_index::{RuleId, RuleStage};
use ncrs_mail_view::{
    Action, Ctx, FilingFacts, FilingRow, FilingSuggestion, Job, MailItem, Message, PickerPurpose,
    Scope, State,
};

use common::{answer, go_to, id, send, tab_on, Call, Fake, GMAIL, INBOX, INVOICES, PRIVAT};

fn privat_inbox() -> Scope {
    Scope::Folder {
        account: PRIVAT.to_owned(),
        folder: INBOX.to_owned(),
    }
}

fn suggestion(number: i64) -> FilingSuggestion {
    FilingSuggestion {
        mail: id(number),
        rule: RuleId::unused_in(&[]),
        rule_name: "Stadtwerke".to_owned(),
        folder: INVOICES.to_owned(),
        stage: RuleStage::WithOk,
        unchanged_oks: 2,
        files: Vec::new(),
    }
}

/// "Einsortieren…" on mail 1, with the answer of the filing fed in.
fn asked(fake: &Arc<Fake>) -> (State, Ctx) {
    let (mut state, ctx) = tab_on(privat_inbox(), fake);
    go_to(&mut state, 1, fake, &ctx);
    send(&mut state, Message::File, &ctx);
    let ask = state.filing().unwrap();
    assert!(ask.loading, "the answer is still out");
    let job = Job::Filing {
        round: ask.round,
        mails: ask.mails.clone(),
        facts: FilingFacts {
            access: None,
            sources: Vec::new(),
        },
    };
    answer(&mut state, job, fake, &ctx);
    (state, ctx)
}

fn current_mail(state: &State) -> MailItem {
    state.current().unwrap().clone()
}

#[test]
fn the_suggestions_of_the_filing_are_shown_with_rule_and_trust_and_the_ways_out() {
    let fake = Arc::new(Fake::crowded());
    fake.suggestions.lock().unwrap().push(suggestion(1));
    let (state, _ctx) = asked(&fake);
    let ask = state.filing().unwrap();
    assert!(!ask.loading);
    assert_eq!(ask.options.len(), 1);
    assert_eq!(ask.options[0].rule_name, "Stadtwerke");
    assert_eq!(ask.options[0].folder, INVOICES);
    assert_eq!(ask.options[0].unchanged_oks, 2);
    assert_eq!(
        ask.rows(),
        vec![
            FilingRow::Suggestion(0),
            FilingRow::Choose,
            FilingRow::RuleFromMail
        ]
    );
    assert!(state.move_picker().is_none());
}

#[test]
fn ok_on_a_suggestion_moves_the_mail_there_and_keeps_the_undo() {
    let fake = Arc::new(Fake::crowded());
    fake.suggestions.lock().unwrap().push(suggestion(1));
    let (mut state, ctx) = asked(&fake);
    let mail = current_mail(&state).reference();
    send(&mut state, Message::MenuEnter, &ctx);
    assert!(state.filing().is_none());
    assert_eq!(
        state.undo.as_ref().unwrap().now_in.as_deref(),
        Some(INVOICES)
    );
    answer(
        &mut state,
        Job::Move(mail.clone(), INVOICES.to_owned()),
        &fake,
        &ctx,
    );
    assert_eq!(fake.calls(), vec![Call::Move(mail, INVOICES.to_owned())]);
    assert!(state.notice().unwrap().starts_with("1 einsortiert"));
}

#[test]
fn choose_a_place_opens_the_folders_and_the_pick_moves_the_mail() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = asked(&fake);
    assert!(state.filing().unwrap().options.is_empty());
    assert_eq!(state.filing().unwrap().current_row(), FilingRow::Choose);
    send(&mut state, Message::MenuEnter, &ctx);
    assert!(state.filing().is_none());
    let mails = match &state.move_picker().unwrap().purpose {
        PickerPurpose::Move(mails) => mails.clone(),
        other => panic!("{other:?}"),
    };
    send(&mut state, Message::MenuPicked(INVOICES.to_owned()), &ctx);
    answer(
        &mut state,
        Job::Move(mails[0].clone(), INVOICES.to_owned()),
        &fake,
        &ctx,
    );
    assert_eq!(
        fake.calls(),
        vec![Call::Move(mails[0].clone(), INVOICES.to_owned())]
    );
}

#[test]
fn the_rule_line_asks_for_a_rule_made_from_the_mail_and_escape_closes_the_question() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = asked(&fake);
    let mail = current_mail(&state).reference();
    send(&mut state, Message::MenuDown, &ctx);
    assert_eq!(
        state.filing().unwrap().current_row(),
        FilingRow::RuleFromMail
    );
    assert_eq!(
        send(&mut state, Message::MenuEnter, &ctx),
        vec![Action::RuleFromMail(mail)]
    );
    let (mut second, second_ctx) = asked(&fake);
    send(&mut second, Message::Escape, &second_ctx);
    assert!(second.filing().is_none());
    assert!(fake.calls().is_empty());
}

#[test]
fn an_answer_for_a_question_that_was_closed_is_dropped() {
    let fake = Arc::new(Fake::crowded());
    fake.suggestions.lock().unwrap().push(suggestion(1));
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    go_to(&mut state, 1, &fake, &ctx);
    send(&mut state, Message::File, &ctx);
    let stale = Job::Filing {
        round: state.filing().unwrap().round,
        mails: state.filing().unwrap().mails.clone(),
        facts: FilingFacts {
            access: None,
            sources: Vec::new(),
        },
    };
    send(&mut state, Message::Escape, &ctx);
    send(&mut state, Message::File, &ctx);
    answer(&mut state, stale, &fake, &ctx);
    assert!(state.filing().unwrap().loading);
}

#[test]
fn marks_in_two_accounts_are_all_asked_about_and_keep_their_account() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(Scope::AllInboxes, &fake);
    go_to(&mut state, 1, &fake, &ctx);
    send(&mut state, Message::ToggleMark, &ctx);
    go_to(&mut state, 101, &fake, &ctx);
    send(&mut state, Message::ToggleMark, &ctx);
    send(&mut state, Message::File, &ctx);
    let ask = state.filing().unwrap();
    let accounts: Vec<&str> = ask.mails.iter().map(|mail| mail.account.as_str()).collect();
    assert_eq!(ask.mails.len(), 2);
    assert!(
        accounts.contains(&PRIVAT) && accounts.contains(&GMAIL),
        "{accounts:?}"
    );
}

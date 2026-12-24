//! "Ziel wählen…": the targets of the filing as a tree, the check that moves the mail afterwards,
//! and what the app is asked when the question is answered.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod common;

use std::path::PathBuf;
use std::sync::Arc;

use ncrs_index::TargetId;
use ncrs_mail_view::{
    Action, Ctx, FilingFacts, FilingTarget, Job, Message, Scope, SourceError, State,
    TargetPickMessage,
};
use ncrs_ui_kit::page::keys::PageKey;
use ncrs_ui_kit::snapshot_support::native_separators;

use common::{answer, go_to, key, send, tab_on, Fake, DOWN, INBOX, INVOICES, PRIVAT};

fn target(id: &str, path: &str, mail_folder: Option<&str>) -> FilingTarget {
    FilingTarget {
        id: TargetId::new(id).unwrap(),
        name: id.to_owned(),
        path: PathBuf::from(path),
        mail_folder: mail_folder.map(str::to_owned),
    }
}

/// "Ziel wählen…" on mail 1 of the private inbox, with three targets set up.
fn chosen_to_pick() -> (State, Ctx, Arc<Fake>) {
    let fake = Arc::new(Fake::crowded());
    let scope = Scope::Folder {
        account: PRIVAT.to_owned(),
        folder: INBOX.to_owned(),
    };
    let (mut state, mut ctx) = tab_on(scope, &fake);
    ctx.filing_targets = vec![
        target("steuer", "/Users/marc/Documents/Steuer", None),
        target(
            "rechnungen",
            "/Users/marc/Documents/Rechnungen",
            Some(INVOICES),
        ),
        target("reisen", "/Users/marc/Documents/Reisen", None),
    ];
    go_to(&mut state, 1, &fake, &ctx);
    send(&mut state, Message::File, &ctx);
    let ask = state.filing().unwrap();
    let job = Job::Filing {
        round: ask.round,
        mails: ask.mails.clone(),
        facts: FilingFacts {
            access: None,
            sources: Vec::new(),
        },
    };
    answer(&mut state, job, &fake, &ctx);
    send(&mut state, Message::MenuChoice(1), &ctx);
    (state, ctx, fake)
}

#[test]
fn choose_target_opens_the_tree_of_the_targets_in_the_order_of_their_paths() {
    let (state, _ctx, _fake) = chosen_to_pick();
    assert!(state.filing().is_none());
    assert!(state.move_picker().is_none());
    let pick = state.target_pick().unwrap();
    let names: Vec<&str> = pick
        .targets
        .iter()
        .map(|chosen| chosen.name.as_str())
        .collect();
    assert_eq!(names, vec!["rechnungen", "reisen", "steuer"]);
    assert_eq!(pick.cursor, 0);
}

#[test]
fn a_target_with_a_mail_folder_checks_the_move_and_names_the_folder() {
    let (mut state, ctx, _fake) = chosen_to_pick();
    let pick = state.target_pick().unwrap();
    assert!(pick.move_after, "Rechnungen moves its mail to Rechnungen");
    assert_eq!(pick.folders[pick.folder_cursor].0, INVOICES);
    key(&mut state, DOWN, &ctx);
    assert!(!state.target_pick().unwrap().move_after);
}

#[test]
fn enter_asks_the_app_to_file_the_attachments_into_the_target_with_the_check() {
    let (mut state, ctx, _fake) = chosen_to_pick();
    let mail = state.current().unwrap().reference();
    let actions = key(&mut state, PageKey::Enter, &ctx);
    assert_eq!(
        actions,
        vec![Action::FileMailTo {
            mail,
            target: TargetId::new("rechnungen").unwrap(),
            subfolder: PathBuf::new(),
            move_after: Some(INVOICES.to_owned()),
        }]
    );
    assert!(state.target_pick().is_none());
}

#[test]
fn without_the_check_the_mail_is_not_moved() {
    let (mut state, ctx, _fake) = chosen_to_pick();
    send(
        &mut state,
        Message::TargetPick(TargetPickMessage::ToggleMove),
        &ctx,
    );
    let actions = key(&mut state, PageKey::Enter, &ctx);
    match actions.as_slice() {
        [Action::FileMailTo { move_after, .. }] => assert_eq!(*move_after, None),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_question_names_the_one_attachment_of_the_one_mail() {
    let (state, _ctx, _fake) = chosen_to_pick();
    let attachments = &state.body().unwrap().attachments;
    assert_eq!(attachments.len(), 1);
    assert_eq!(
        state.target_pick().unwrap().file_name.as_deref(),
        Some(attachments[0].file_name.as_str())
    );
}

#[test]
fn escape_leaves_the_mail_and_asks_for_nothing() {
    let (mut state, ctx, fake) = chosen_to_pick();
    let actions = key(&mut state, PageKey::Escape, &ctx);
    assert!(actions.is_empty());
    assert!(state.target_pick().is_none());
    assert!(fake.calls().is_empty());
}

#[test]
fn the_result_names_the_file_type_and_where_it_lies() {
    let (mut state, ctx, _fake) = chosen_to_pick();
    let mail = state.current().unwrap().reference();
    send(
        &mut state,
        Message::FiledOnce {
            mail,
            result: Ok(vec![PathBuf::from(native_separators(
                "/Users/marc/Documents/Rechnungen/2026/Rechnung.pdf",
            ))]),
        },
        &ctx,
    );
    assert_eq!(
        state.notice(),
        Some(native_separators("PDF \u{2192} ~/Documents/Rechnungen/2026").as_str())
    );
}

#[test]
fn a_failed_filing_is_reported_and_leaves_no_notice() {
    let (mut state, ctx, _fake) = chosen_to_pick();
    let mail = state.current().unwrap().reference();
    send(
        &mut state,
        Message::FiledOnce {
            mail,
            result: Err(SourceError::NotFound),
        },
        &ctx,
    );
    assert!(state.notice().is_none());
    assert!(state.failure.is_some());
}

#[test]
fn a_listed_subfolder_shows_and_is_the_folder_the_files_go_to() {
    let (mut state, ctx, _fake) = chosen_to_pick();
    let mail = state.current().unwrap().reference();
    let rechnungen = TargetId::new("rechnungen").unwrap();
    send(
        &mut state,
        Message::TargetFoldersListed(vec![(
            rechnungen.clone(),
            vec![
                PathBuf::from("Wohnung"),
                PathBuf::from("Wohnung/Nebenkosten"),
            ],
        )]),
        &ctx,
    );
    let pick = state.target_pick().unwrap();
    assert_eq!(pick.below_target(0).len(), 2);
    assert!(pick.below_target(1).is_empty());

    send(
        &mut state,
        Message::TargetPick(TargetPickMessage::Subfolder {
            target: 0,
            folder: 1,
        }),
        &ctx,
    );
    let actions = key(&mut state, PageKey::Enter, &ctx);
    assert_eq!(
        actions,
        vec![Action::FileMailTo {
            mail,
            target: rechnungen,
            subfolder: PathBuf::from("Wohnung/Nebenkosten"),
            move_after: Some(INVOICES.to_owned()),
        }]
    );
}

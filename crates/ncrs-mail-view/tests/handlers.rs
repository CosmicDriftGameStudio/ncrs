//! The mail tab driven by hand against a source without a server: cursor, reading big, the
//! delete question, mails the server lost, accounts in trouble.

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

use ncrs_ui_kit::page::keys::{PageKey, Step};
use ncrs_ui_kit::page::list_page::PageMessage;

use ncrs_mail_view::{
    open_reading, run_job, Action, Done, Failure, Job, MailRef, Message, Pane, PickerPurpose,
    RowEntry, Scope, SourceError, CONFLICT_ALL, CONFLICT_CANCEL, CONFLICT_REPLACE, CONFLICT_SKIP,
};

use common::{
    all_inboxes, answer, ctx_of, go_to, id, index_of, key, marked, pick_entry, place, press_row,
    send, tab_on, Call, Fake, DOWN, FIRMA, GMAIL, INBOX, PRIVAT, TAB, UP,
};

fn privat_inbox() -> Scope {
    Scope::Folder {
        account: PRIVAT.to_owned(),
        folder: INBOX.to_owned(),
    }
}

#[test]
fn all_inboxes_merges_the_inboxes_newest_first() {
    let fake = Arc::new(Fake::crowded());
    let (state, _) = all_inboxes(&fake);
    assert_eq!(state.items().len(), 45 + 18 + 5);
    let dates: Vec<_> = state.items().iter().map(|mail| mail.sent_at).collect();
    assert!(dates.windows(2).all(|pair| pair.first() >= pair.last()));
    assert!(state.items().iter().any(|mail| mail.account == GMAIL));
}

#[test]
fn cursor_moves_reads_the_mail_and_stops_at_the_ends() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    assert_eq!(place(&state), 0);
    key(&mut state, UP, &ctx);
    assert_eq!(place(&state), 0);
    key(&mut state, DOWN, &ctx);
    key(&mut state, DOWN, &ctx);
    assert_eq!(place(&state), 2);
    key(&mut state, PageKey::Move(Step::Last), &ctx);
    assert_eq!(place(&state), 44);
    key(&mut state, DOWN, &ctx);
    assert_eq!(place(&state), 44);
    key(&mut state, PageKey::Move(Step::First), &ctx);
    assert_eq!(place(&state), 0);
}

/// F5 and its answer "Copy" in the question.
fn save(state: &mut ncrs_mail_view::State, ctx: &ncrs_mail_view::Ctx) -> Vec<Action> {
    send(state, Message::SaveAttachments, ctx);
    send(state, Message::ConfirmAccept, ctx)
}

#[test]
fn enter_and_double_click_open_the_mail_in_the_other_panel_and_f3_reads_it_big() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    assert_eq!(
        key(&mut state, PageKey::Enter, &ctx),
        [Action::OpenedPreview]
    );
    assert!(state.preview_open());
    assert!(!state.is_reading());
    assert_eq!(
        key(&mut state, PageKey::Escape, &ctx),
        [Action::ClosedPreview]
    );
    assert!(
        !state.preview_open(),
        "Esc closes the preview and nothing else"
    );
    let third = state.items()[2].id;
    assert_eq!(
        send(&mut state, Message::Page(PageMessage::Opened(third)), &ctx),
        [Action::OpenedPreview]
    );
    assert_eq!(place(&state), 2);
    state.set_focus(Pane::Preview);
    assert!(key(&mut state, PageKey::Enter, &ctx).is_empty());
    assert!(state.is_reading());
}

#[test]
fn escape_after_f3_returns_to_the_same_list_and_cursor() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    go_to(&mut state, 5, &fake, &ctx);
    let scope = state.scope().clone();
    assert!(send(&mut state, Message::OpenBig, &ctx).is_empty());
    assert!(state.is_reading());
    assert!(key(&mut state, PageKey::Escape, &ctx).is_empty());
    assert!(!state.is_reading());
    assert_eq!(state.scope(), &scope);
    assert_eq!(state.current().unwrap().id, id(5));
    assert_eq!(key(&mut state, PageKey::Escape, &ctx), vec![Action::Closed]);
}

#[test]
fn escape_after_a_mail_was_shown_from_elsewhere_returns_to_its_folder_list() {
    let fake = Arc::new(Fake::crowded());
    let ctx = ctx_of(&fake);
    let (mut state, _task) = open_reading(
        MailRef {
            id: id(7),
            account: PRIVAT.to_owned(),
            folder: INBOX.to_owned(),
        },
        &ctx,
    );
    answer(&mut state, Job::Boxes, &fake, &ctx);
    let list = ncrs_mail_view::list_job(&state);
    answer(&mut state, list, &fake, &ctx);
    assert!(state.is_reading());
    assert!(key(&mut state, PageKey::Escape, &ctx).is_empty());
    assert!(!state.is_reading());
    assert_eq!(state.scope(), &privat_inbox());
    assert_eq!(state.current().unwrap().id, id(7));
}

#[test]
fn space_marks_mails_and_delete_acts_on_all_marked_mails() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    go_to(&mut state, 3, &fake, &ctx);
    key(&mut state, PageKey::Space, &ctx);
    assert_eq!(
        place(&state),
        index_of(&state, 3),
        "Space stays on its mail"
    );
    key(&mut state, DOWN, &ctx);
    key(&mut state, PageKey::Space, &ctx);
    assert_eq!(marked(&state), [id(3), id(4)]);
    send(&mut state, Message::Delete, &ctx);
    let mails = state.confirm().unwrap().mails.clone();
    assert_eq!(mails.len(), 2);
    key(&mut state, TAB, &ctx);
    send(&mut state, Message::ConfirmAccept, &ctx);
    answer(&mut state, Job::DeleteMany(mails.clone()), &fake, &ctx);
    assert_eq!(
        fake.calls(),
        mails.into_iter().map(Call::Delete).collect::<Vec<_>>()
    );
    assert!(state
        .undo
        .as_ref()
        .is_some_and(|undo| undo.mails.len() == 2));
    assert!(state.notice().is_some());
    assert!(marked(&state).is_empty());
    assert_eq!(state.items().len(), 43);
}

#[test]
fn a_failed_mail_among_deleted_ones_keeps_its_failure_on_screen() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    let failed = MailRef {
        account: PRIVAT.to_owned(),
        folder: INBOX.to_owned(),
        id: id(3),
    };
    let deleted = MailRef {
        id: id(4),
        ..failed.clone()
    };
    send(
        &mut state,
        Message::FinishedMany {
            what: Done::Deleted,
            results: vec![
                (failed, Err(SourceError::Failed("refused".to_owned()))),
                (deleted, Ok(())),
            ],
        },
        &ctx,
    );
    assert_eq!(
        state.failure(),
        Some(&Failure::Source(SourceError::Failed("refused".to_owned())))
    );
    assert!(state.items().iter().all(|item| item.id != id(4)));
    assert!(state.items().iter().any(|item| item.id == id(3)));
}

#[test]
fn space_on_a_marked_mail_takes_the_mark_off() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    key(&mut state, PageKey::Space, &ctx);
    assert_eq!(marked(&state), [id(1)]);
    key(&mut state, PageKey::Space, &ctx);
    assert!(marked(&state).is_empty());
}

#[test]
fn tab_asks_the_app_to_switch_panels_and_the_preview_scrolls_with_the_focus() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    assert_eq!(state.focus(), Pane::List);
    assert_eq!(key(&mut state, TAB, &ctx), [Action::SwitchPanel]);
    state.set_focus(Pane::Preview);
    key(&mut state, DOWN, &ctx);
    assert_eq!(place(&state), 0, "the arrows scroll the mail now");
    state.set_focus(Pane::List);
    key(&mut state, DOWN, &ctx);
    assert_eq!(place(&state), 1);
}

#[test]
fn f5_asks_when_a_file_of_that_name_is_there_and_the_answer_decides() {
    let folder = tempfile::tempdir().unwrap();
    let existing = folder.path().join("Abschlag_2026-12.pdf");
    std::fs::write(&existing, b"old").unwrap();
    let fake = Arc::new(Fake::crowded());
    let (mut state, mut ctx) = tab_on(privat_inbox(), &fake);
    ctx.save_folder = Some(folder.path().to_path_buf());
    go_to(&mut state, 12, &fake, &ctx);
    assert!(save(&mut state, &ctx).is_empty());
    let picker = state.move_picker().unwrap();
    assert!(matches!(picker.purpose, PickerPurpose::SaveConflict(_)));
    let keys: Vec<&str> = picker.folders.iter().map(|(key, _)| key.as_str()).collect();
    assert_eq!(
        keys,
        [
            CONFLICT_CANCEL,
            CONFLICT_SKIP,
            CONFLICT_REPLACE,
            CONFLICT_ALL
        ],
        "the buttons in the order of the dialog, then the box"
    );
    assert_eq!(picker.cursor, 0, "Enter cancels first, as on the board");

    let replaced = send(
        &mut state,
        Message::MenuPicked(CONFLICT_REPLACE.to_owned()),
        &ctx,
    );
    match replaced.as_slice() {
        [Action::SaveAttachments { parts, replace, .. }] => {
            assert_eq!(parts.len(), 1);
            assert_eq!(replace, &vec![existing.clone()]);
        }
        other => panic!("expected one save action, got {other:?}"),
    }

    save(&mut state, &ctx);
    let kept = send(
        &mut state,
        Message::MenuPicked(CONFLICT_SKIP.to_owned()),
        &ctx,
    );
    assert!(kept.is_empty(), "keeping the old file saves nothing");
    assert!(state.move_picker().is_none());

    save(&mut state, &ctx);
    let cancelled = send(
        &mut state,
        Message::MenuPicked(CONFLICT_CANCEL.to_owned()),
        &ctx,
    );
    assert!(cancelled.is_empty());
    assert!(state.move_picker().is_none());
}

#[test]
fn a_hostile_attachment_name_never_points_a_replace_path_outside_the_folder() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("evil.txt"), b"old").unwrap();
    for hostile in ["../evil.txt", "/tmp/evil.txt", "..\\evil.txt"] {
        let fake = Arc::new(Fake::crowded());
        *fake.attachment_name.lock().unwrap() = Some(hostile.to_owned());
        let (mut state, mut ctx) = tab_on(privat_inbox(), &fake);
        ctx.save_folder = Some(folder.path().to_path_buf());
        go_to(&mut state, 12, &fake, &ctx);
        save(&mut state, &ctx);
        if state.move_picker().is_none() {
            continue;
        }
        let actions = send(
            &mut state,
            Message::MenuPicked(CONFLICT_REPLACE.to_owned()),
            &ctx,
        );
        for action in actions {
            if let Action::SaveAttachments { replace, .. } = action {
                assert!(
                    replace
                        .iter()
                        .all(|path| path.parent() == Some(folder.path())),
                    "{hostile}: {replace:?}"
                );
            }
        }
    }
}

#[test]
fn a_file_that_came_and_left_by_mail_asks_which_mail_to_show() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    let wanted = state.items()[5].reference();
    let mails = vec![
        (
            state.items()[2].reference(),
            "Telekom · Rechnung".to_owned(),
        ),
        (wanted.clone(), "Sparkasse · Kontoauszug".to_owned()),
    ];
    send(&mut state, Message::WhichMail(mails), &ctx);
    assert!(matches!(
        state.move_picker().map(|picker| &picker.purpose),
        Some(PickerPurpose::WhichMail(_))
    ));
    key(&mut state, DOWN, &ctx);
    key(&mut state, PageKey::Enter, &ctx);
    let list = ncrs_mail_view::list_job(&state);
    answer(&mut state, list, &fake, &ctx);
    assert!(state.is_reading());
    assert_eq!(state.current().unwrap().id, wanted.id);
    key(&mut state, PageKey::Escape, &ctx);
    assert!(!state.is_reading());
    assert_eq!(state.current().unwrap().id, wanted.id);
}

#[test]
fn reading_big_goes_to_the_next_and_the_previous_mail() {
    let fake = Arc::new(Fake::crowded());
    let ctx = ctx_of(&fake);
    let (mut state, _task) = open_reading(
        MailRef {
            id: id(2),
            account: PRIVAT.to_owned(),
            folder: INBOX.to_owned(),
        },
        &ctx,
    );
    answer(&mut state, Job::Boxes, &fake, &ctx);
    let list = ncrs_mail_view::list_job(&state);
    answer(&mut state, list, &fake, &ctx);
    assert!(state.is_reading());
    let start = index_of(&state, 2);
    assert_eq!(place(&state), start);
    send(&mut state, Message::NextMail, &ctx);
    assert_eq!(place(&state), start + 1);
    send(&mut state, Message::PreviousMail, &ctx);
    send(&mut state, Message::PreviousMail, &ctx);
    assert_eq!(place(&state), start - 1);
}

#[test]
fn a_mail_read_big_is_the_one_deleted_also_while_others_are_marked() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    go_to(&mut state, 3, &fake, &ctx);
    key(&mut state, PageKey::Space, &ctx);
    go_to(&mut state, 5, &fake, &ctx);
    send(&mut state, Message::OpenBig, &ctx);
    assert_eq!(marked(&state), [id(3)]);
    let open = state.current().unwrap().reference();
    send(&mut state, Message::Delete, &ctx);
    assert_eq!(state.confirm().unwrap().mails, [open]);
}

#[test]
fn delete_asks_first_and_cancel_leaves_everything() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    send(&mut state, Message::Delete, &ctx);
    let ask = state.confirm().unwrap();
    assert_eq!(ask.account_label, "Privat");
    send(&mut state, Message::ConfirmCancel, &ctx);
    assert!(state.confirm().is_none());
    send(&mut state, Message::Delete, &ctx);
    key(&mut state, PageKey::Enter, &ctx);
    assert!(
        state.confirm().is_none(),
        "Enter on the default button cancels"
    );
    assert!(fake.calls().is_empty());
    assert_eq!(state.items().len(), 45);
}

#[test]
fn delete_confirmed_calls_the_source_and_drops_the_row() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    go_to(&mut state, 5, &fake, &ctx);
    let mail = state.current().unwrap().reference();
    send(&mut state, Message::Delete, &ctx);
    key(&mut state, TAB, &ctx);
    send(&mut state, Message::ConfirmAccept, &ctx);
    assert!(state.confirm().is_none());
    answer(&mut state, Job::Delete(mail.clone()), &fake, &ctx);
    assert_eq!(fake.calls(), vec![Call::Delete(mail)]);
    assert!(state.items().iter().all(|item| item.id != id(5)));
    assert_eq!(state.items().len(), 44);
}

#[test]
fn a_mail_the_server_lost_cannot_be_deleted_but_stays_readable() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    go_to(&mut state, 40, &fake, &ctx);
    assert!(state.current().unwrap().gone_since.is_some());
    assert!(state.body().is_some());
    send(&mut state, Message::Delete, &ctx);
    assert!(state.confirm().is_none());
    assert_eq!(
        state.failure(),
        Some(&Failure::Source(SourceError::NotFound))
    );
    send(&mut state, Message::ReadStored, &ctx);
    assert!(fake
        .calls()
        .iter()
        .all(|call| !matches!(call, Call::Delete(_))));
}

#[test]
fn what_went_wrong_with_a_mail_is_gone_once_the_user_moves_to_another() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    go_to(&mut state, 5, &fake, &ctx);
    send(
        &mut state,
        Message::BodyLoaded {
            id: id(5),
            result: Err(SourceError::NotFound),
        },
        &ctx,
    );
    assert!(state.failure().is_some());
    key(&mut state, DOWN, &ctx);
    assert_eq!(state.failure(), None);
}

#[test]
fn a_mail_that_was_not_deleted_is_named_after_the_others_left_the_list() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    let mails: Vec<_> = state
        .items()
        .iter()
        .take(2)
        .map(|item| item.reference())
        .collect();
    let failure = SourceError::Failed("the server said no".to_owned());
    let results = vec![
        (mails[0].clone(), Ok(())),
        (mails[1].clone(), Err(failure.clone())),
    ];
    send(
        &mut state,
        Message::FinishedMany {
            what: Done::Deleted,
            results,
        },
        &ctx,
    );
    assert_eq!(state.current().unwrap().id, mails[1].id);
    assert_eq!(state.failure(), Some(&Failure::Source(failure)));
}

#[test]
fn an_account_that_cannot_be_reached_says_so_instead_of_queueing() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(
        Scope::Folder {
            account: FIRMA.to_owned(),
            folder: INBOX.to_owned(),
        },
        &fake,
    );
    assert!(state.trouble().is_some());
    send(&mut state, Message::Delete, &ctx);
    assert!(state.confirm().is_none());
    assert_eq!(
        state.failure(),
        Some(&Failure::Offline {
            account_label: "Firma".to_owned()
        })
    );
    send(&mut state, Message::Move, &ctx);
    assert!(state.move_picker().is_none());
}

#[test]
fn a_rejected_password_leads_to_the_accounts_page() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    assert!(state.trouble().is_none());
    let mail = state.current().unwrap().reference();
    send(
        &mut state,
        Message::Finished {
            mail,
            what: ncrs_mail_view::Done::Deleted,
            result: Err(SourceError::PasswordRejected),
        },
        &ctx,
    );
    let (account, _) = state.trouble().unwrap();
    assert_eq!(account, PRIVAT);
    assert_eq!(
        send(&mut state, Message::OpenAccounts, &ctx),
        vec![Action::OpenAccounts {
            account: Some(PRIVAT.to_owned())
        }]
    );
}

#[test]
fn save_attachments_hands_the_parts_to_the_app() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, mut ctx) = tab_on(privat_inbox(), &fake);
    let folder = tempfile::tempdir().unwrap();
    ctx.save_folder = Some(folder.path().to_path_buf());
    go_to(&mut state, 8, &fake, &ctx);
    let actions = save(&mut state, &ctx);
    match actions.as_slice() {
        [Action::SaveAttachments { parts, .. }] => assert_eq!(parts.len(), 2),
        other => panic!("expected one save action, got {other:?}"),
    }
}

#[test]
fn run_job_reports_what_the_source_said() {
    let fake = Fake::crowded();
    let missing = run_job(&fake, Job::Body(id(9_999)));
    assert!(matches!(
        missing,
        Message::BodyLoaded {
            result: Err(SourceError::NotFound),
            ..
        }
    ));
}

#[test]
fn the_row_menu_walks_with_the_arrows_and_asks_the_delete_question() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    key(&mut state, PageKey::Menu, &ctx);
    assert_eq!(state.page().menu().unwrap().cursor(), 0);
    key(&mut state, DOWN, &ctx);
    key(&mut state, DOWN, &ctx);
    key(&mut state, DOWN, &ctx);
    assert_eq!(state.page().menu().unwrap().cursor(), 3);
    key(&mut state, PageKey::Enter, &ctx);
    assert!(state.page().menu().is_none());
    assert!(state.confirm().is_some());
}

#[test]
fn a_right_click_puts_the_cursor_on_the_row_and_opens_its_menu() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    let fourth = state.items()[3].id;
    send(&mut state, Message::Page(PageMessage::MenuAt(fourth)), &ctx);
    assert_eq!(place(&state), 3);
    assert!(state.page().menu().is_some());
}

#[test]
fn escape_closes_the_row_menu_before_the_tab() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    key(&mut state, PageKey::Menu, &ctx);
    assert_eq!(key(&mut state, PageKey::Escape, &ctx), vec![]);
    assert!(state.page().menu().is_none());
    assert_eq!(key(&mut state, PageKey::Escape, &ctx), vec![Action::Closed]);
}

#[test]
fn the_entries_of_the_row_menu_run_the_commands_of_the_tab() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    let mail = state.current().unwrap().reference();
    key(&mut state, PageKey::Menu, &ctx);
    assert!(pick_entry(&mut state, RowEntry::Read, &ctx).is_empty());
    assert!(state.is_reading());
    key(&mut state, PageKey::Escape, &ctx);
    key(&mut state, PageKey::Menu, &ctx);
    assert_eq!(
        pick_entry(&mut state, RowEntry::RuleFromMail, &ctx),
        vec![Action::RuleFromMail(mail)]
    );
    key(&mut state, PageKey::Menu, &ctx);
    pick_entry(&mut state, RowEntry::Move, &ctx);
    assert!(state.move_picker().is_some());
}

#[test]
fn a_keychain_refusal_stops_the_account_with_a_box_and_try_again_starts_the_sync_over() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    send(
        &mut state,
        Message::Event(ncrs_mail_view::MailEvent::Failed {
            account: PRIVAT.to_owned(),
            error: SourceError::KeychainRefused,
        }),
        &ctx,
    );
    let (account, stopped) = state.trouble().unwrap();
    assert_eq!(account, PRIVAT);
    assert!(matches!(
        stopped,
        ncrs_mail_view::AccountState::KeychainRefused { .. }
    ));
    assert!(state.failure().is_none());
    let asked = send(&mut state, Message::Retry, &ctx);
    assert!(asked.contains(&Action::RestartSync));
    assert!(state.trouble().is_none());
}

fn sign_in_expired() -> Message {
    Message::Event(ncrs_mail_view::MailEvent::Failed {
        account: PRIVAT.to_owned(),
        error: SourceError::SignInExpired,
    })
}

#[test]
fn a_failure_of_the_sync_stays_at_the_account_when_the_mailboxes_are_read_after_it() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    send(&mut state, sign_in_expired(), &ctx);
    answer(&mut state, Job::Boxes, &fake, &ctx);
    let (account, stopped) = state.trouble().unwrap();
    assert_eq!(account, PRIVAT);
    assert!(matches!(
        stopped,
        ncrs_mail_view::AccountState::SignInExpired { .. }
    ));
}

#[test]
fn a_failure_that_has_no_word_of_its_own_lands_at_the_account_not_only_in_the_status_bar() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    send(
        &mut state,
        Message::Event(ncrs_mail_view::MailEvent::Failed {
            account: PRIVAT.to_owned(),
            error: SourceError::Failed("the token endpoint answered 500".to_owned()),
        }),
        &ctx,
    );
    answer(&mut state, Job::Boxes, &fake, &ctx);
    let (account, stopped) = state.trouble().unwrap();
    assert_eq!(account, PRIVAT);
    assert!(matches!(
        stopped,
        ncrs_mail_view::AccountState::SyncFailing { .. }
    ));
}

#[test]
fn an_account_that_comes_online_is_clear_again() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    send(&mut state, sign_in_expired(), &ctx);
    send(
        &mut state,
        Message::Event(ncrs_mail_view::MailEvent::Online {
            account: PRIVAT.to_owned(),
        }),
        &ctx,
    );
    answer(&mut state, Job::Boxes, &fake, &ctx);
    assert!(state.trouble().is_none());
}

#[test]
fn a_failure_the_app_kept_while_no_tab_was_open_shows_at_the_account() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, mut ctx) = tab_on(privat_inbox(), &fake);
    ctx.sync_failures = vec![(PRIVAT.to_owned(), SourceError::SignInExpired)];
    send(
        &mut state,
        Message::Page(PageMessage::MenuMeasured(None)),
        &ctx,
    );
    assert!(state.trouble().is_some());
}

#[test]
fn saved_attachments_say_the_file_and_the_folder_and_several_say_how_many() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    let folder = std::path::PathBuf::from("/tmp/Downloads");
    send(
        &mut state,
        Message::Saved(Ok(vec![folder.join("Vertrag-Test.txt")])),
        &ctx,
    );
    assert_eq!(
        state.notice(),
        Some("Vertrag-Test.txt in Downloads gespeichert")
    );
    send(
        &mut state,
        Message::Saved(Ok(vec![folder.join("a.pdf"), folder.join("b.pdf")])),
        &ctx,
    );
    assert_eq!(state.notice(), Some("2 Dateien in Downloads gespeichert"));
    key(&mut state, DOWN, &ctx);
    assert_eq!(state.notice(), None);
}

#[test]
fn two_clashing_files_are_asked_one_by_one_unless_for_all_is_on() {
    let folder = tempfile::tempdir().unwrap();
    for name in ["Buchung.pdf", "Bahncard Übersicht.pdf"] {
        std::fs::write(folder.path().join(name), b"old").unwrap();
    }
    let fake = Arc::new(Fake::crowded());
    let (mut state, mut ctx) = tab_on(privat_inbox(), &fake);
    ctx.save_folder = Some(folder.path().to_path_buf());
    go_to(&mut state, 8, &fake, &ctx);

    save(&mut state, &ctx);
    assert_eq!(state.move_picker().unwrap().folders.len(), 4);
    send(
        &mut state,
        Message::MenuPicked(CONFLICT_REPLACE.to_owned()),
        &ctx,
    );
    assert!(
        state.move_picker().is_some(),
        "the second file is asked about on its own"
    );
    let saved = send(
        &mut state,
        Message::MenuPicked(CONFLICT_SKIP.to_owned()),
        &ctx,
    );
    match saved.as_slice() {
        [Action::SaveAttachments { parts, replace, .. }] => {
            assert_eq!(parts.len(), 1);
            assert_eq!(replace.len(), 1);
        }
        other => panic!("expected one save action, got {other:?}"),
    }

    save(&mut state, &ctx);
    send(
        &mut state,
        Message::MenuPicked(CONFLICT_ALL.to_owned()),
        &ctx,
    );
    assert!(
        state.move_picker().is_some(),
        "switching for all on keeps the question open"
    );
    let once = send(
        &mut state,
        Message::MenuPicked(CONFLICT_REPLACE.to_owned()),
        &ctx,
    );
    assert!(state.move_picker().is_none(), "asked once for both files");
    match once.as_slice() {
        [Action::SaveAttachments { parts, replace, .. }] => {
            assert_eq!(parts.len(), 2);
            assert_eq!(replace.len(), 2);
        }
        other => panic!("expected one save action, got {other:?}"),
    }
}

#[test]
fn the_which_mail_menu_names_the_account_as_the_list_does() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    let mails = vec![
        (
            state.items()[2].reference(),
            "Telekom · Rechnung".to_owned(),
        ),
        (
            state.items()[5].reference(),
            "Sparkasse · Kontoauszug".to_owned(),
        ),
    ];
    send(&mut state, Message::WhichMail(mails), &ctx);
    let picker = state.move_picker().unwrap();
    assert!(picker
        .folders
        .iter()
        .all(|(_, line)| line.ends_with(" · Privat")));
}

#[test]
fn the_mailboxes_key_asks_for_the_drive_menu_and_keeps_the_list() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = all_inboxes(&fake);
    let scope = state.scope().clone();
    let cursor = place(&state);
    assert_eq!(
        send(&mut state, Message::OpenMailboxes, &ctx),
        vec![Action::OpenMailboxMenu]
    );
    assert_eq!(state.scope(), &scope);
    assert_eq!(place(&state), cursor);
    assert_eq!(state.focus(), Pane::List);
}

#[test]
fn the_conflict_dialog_walks_its_buttons_with_the_side_keys_and_space_ticks_for_all() {
    use iced::keyboard::key::Named;
    use iced::keyboard::{Key, Modifiers};

    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("Abschlag_2026-12.pdf"), b"old").unwrap();
    let fake = Arc::new(Fake::crowded());
    let (mut state, mut ctx) = tab_on(privat_inbox(), &fake);
    ctx.save_folder = Some(folder.path().to_path_buf());
    go_to(&mut state, 12, &fake, &ctx);
    save(&mut state, &ctx);

    let keys = ncrs_mail_view::MailKeys::default();
    let mode = state.key_mode();
    let press = |named: Named| {
        ncrs_mail_view::mail_key(&keys, &Key::Named(named), Modifiers::empty(), mode, false)
            .unwrap()
    };
    let cursor_after = |target: &mut ncrs_mail_view::State, named: Named| {
        send(target, press(named), &ctx);
        let picker = target.move_picker().unwrap();
        picker.cursor
    };

    assert_eq!(state.move_picker().unwrap().cursor, 0);
    assert_eq!(cursor_after(&mut state, Named::ArrowRight), 1);
    assert_eq!(cursor_after(&mut state, Named::Tab), 2);
    assert_eq!(cursor_after(&mut state, Named::Tab), 0, "it wraps");
    assert_eq!(cursor_after(&mut state, Named::ArrowLeft), 2, "and back");

    let ticked = |target: &ncrs_mail_view::State| match &target.move_picker().unwrap().purpose {
        PickerPurpose::SaveConflict(conflict) => conflict.for_all,
        _ => panic!("the conflict dialog is gone"),
    };
    assert!(!ticked(&state));
    assert_eq!(cursor_after(&mut state, Named::Space), 2, "the focus stays");
    assert!(ticked(&state));
    send(&mut state, press(Named::Space), &ctx);
    assert!(!ticked(&state));
}

#[test]
fn the_trouble_of_a_read_mail_is_the_one_of_its_own_account() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = all_inboxes(&fake);
    let place_of = |shown: &ncrs_mail_view::State, account: &str| {
        shown
            .items()
            .iter()
            .position(|mail| mail.account == account)
            .unwrap()
    };
    let privat = place_of(&state, PRIVAT);
    press_row(&mut state, privat, &ctx);
    assert_eq!(
        state.trouble().map(|(account, _)| account),
        Some(FIRMA.to_owned())
    );
    assert!(state.trouble_of_current_mail().is_none());
    assert_eq!(
        send(&mut state, Message::OpenAccounts, &ctx),
        vec![Action::OpenAccounts {
            account: Some(FIRMA.to_owned())
        }]
    );

    let firma = place_of(&state, FIRMA);
    press_row(&mut state, firma, &ctx);
    assert_eq!(
        state.trouble_of_current_mail().map(|(account, _)| account),
        Some(FIRMA.to_owned())
    );
}

#[test]
fn deleting_an_unread_mail_lowers_the_unread_count_at_once() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    let unread_at = state
        .items()
        .iter()
        .position(|item| item.unread)
        .expect("the crowded inbox has an unread mail");
    press_row(&mut state, unread_at, &ctx);
    let before = state.scope_unread();
    send(&mut state, Message::Delete, &ctx);
    let mails = state.confirm().unwrap().mails.clone();
    key(&mut state, TAB, &ctx);
    send(&mut state, Message::ConfirmAccept, &ctx);
    for mail in mails {
        answer(&mut state, Job::Delete(mail), &fake, &ctx);
    }
    assert_eq!(state.scope_unread(), before - 1);
}

#[test]
fn saving_again_takes_the_old_failure_from_the_status_bar() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, mut ctx) = tab_on(privat_inbox(), &fake);
    ctx.save_folder = Some("/tmp/Downloads".into());
    go_to(&mut state, 8, &fake, &ctx);
    let refused = SourceError::Failed("folder is read only".to_owned());
    send(&mut state, Message::Saved(Err(refused)), &ctx);
    assert!(state.failure().is_some());

    send(&mut state, Message::SaveAttachments, &ctx);
    assert_eq!(state.failure(), None);
}

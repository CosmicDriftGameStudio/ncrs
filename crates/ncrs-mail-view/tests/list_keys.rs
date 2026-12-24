//! The keys of every page in the mail tab: the list with its marks, filter and menu, the mail read
//! big, the target question and the form, each through real key presses.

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

use iced::keyboard::key::Named;
use iced::keyboard::Key;
use ncrs_index::{DocumentId, TargetId};
use ncrs_mail_view::{
    mail_key, open, update, Action, ComposeField, ComposeMessage, Ctx, FilingFacts, FilingTarget,
    Job, MailItem, Message, Mode, Pane, Scope, SourceError, State,
};
use ncrs_ui_kit::confirm::ConfirmFocus;
use ncrs_ui_kit::page::keys::KeyMode;
use ncrs_ui_kit::page::list_page::PageMessage;
use ncrs_ui_kit::page::test_support::Rig;

use common::{answer, ctx_of, go_to, id, marked, tab_on, Fake, INBOX, INVOICES, PRIVAT};

type MailRig = Rig<State, Ctx, Message, Action>;

fn privat_inbox() -> Scope {
    Scope::Folder {
        account: PRIVAT.to_owned(),
        folder: INBOX.to_owned(),
    }
}

fn rig((opened, surroundings): (State, Ctx)) -> MailRig {
    Rig {
        state: opened,
        ctx: surroundings,
        key: |state, ctx, key, held| {
            let menu_pressed = *key == Key::Named(Named::ContextMenu);
            mail_key(&ctx.keys, key, held, state.key_mode(), menu_pressed)
        },
        update: |state, message, ctx| update(state, message, ctx).1,
        answers: |_| None,
    }
}

fn inbox() -> (MailRig, Arc<Fake>) {
    let fake = Arc::new(Fake::crowded());
    (rig(tab_on(privat_inbox(), &fake)), fake)
}

/// The filter field with `text` in it.
fn type_filter(tab: &mut MailRig, text: &str) {
    tab.press("/");
    tab.send(Message::Page(PageMessage::Typed(text.to_owned())));
}

fn read_again(tab: &mut MailRig, items: Vec<MailItem>) {
    tab.send(Message::Listed {
        generation: tab.state.generation,
        result: Ok(items),
    });
}

fn at(tab: &MailRig) -> DocumentId {
    tab.state.current().unwrap().id
}

fn unread(tab: &MailRig) -> Vec<DocumentId> {
    let items = tab.state.items().iter();
    items
        .filter(|item| item.unread)
        .map(|item| item.id)
        .collect()
}

fn asked_to_delete(tab: &MailRig) -> Vec<DocumentId> {
    let mails = &tab.state.confirm().unwrap().mails;
    mails.iter().map(|mail| mail.id).collect()
}

#[test]
fn a_new_mail_on_top_neither_takes_the_cursor_nor_turns_read() {
    let (mut tab, _fake) = inbox();
    let mut items = tab.state.items().to_vec();
    items.insert(
        0,
        MailItem {
            id: id(900),
            unread: true,
            ..items[0].clone()
        },
    );
    read_again(&mut tab, items);
    assert_eq!(at(&tab), id(1));
    assert_eq!(tab.state.asked_for, Some(id(1)), "the new one is not read");
    assert!(unread(&tab).contains(&id(900)));
}

#[test]
fn typing_in_the_filter_reads_no_mail_and_enter_goes_to_the_list() {
    let (mut tab, _fake) = inbox();
    let unread_before = unread(&tab);
    type_filter(&mut tab, "hetzner");
    assert_eq!(at(&tab), id(7), "an unread mail the cursor passes by");
    assert_eq!(tab.state.asked_for, None);
    assert_eq!(unread(&tab), unread_before);

    let actions = tab.press("enter");
    assert_eq!(actions, []);
    assert!(!tab.state.preview_open());
    assert_eq!(tab.state.asked_for, Some(id(7)));
}

#[test]
fn shift_down_marks_and_delete_asks_about_all_of_them_standing_on_cancel() {
    let (mut tab, fake) = inbox();
    tab.press("shift+down shift+down f8");
    assert_eq!(asked_to_delete(&tab), [id(1), id(2), id(3)]);
    let question = tab.state.confirm().unwrap().question;
    assert_eq!(question.focus(), ConfirmFocus::Cancel);

    tab.press("enter");
    assert!(tab.state.confirm().is_none());
    assert!(fake.calls().is_empty());
    assert_eq!(tab.state.items().len(), 45);
}

#[test]
fn mark_all_marks_what_the_filter_shows() {
    let (mut tab, _fake) = inbox();
    type_filter(&mut tab, "hetzner");
    tab.press("enter cmd+a");
    assert_eq!(marked(&tab.state), [id(7), id(19), id(31), id(43)]);
}

#[test]
fn delete_in_the_menu_means_the_one_mail_and_on_a_marked_row_all_marked_ones() {
    let (mut tab, _fake) = inbox();
    tab.press("shift+down down menu down down down enter");
    assert_eq!(asked_to_delete(&tab), [id(3)]);
    tab.press("esc up menu down down down enter");
    assert_eq!(asked_to_delete(&tab), [id(1), id(2)]);
}

#[test]
fn the_cursor_takes_the_place_of_a_deleted_mail_and_keeps_its_mail_when_the_list_is_read_again() {
    let (mut tab, fake) = inbox();
    tab.press("down down f8");
    let mails = tab.state.confirm().unwrap().mails.clone();
    tab.press("tab enter");
    answer(&mut tab.state, Job::DeleteMany(mails), &fake, &tab.ctx);
    assert_eq!(at(&tab), id(4));

    let items = tab.state.items()[2..].to_vec();
    read_again(&mut tab, items);
    assert_eq!(at(&tab), id(4));
}

#[test]
fn the_cursor_takes_the_place_of_a_mail_that_was_clicked_and_deleted() {
    let (mut tab, fake) = inbox();
    tab.send(Message::Page(PageMessage::Pressed(id(5))));
    tab.press("f8");
    let mails = tab.state.confirm().unwrap().mails.clone();
    tab.press("tab enter");
    answer(&mut tab.state, Job::DeleteMany(mails), &fake, &tab.ctx);
    assert_eq!(at(&tab), id(6));
}

#[test]
fn delete_means_the_marked_mail_also_while_the_filter_hides_it() {
    let (mut tab, _fake) = inbox();
    tab.press("space");
    type_filter(&mut tab, "hetzner");
    tab.press("enter f8");
    assert_eq!(asked_to_delete(&tab), [id(1)]);
}

#[test]
fn tab_leaves_an_open_menu_and_the_panel_alone() {
    let (mut tab, _fake) = inbox();
    assert_eq!(tab.press("menu tab"), []);
    assert!(tab.state.page().menu().is_some());
}

#[test]
fn the_filter_gives_the_keys_to_what_a_click_opens_over_it() {
    let (mut tab, _fake) = inbox();
    type_filter(&mut tab, "hetzner");
    tab.send(Message::Delete);
    assert_eq!(asked_to_delete(&tab), [id(7)]);
    tab.press("esc");
    assert_eq!(tab.state.key_mode().page, KeyMode::List);

    tab.press("/");
    tab.send(Message::OpenBig);
    tab.press("tab");
    assert!(tab.state.show_source);
}

#[test]
fn a_mail_opened_out_of_the_filter_reads_its_text() {
    let (mut tab, _fake) = inbox();
    type_filter(&mut tab, "hetzner");
    assert_eq!(tab.state.asked_for, None, "typing fetches nothing");
    tab.send(Message::OpenBig);
    assert_eq!(tab.state.asked_for, Some(id(7)));
}

#[test]
fn the_question_before_copying_counts_the_mails_the_filter_hides() {
    let (mut tab, _fake) = inbox();
    tab.ctx.save_folder = Some("/Users/marc/Documents".into());
    tab.press("cmd+a");
    tab.send(Message::SaveAttachments);
    let all = tab.state.confirm().unwrap();
    assert_eq!(all.hidden, 0);
    let count = all.mails.len();
    tab.press("esc");
    type_filter(&mut tab, "hetzner");
    tab.press("enter");
    tab.send(Message::SaveAttachments);
    let asked = tab.state.confirm().unwrap();
    assert_eq!(asked.mails.len(), count);
    assert!(asked.hidden > 0 && asked.hidden <= count);
}

#[test]
fn typing_in_the_filter_takes_the_keys_from_the_mail_beside_it() {
    let (mut tab, _fake) = inbox();
    tab.press("enter");
    assert_eq!(tab.state.focus(), Pane::Preview);
    tab.send(Message::Page(PageMessage::Typed("h".to_owned())));
    assert_eq!(tab.state.focus(), Pane::List);
    assert_eq!(tab.state.key_mode().page, KeyMode::Field);
}

#[test]
fn the_arrows_move_the_target_and_not_the_list() {
    let (mut tab, fake) = inbox();
    let filing_target = |name: &str, mail_folder: Option<&str>| FilingTarget {
        id: TargetId::new(name).unwrap(),
        name: name.to_owned(),
        path: format!("/Users/marc/Documents/{name}").into(),
        mail_folder: mail_folder.map(str::to_owned),
    };
    tab.ctx.filing_targets = vec![
        filing_target("rechnungen", Some(INVOICES)),
        filing_target("reisen", None),
    ];
    tab.send(Message::File);
    let asked = tab.state.filing().unwrap();
    let job = Job::Filing {
        round: asked.round,
        mails: asked.mails.clone(),
        facts: FilingFacts {
            access: None,
            sources: Vec::new(),
        },
    };
    answer(&mut tab.state, job, &fake, &tab.ctx);
    tab.send(Message::MenuChoice(1));

    let actions = tab.press("down space down enter");
    match actions.as_slice() {
        [Action::FileMailTo {
            mail,
            target,
            move_after,
            ..
        }] => {
            assert_eq!(mail.id, id(1));
            assert_eq!(*target, TargetId::new("reisen").unwrap());
            assert!(
                move_after.is_some(),
                "an arrow at the end keeps what Space chose"
            );
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(at(&tab), id(1));
}

#[test]
fn a_mail_read_big_scrolls_shows_its_source_and_offers_no_reading_in_its_menu() {
    let (mut tab, _fake) = inbox();
    tab.press("down f3 pagedown");
    assert_eq!((tab.state.mode, at(&tab)), (Mode::Reading, id(2)));
    tab.press("tab");
    assert!(tab.state.show_source);
    tab.press("tab");
    assert!(!tab.state.show_source);

    tab.press("menu");
    let groups = tab.state.page().menu().unwrap().groups();
    assert!(groups.len() > 1);
    assert_eq!(groups[0][0].message, None);
    assert!(groups[1][0].message.is_some());
}

#[test]
fn escape_closes_one_thing_for_each_press() {
    let (mut tab, _fake) = inbox();
    type_filter(&mut tab, "hetzner");
    assert_eq!(tab.press("enter enter"), [Action::OpenedPreview]);
    tab.state.set_focus(Pane::List);

    tab.press("menu");
    assert_eq!(tab.press("esc"), []);
    assert!(tab.state.page().menu().is_none());

    tab.press("/");
    assert_eq!(tab.press("esc"), []);
    assert!(tab.state.preview_open());
    assert_eq!(tab.press("esc"), [Action::ClosedPreview]);
    assert_eq!(tab.state.page().filter(), "hetzner");

    assert_eq!(tab.press("esc"), []);
    assert_eq!(tab.state.page().filter(), "");
    assert_eq!(tab.press("esc"), [Action::Closed]);
}

#[test]
fn escape_closes_the_proposals_before_it_asks_and_the_question_goes_both_ways() {
    let (mut tab, fake) = inbox();
    tab.send(Message::Reply);
    tab.send(Message::Compose(ComposeMessage::Input(
        ComposeField::To,
        "steu".to_owned(),
    )));
    answer(
        &mut tab.state,
        Job::Suggest("steu".to_owned()),
        &fake,
        &tab.ctx,
    );
    assert_eq!(tab.state.compose().unwrap().suggestions.len(), 1);

    tab.press("esc");
    let form = tab.state.compose().unwrap();
    assert!(form.suggestions.is_empty());
    assert!(form.ask.is_none());
    tab.press("esc");

    let mut focus_after = |keys: &str| {
        tab.press(keys);
        tab.state.compose().unwrap().ask.unwrap().focus
    };
    let discard = focus_after("tab");
    let cancel = focus_after("tab");
    assert_ne!(discard, cancel);
    let keep = focus_after("tab");
    assert_eq!(focus_after("shift+tab"), cancel);
    assert_eq!(focus_after("left"), discard);
    assert_eq!(focus_after("left"), keep);
}

#[test]
fn the_question_about_a_file_that_is_there_goes_backwards_too() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("Abschlag_2026-12.pdf"), b"old").unwrap();
    let (mut tab, fake) = inbox();
    tab.ctx.save_folder = Some(folder.path().to_path_buf());
    go_to(&mut tab.state, 12, &fake, &tab.ctx);
    tab.press("f5 enter");
    let mut cursor_after = |keys: &str| {
        tab.press(keys);
        tab.state.move_picker().unwrap().cursor
    };
    assert_eq!(cursor_after("shift+tab"), 2);
    assert_eq!(cursor_after("left"), 1);
}

#[test]
fn a_list_that_failed_says_so_and_retry_starts_it_again() {
    let fake = Arc::new(Fake::crowded());
    let ctx = ctx_of(&fake);
    let (state, _task) = open(privat_inbox(), &ctx);
    let mut tab = rig((state, ctx));
    answer(&mut tab.state, Job::Boxes, &fake, &tab.ctx);
    let generation = tab.state.generation;
    tab.send(Message::Listed {
        generation,
        result: Err(SourceError::NotFound),
    });
    assert_eq!(tab.state.list_failed, Some(SourceError::NotFound));
    assert!(!tab.state.is_loading());

    tab.send(Message::Retry);
    assert_eq!(tab.state.list_failed, None);
    assert!(tab.state.is_loading());
    assert_eq!(tab.state.generation, generation + 1);
}

#[test]
fn mailboxes_that_failed_say_so_and_retry_reads_them_and_then_the_list() {
    let fake = Arc::new(Fake::crowded());
    let ctx = ctx_of(&fake);
    let (state, _task) = open(privat_inbox(), &ctx);
    let mut tab = rig((state, ctx));
    assert!(tab.state.is_loading(), "not an empty folder yet");

    tab.send(Message::BoxesLoaded(Err(SourceError::NotFound)));
    assert_eq!(tab.state.list_failed, Some(SourceError::NotFound));
    assert!(!tab.state.is_loading());

    tab.send(Message::Retry);
    assert_eq!(tab.state.list_failed, None);
    assert_eq!(tab.state.generation, 0, "no list without mailboxes");
    answer(&mut tab.state, Job::Boxes, &fake, &tab.ctx);
    assert_eq!(tab.state.generation, 1);
}

#[test]
fn a_step_in_a_long_list_builds_no_row_again() {
    let mut fake = Fake::crowded();
    let inbox = (PRIVAT.to_owned(), INBOX.to_owned());
    let pattern = fake.items[&inbox][0].clone();
    let many = (1..=10_000).map(|number| MailItem {
        id: id(number),
        ..pattern.clone()
    });
    fake.items.insert(inbox, many.collect());
    let mut tab = rig(tab_on(privat_inbox(), &Arc::new(fake)));
    let rows = tab.state.shown.rows.as_ptr();
    tab.press("down down");
    assert_eq!(at(&tab), id(3));
    assert_eq!(tab.state.shown.rows.len(), 10_000);
    assert_eq!(tab.state.shown.rows.as_ptr(), rows);
}

#[test]
fn the_delete_question_counts_the_marked_mails_the_filter_hides() {
    let mut tab = rig(tab_on(privat_inbox(), &Arc::new(Fake::crowded())));
    tab.press("space down space");
    tab.send(Message::Delete);
    assert_eq!(tab.state.confirm().unwrap().hidden, 0);
    tab.press("esc");
    let gone = "no mail says this".to_owned();
    tab.send(Message::Page(PageMessage::Typed(gone)));
    tab.send(Message::Delete);
    let ask = tab.state.confirm().unwrap();
    assert_eq!((ask.mails.len(), ask.hidden), (2, 2));
}

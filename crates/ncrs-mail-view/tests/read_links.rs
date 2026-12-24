//! The links of the page of a mail read big: the activity page and the sender's earlier mails.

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

use ncrs_mail_view::{Action, Message, Scope};

use ncrs_ui_kit::page::keys::PageKey;

use common::{all_inboxes, go_to, id, key, place, send, tab_on, Fake, DOWN, INBOX, PRIVAT, UP};

fn privat_inbox() -> Scope {
    Scope::Folder {
        account: PRIVAT.to_owned(),
        folder: INBOX.to_owned(),
    }
}

#[test]
fn the_activity_link_asks_the_app_for_the_activity_page() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    send(&mut state, Message::OpenBig, &ctx);
    assert_eq!(
        send(&mut state, Message::ShowActivity, &ctx),
        vec![Action::ShowActivity]
    );
}

#[test]
fn enter_on_the_read_page_and_a_click_open_an_earlier_mail_of_the_sender() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = all_inboxes(&fake);
    go_to(&mut state, 12, &fake, &ctx);
    send(&mut state, Message::OpenBig, &ctx);
    let earlier: Vec<_> = state
        .body()
        .expect("the text of the mail is read")
        .earlier
        .iter()
        .map(|mail| mail.id)
        .collect();
    assert!(earlier.len() > 1);
    assert!(
        key(&mut state, PageKey::Enter, &ctx).is_empty(),
        "no earlier mail has the cursor while the text is read"
    );
    send(&mut state, Message::EarlierReached, &ctx);
    assert_eq!(
        key(&mut state, PageKey::Enter, &ctx),
        vec![Action::ShowMail(earlier[0])]
    );
    assert_eq!(
        send(&mut state, Message::OpenEarlier(1), &ctx),
        vec![Action::ShowMail(earlier[1])]
    );
    assert!(send(&mut state, Message::OpenEarlier(99), &ctx).is_empty());
    assert_eq!(earlier[0], id(24));
}

#[test]
fn the_arrows_go_from_the_end_of_the_text_to_the_earlier_mails_and_enter_opens_the_row_under_the_cursor(
) {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = all_inboxes(&fake);
    go_to(&mut state, 12, &fake, &ctx);
    send(&mut state, Message::OpenBig, &ctx);
    let earlier: Vec<_> = state
        .body()
        .expect("the text of the mail is read")
        .earlier
        .iter()
        .map(|mail| mail.id)
        .collect();
    assert!(earlier.len() > 1, "the fixture has several earlier mails");
    let reading = place(&state);

    assert!(key(&mut state, DOWN, &ctx).is_empty());
    assert_eq!(
        state.earlier_cursor(),
        None,
        "the text is not read to its end"
    );
    send(&mut state, Message::EarlierReached, &ctx);
    assert_eq!(state.earlier_cursor(), Some(0));
    key(&mut state, DOWN, &ctx);
    assert_eq!(state.earlier_cursor(), Some(1));
    assert_eq!(place(&state), reading, "the arrows leave the mail alone");
    assert_eq!(
        key(&mut state, PageKey::Enter, &ctx),
        vec![Action::ShowMail(earlier[1])]
    );

    for _ in 0..earlier.len() + 2 {
        key(&mut state, DOWN, &ctx);
    }
    assert_eq!(
        state.earlier_cursor(),
        Some(earlier.len() - 1),
        "it stops at the last row"
    );
    key(&mut state, UP, &ctx);
    assert_eq!(state.earlier_cursor(), Some(earlier.len() - 2));
    for _ in 0..earlier.len() {
        key(&mut state, UP, &ctx);
    }
    assert_eq!(state.earlier_cursor(), None, "and leads back to the text");
}

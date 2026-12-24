//! The first read of a folder: the estimate of what is left and the line over the list.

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
use std::time::Duration;

use iced::Size;
use ncrs_config::keymap::Keymap;
use ncrs_i18n::Language;
use ncrs_mail_view::{
    list_job, sync_head_text, MailEvent, MailKeys, Message, Scope, SyncProgress, ViewCtx,
};
use ncrs_ui_kit::palette::ThemePreset;

use common::{answer, ctx_of, now, send, since, tab_on, Fake, INBOX, INVOICES, PRIVAT};

fn progress(done: usize) -> Message {
    Message::Event(MailEvent::Progress(SyncProgress {
        account: PRIVAT.to_owned(),
        folder: INBOX.to_owned(),
        done,
        of: 2_876,
    }))
}

fn privat_inbox() -> Scope {
    Scope::Folder {
        account: PRIVAT.to_owned(),
        folder: INBOX.to_owned(),
    }
}

#[test]
fn the_estimate_comes_from_the_rate_since_the_first_progress() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    send(&mut state, progress(1), &ctx);
    assert_eq!(
        state.sync_minutes_left(now()),
        None,
        "no time has passed yet"
    );

    let later = now() + Duration::from_secs(60);
    let mut later_ctx = ctx_of(&fake);
    later_ctx.now = later;
    send(&mut state, progress(412), &later_ctx);
    assert_eq!(state.sync_minutes_left(later), Some(6));
    assert_eq!(
        state.sync_minutes_left(now() + Duration::from_secs(120)),
        Some(12),
        "the same count after twice the time is a slower rate"
    );

    send(&mut state, progress(2_876), &later_ctx);
    assert_eq!(
        state.sync_minutes_left(later),
        None,
        "a finished read has no estimate"
    );
}

#[test]
fn the_head_line_counts_the_folder_the_account_and_the_new_mails() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    let palette = ThemePreset::Cosmic.palette();
    let keys = MailKeys::defaults_for(true);
    let keymap = Keymap::default();
    let view_ctx = ViewCtx {
        lang: Language::German,
        palette: &palette,
        window: Size::new(1740.0, 1130.0),
        list_width: 869.5,
        other_width: 869.5,
        keys: &keys,
        keymap: &keymap,
        now: now(),
        since: since(),
        disk_warning: None,
        space_key: "",
        home: std::path::Path::new("/Users/marc"),
        plan_sources: &[],
        targets: &[],
        panel_active: true,
        explanation_hidden: false,
    };
    assert_eq!(sync_head_text(&state, view_ctx), None);

    send(&mut state, progress(412), &ctx);
    let unread = state.mailbox_of(PRIVAT, INBOX).unwrap().unread;
    let expected = format!("412 Mails geladen \u{b7} {unread} neu");
    assert_eq!(sync_head_text(&state, view_ctx), Some(expected));
}

#[test]
fn the_list_shows_the_mails_of_a_first_read_as_they_arrive() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    let before = state.generation;

    send(&mut state, progress(25), &ctx);
    assert!(
        state.is_loading(),
        "the stored mails are read into the list"
    );
    assert_eq!(state.generation, before + 1);

    send(&mut state, progress(50), &ctx);
    assert_eq!(
        state.generation,
        before + 1,
        "a reload still running is not replaced"
    );

    let job = list_job(&state);
    answer(&mut state, job, &fake, &ctx);
    assert!(!state.is_loading());

    let other_folder = Message::Event(MailEvent::Progress(SyncProgress {
        account: PRIVAT.to_owned(),
        folder: INVOICES.to_owned(),
        done: 25,
        of: 300,
    }));
    send(&mut state, other_folder, &ctx);
    assert!(
        !state.is_loading(),
        "a folder the tab does not show leaves the list alone"
    );
}

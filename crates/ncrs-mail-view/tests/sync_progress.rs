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
use ncrs_i18n::Language;
use ncrs_mail_view::{sync_head_text, MailEvent, MailKeys, Message, Scope, SyncProgress, ViewCtx};
use ncrs_ui_kit::palette::ThemePreset;

use common::{ctx_of, now, send, since, tab_on, Fake, INBOX, PRIVAT};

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
    let view_ctx = ViewCtx {
        lang: Language::German,
        palette: &palette,
        window: Size::new(1740.0, 1130.0),
        keys: &keys,
        now: now(),
        since: since(),
        disk_warning: None,
        space_key: "",
        home: std::path::Path::new("/Users/marc"),
        plan_sources: &[],
        panel_active: true,
    };
    assert_eq!(sync_head_text(&state, view_ctx), None);

    send(&mut state, progress(412), &ctx);
    let inbox = state.mailbox_of(PRIVAT, INBOX).unwrap();
    let folders = state
        .mailboxes()
        .iter()
        .filter(|mailbox| mailbox.account == PRIVAT)
        .count();
    let expected = format!(
        "412 Mails aus {folders} Ordnern geladen, davon {} im {} \u{b7} {} neu",
        ncrs_ui_kit::format::grouped(inbox.total as u64, Language::German),
        inbox.folder_label,
        inbox.unread
    );
    assert_eq!(sync_head_text(&state, view_ctx), Some(expected));
}

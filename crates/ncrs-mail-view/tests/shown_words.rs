//! What the tab says in words: the empty list and the delete question.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod common;

use std::sync::Arc;

use iced::{Element, Size};
use iced_test::Simulator;
use ncrs_config::keymap::Keymap;
use ncrs_i18n::{Language, Msg};
use ncrs_mail_view::{overlay, view, MailKeys, Message, Scope, SourceError, State, ViewCtx};
use ncrs_ui_kit::page::keys::PageKey;
use ncrs_ui_kit::page::list_page::PageMessage;
use ncrs_ui_kit::palette::ThemePreset;

use common::{key, now, send, since, tab_on, Fake, INBOX, PRIVAT};

/// Whether the tab or what lies over it shows exactly `words`.
fn shows(
    state: &State,
    render: for<'a> fn(&'a State, ViewCtx<'a>) -> Option<Element<'a, Message>>,
    words: &str,
) -> bool {
    let palette = ThemePreset::Cosmic.palette();
    let keys = MailKeys::defaults_for(true);
    let keymap = Keymap::default();
    let window = Size::new(1740.0, 1130.0);
    let ctx = ViewCtx {
        lang: Language::German,
        palette: &palette,
        window,
        list_width: window.width / 2.0,
        other_width: window.width / 2.0,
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
    let shown = render(state, ctx).expect("there is something to show");
    let mut screen = Simulator::with_size(iced::Settings::default(), window, shown);
    screen.find(words).is_ok()
}

fn privat_inbox() -> Scope {
    Scope::Folder {
        account: PRIVAT.to_owned(),
        folder: INBOX.to_owned(),
    }
}

fn page<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Option<Element<'a, Message>> {
    Some(view(state, ctx))
}

#[test]
fn a_filter_without_a_match_says_so_also_after_a_list_that_failed() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    let generation = state.generation;
    send(
        &mut state,
        Message::Listed {
            generation,
            result: Err(SourceError::NotFound),
        },
        &ctx,
    );
    let typed = "no mail says this".to_owned();
    send(&mut state, Message::Page(PageMessage::Typed(typed)), &ctx);

    let words = Language::German
        .text(Msg::MailViewEmptyFilter)
        .replace("{filter}", "no mail says this");
    assert!(shows(&state, page, &words));
    assert!(!shows(
        &state,
        page,
        Language::German.text(Msg::MailViewRetry)
    ));
}

#[test]
fn the_delete_question_says_that_the_filter_hides_the_one_mail() {
    let fake = Arc::new(Fake::crowded());
    let (mut state, ctx) = tab_on(privat_inbox(), &fake);
    key(&mut state, PageKey::Space, &ctx);
    let typed = "hetzner".to_owned();
    send(&mut state, Message::Page(PageMessage::Typed(typed)), &ctx);
    send(&mut state, Message::Delete, &ctx);
    let ask = state.confirm().unwrap();
    assert_eq!((ask.mails.len(), ask.hidden), (1, 1));

    let body = Language::German
        .text(Msg::MailViewDeleteBody)
        .replace("{subject}", &ask.subject)
        .replace("{account}", &ask.account_label);
    let hidden = Language::German.text(Msg::MailViewDeleteOneHidden);
    assert!(shows(&state, overlay, &format!("{body} {hidden}")));
}

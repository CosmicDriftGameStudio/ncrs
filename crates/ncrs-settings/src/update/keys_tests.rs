//! The keys of the settings from the press to the state, the way the app sends them.

use std::path::Path;

use ncrs_config::config::{Filing, MailKind};
use ncrs_config::SettingsFeature;
use ncrs_i18n::Language;
use ncrs_ui_kit::confirm::ConfirmFocus;
use ncrs_ui_kit::page::keys::{KeyMode, PageKey};
use ncrs_ui_kit::page::test_support::Rig;
use ncrs_ui_kit::palette::{ColorRole, Palette, ThemePreset};
use ncrs_ui_kit::setting_rows::RowKey;

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};

use super::panes_tests::World;
use crate::accounts::{saved_accounts, AccountCard};
use crate::action::Action;
use crate::facts::{DocumentsFacts, FavouritesFacts, ModelKind, ReposScanFacts};
use crate::focus::{step, Area, Focus, FocusKey, Shown};
use crate::keys::settings_page_key;
use crate::look::{LookEdit, LookSection};
use crate::message::{Message, SettingChange, SettingsMessage};
use crate::question::Asking;
use crate::settings::view::{focus_facts, view, SettingsView};
use crate::settings::{FolderLeave, SettingsState, SEARCH_FIELD_ID};

type SettingsRig = Rig<World, (), Message, Action>;

const MAILBOX: &str = "privat@firma.example";
const TWO_COLORS_AND_A_MAILBOX: &str = "[theme]\ntext = \"#ffffff\"\nerror = \"#ff0000\"\n\n\
     [[mail.account]]\nid = \"privat@firma.example\"\naddress = \"privat@firma.example\"\n\
     kind = \"gmail\"\n";

fn rig(source: &str) -> SettingsRig {
    Rig {
        state: World::of(source),
        ctx: (),
        key: |world, _ctx, key, held| {
            settings_page_key(page(world).key_mode(), key, held).map(Message::Settings)
        },
        update: |world, message, _ctx| pressed(world, message),
        answers: |_| None,
    }
}

/// A key goes to the open question, else it is a step through the page.
fn pressed(world: &mut World, message: Message) -> Vec<Action> {
    let key = match message {
        Message::Settings(SettingsMessage::FocusKey(key))
            if page(world).key_mode() != KeyMode::Question =>
        {
            key
        }
        other => return world.send_message(other),
    };
    let (shown, rows) = facts(world);
    let sent = match step(page(world).focus, key, &shown, &rows) {
        Some(step) => vec![
            step.split.map(SettingsMessage::Split),
            step.select.map(SettingsMessage::Select),
            step.clear_search.then_some(SettingsMessage::ClearSearch),
            Some(SettingsMessage::SetFocus(step.focus)),
            step.press,
        ],
        None if key == FocusKey::Page(PageKey::Escape) => vec![Some(SettingsMessage::Close)],
        None => Vec::new(),
    };
    sent.into_iter()
        .flatten()
        .flat_map(|sent_on| world.send_message(Message::Settings(sent_on)))
        .collect()
}

fn page(world: &World) -> &SettingsState {
    world.settings.page.as_ref().expect("the settings are open")
}

fn facts(world: &World) -> (Shown, Vec<RowKey<SettingsMessage>>) {
    drawn(world, focus_facts)
}

fn drawn<T>(world: &World, take: impl FnOnce(&SettingsView<'_>) -> T) -> T {
    let filing = Filing::default();
    let palette = Palette::default();
    take(&SettingsView {
        state: page(world),
        preset: ThemePreset::DEFAULT,
        vscode_theme: None,
        filing: &filing,
        servers: &[],
        protection: None,
        home: Path::new("/home"),
        keys_changed: 0,
        updates_listed: true,
        entitlement: ncrs_store::Entitlement::Unrestricted,
        full_price: None,
        facts: DocumentsFacts::default(),
        favourites: FavouritesFacts::default(),
        repos_scan: ReposScanFacts::default(),
        lang: Language::English,
        palette: &palette,
        window_width: 1740.0,
        nav_width: None,
    })
}

fn send(rig: &mut SettingsRig, message: SettingsMessage) {
    rig.send(Message::Settings(message));
}

fn type_in_search(rig: &mut SettingsRig, text: &str) {
    send(rig, SettingsMessage::SearchChanged(text.to_owned()));
}

fn focus(rig: &SettingsRig) -> Focus {
    page(&rig.state).focus
}

/// Where "end pageup home" leads in a list of `count`: a page is ten rows.
fn ends_of(count: usize) -> [(&'static str, usize); 3] {
    let last = count - 1;
    [
        ("end", last),
        ("pageup", last.saturating_sub(10)),
        ("home", 0),
    ]
}

#[tokio::test]
async fn end_page_up_and_home_go_through_the_pages_the_rows_and_an_open_list() {
    let mut rig = rig("");
    let pages = facts(&rig.state).0.listed;
    for (key, at) in ends_of(pages.len()) {
        rig.press(key);
        assert_eq!(page(&rig.state).feature, pages[at], "{key} in the pages");
    }

    send(&mut rig, SettingsMessage::Select(SettingsFeature::Look));
    let rows = facts(&rig.state).1;
    send(&mut rig, SettingsMessage::SetFocus(Focus::in_rows(0)));
    for (key, row) in ends_of(rows.len()) {
        rig.press(key);
        assert_eq!(focus(&rig), Focus::in_rows(row), "{key} in the rows");
    }

    let (row, choices) = rows
        .iter()
        .enumerate()
        .find_map(|(row, key)| match key {
            RowKey::Dropdown { labels, .. } if labels.len() > 1 => Some((row, labels.len())),
            _ => None,
        })
        .unwrap();
    send(&mut rig, SettingsMessage::SetFocus(Focus::in_rows(row)));
    rig.press("enter");
    for (key, choice) in ends_of(choices) {
        rig.press(key);
        assert_eq!(focus(&rig).open, Some(choice), "{key} in the open list");
    }
}

#[test]
fn the_arrows_move_the_pages_found_while_the_search_keeps_the_keys() {
    let mut rig = rig("");
    rig.press("/");
    assert_eq!(focus(&rig), Focus::SEARCH);
    type_in_search(&mut rig, "e");
    let found = facts(&rig.state).0;
    let at = found
        .listed
        .iter()
        .position(|&page| Some(page) == found.current)
        .unwrap();
    rig.press("down");
    let next = found.listed[at + 1];
    assert_eq!(
        (page(&rig.state).feature, focus(&rig)),
        (next, Focus::SEARCH)
    );
    assert!(rig.press("enter").is_empty(), "Enter presses no row");
    assert_eq!(
        (page(&rig.state).feature, focus(&rig)),
        (next, Focus::default())
    );
    assert!(rig.state.settings.failure.is_none(), "nothing is written");
}

const FAR_SERVER: &str = "[modules.filing.ai]\nenabled = true\nprovider = \"http\"\n\
                          endpoint = \"https://ai.example.com/v1\"\nmodel = \"m\"\n";

/// The AI page of a far server with the keyboard on the row `wanted` names.
fn on_ai_row(config: &str, wanted: impl Fn(&SettingsMessage) -> bool) -> (SettingsRig, Focus) {
    let mut rig = rig(config);
    send(&mut rig, SettingsMessage::Select(SettingsFeature::Ai));
    let row = facts(&rig.state)
        .1
        .iter()
        .position(|key| matches!(key, RowKey::Buttons(all) if all.first().is_some_and(&wanted)))
        .unwrap();
    send(&mut rig, SettingsMessage::SetFocus(Focus::in_rows(row)));
    (rig, Focus::in_rows(row))
}

#[tokio::test]
async fn enter_twice_on_test_gives_takes_and_saves_nothing() {
    let agreed = format!("{FAR_SERVER}consented_mail = [\"https://ai.example.com\"]\n");
    let is_test = |message: &SettingsMessage| matches!(message, SettingsMessage::TestAiServer);
    let (mut rig, on_test) = on_ai_row(&agreed, is_test);

    rig.press("enter");
    let first_of_row = match &facts(&rig.state).1[on_test.row] {
        RowKey::Buttons(all) => all.first().is_some_and(is_test),
        _ => false,
    };
    assert!(first_of_row, "the button stays while the server is asked");

    rig.press("enter");
    assert_eq!(focus(&rig), on_test);
    assert!(rig.state.settings.failure.is_none(), "nothing is written");
}

#[test]
fn enter_on_withdraw_all_with_nothing_given_stays_and_writes_nothing() {
    let (mut rig, on_withdraw) = on_ai_row(FAR_SERVER, |message| {
        matches!(message, SettingsMessage::WithdrawAllAiConsent)
    });

    rig.press("enter enter");

    assert_eq!(focus(&rig), on_withdraw);
    assert!(rig.state.settings.failure.is_none(), "nothing is written");
}

#[test]
fn escape_leaves_the_search_then_clears_it_then_closes_the_tab() {
    let mut rig = rig("");
    rig.press("/");
    type_in_search(&mut rig, "e");
    rig.press("down");
    let found = page(&rig.state).feature;

    rig.press("esc");
    assert_eq!(
        (page(&rig.state).query.as_str(), focus(&rig)),
        ("e", Focus::default())
    );
    rig.press("esc");
    assert_eq!(
        (page(&rig.state).query.as_str(), page(&rig.state).feature),
        ("", found)
    );
    rig.press("esc");
    assert!(rig.state.settings.page.is_none());
}

#[test]
fn escape_clears_a_search_without_a_hit_and_keeps_the_tab_open() {
    let mut rig = rig("");
    let before = page(&rig.state).feature;
    rig.press("/");
    type_in_search(&mut rig, "zzzzzz");
    assert_eq!(facts(&rig.state).0.current, None);
    rig.press("esc");
    let state = page(&rig.state);
    assert_eq!((state.query.as_str(), state.feature), ("", before));
}

fn every_question() -> [Asking; 4] {
    [
        Asking::RemoveModel {
            kind: ModelKind::Ocr,
            folder: None,
        },
        Asking::RemoveAccount(MAILBOX.to_owned()),
        Asking::LeaveFolders(FolderLeave {
            account: MAILBOX.to_owned(),
            keep: vec!["Inbox".to_owned()],
            leaving: vec!["Spam".to_owned()],
            mails: 3,
        }),
        Asking::ResetColors,
    ]
}

/// A world on the third row with `asking` open over it.
fn asked(asking: &Asking) -> SettingsRig {
    let mut rig = rig(TWO_COLORS_AND_A_MAILBOX);
    let state = rig.state.settings.page.as_mut().unwrap();
    state.focus = Focus::in_rows(2);
    state.ask(asking.clone());
    rig
}

#[test]
fn only_the_red_button_does_what_a_question_asks_about() {
    for asking in every_question() {
        for (keys, confirms) in [
            ("enter", false),
            ("tab enter", true),
            ("right left enter", false),
            ("space esc", false),
        ] {
            let mut rig = asked(&asking);
            rig.press(keys);
            // Without a config file a write ends in a failure, the files of a model go in a job.
            let done = rig.state.settings.failure.is_some() || rig.state.started > 0;
            assert_eq!(done, confirms, "{asking:?} after {keys}");
            assert!(page(&rig.state).question.is_none(), "{asking:?} stays");
            assert_eq!(focus(&rig), Focus::in_rows(2), "{asking:?} after {keys}");
        }
    }
}

#[test]
fn written_mailboxes_close_only_a_question_about_a_mailbox_that_is_gone() {
    for asking in every_question() {
        let mut rig = asked(&asking);
        let state = rig.state.settings.page.as_mut().unwrap();
        let config = state.file.as_ref().unwrap().clone();
        let with_it = saved_accounts(state);
        assert_eq!(with_it.len(), 1);
        state.written(&SettingChange::MailAccounts(with_it), &config);
        assert!(state.question.is_some(), "{asking:?} vanished");

        state.written(&SettingChange::MailAccounts(Vec::new()), &config);
        let is_about_it = matches!(asking, Asking::RemoveAccount(_) | Asking::LeaveFolders(_));
        assert_eq!(state.question.is_none(), is_about_it, "{asking:?}");
    }
}

#[test]
fn a_question_keeps_the_keys_and_starts_on_cancel_every_time() {
    for asking in every_question() {
        let mut rig = asked(&asking);
        let down = Key::Named(Named::ArrowDown);
        let mode = page(&rig.state).key_mode();
        assert!(settings_page_key(mode, &down, Modifiers::empty()).is_none());
        rig.press("space tab");
        let button =
            |now: &SettingsRig| page(&now.state).question.as_ref().unwrap().buttons.focus();
        assert_eq!(button(&rig), ConfirmFocus::Confirm);
        rig.press("esc");
        rig.state
            .settings
            .page
            .as_mut()
            .unwrap()
            .ask(asking.clone());
        assert_eq!(button(&rig), ConfirmFocus::Cancel);
    }
}

#[test]
fn tab_walks_the_list_the_handle_and_the_rows_and_skips_a_page_without_rows() {
    let mut rig = rig("");
    let walk = |walked: &mut SettingsRig, key: &str| {
        walked.press(key);
        focus(walked).area
    };
    send(&mut rig, SettingsMessage::SetFocus(Focus::default()));
    let there = [(); 3].map(|()| walk(&mut rig, "tab"));
    assert_eq!(there, [Area::Bar, Area::Rows, Area::Pages]);
    let back = [(); 3].map(|()| walk(&mut rig, "shift+tab"));
    assert_eq!(back, [Area::Rows, Area::Bar, Area::Pages]);

    type_in_search(&mut rig, "zzzzzz");
    rig.press("enter");
    let without_rows = [(); 2].map(|()| walk(&mut rig, "tab"));
    assert_eq!(without_rows, [Area::Bar, Area::Pages]);
}

#[test]
fn the_open_mailbox_dialog_keeps_its_keys_to_itself() {
    let mut rig = rig("");
    let state = rig.state.settings.page.as_mut().unwrap();
    state.account = Some(AccountCard::new(MailKind::Gmail));
    let mode = state.key_mode();
    assert_eq!(mode, KeyMode::Text);
    for key in [Named::ArrowDown, Named::Enter] {
        let pressed = settings_page_key(mode, &Key::Named(key), Modifiers::empty());
        assert!(pressed.is_none(), "{key:?}");
    }
}

#[test]
fn a_key_the_open_picker_does_not_know_keeps_the_tone() {
    let mut rig = rig("");
    for edit in [
        LookEdit::Toggle(LookSection::Colors, true),
        LookEdit::OpenPicker(ColorRole::Text),
    ] {
        send(&mut rig, SettingsMessage::Look(edit));
    }
    let tones = facts(&rig.state)
        .1
        .iter()
        .position(|row| matches!(row, RowKey::Tones { .. }))
        .unwrap();
    let on_a_tone = Focus {
        button: 1,
        ..Focus::in_rows(tones)
    };
    send(&mut rig, SettingsMessage::SetFocus(on_a_tone));
    rig.press("end");
    assert_eq!(focus(&rig), on_a_tone);
}

#[test]
fn a_click_into_the_search_is_as_good_as_its_key() {
    let after = |open: fn(&mut SettingsRig)| {
        let mut rig = rig("");
        send(&mut rig, SettingsMessage::SetFocus(Focus::in_rows(1)));
        open(&mut rig);
        let mut seen = vec![(page(&rig.state).key_mode(), page(&rig.state).focus)];
        for keys in ["down", "esc", "down"] {
            assert!(rig.press(keys).is_empty());
            seen.push((page(&rig.state).key_mode(), page(&rig.state).focus));
        }
        (seen, page(&rig.state).feature)
    };
    let by_click = after(|rig| {
        let sent: Vec<_> = drawn(&rig.state, |shown| {
            let size = iced::Size::new(1740.0, 1000.0);
            let mut screen =
                iced_test::Simulator::with_size(iced::Settings::default(), size, view(shown));
            screen
                .click(iced::widget::Id::new(SEARCH_FIELD_ID))
                .unwrap();
            screen.into_messages().collect()
        });
        for message in sent {
            send(rig, message);
        }
    });
    assert_eq!(by_click.0[0], (KeyMode::Field, Focus::SEARCH));
    assert_eq!(
        by_click,
        after(|rig| {
            rig.press("cmd+f");
        })
    );
}

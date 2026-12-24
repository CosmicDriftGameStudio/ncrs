use std::fs;

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::Size;
use ncrs_i18n::Language;
use ncrs_ui_kit::page::keys::Step;
use ncrs_ui_kit::page::test_support::Rig;

use crate::load::{load, Loaded};
use crate::{open, update, viewer_key, Action, Ctx, Message, Mode, State, MAX_BYTES};

const CTX: Ctx = Ctx {
    lang: Language::English,
    window_size: Size::new(1000.0, 800.0),
};

fn opened(dir: &tempfile::TempDir, name: &str, text: &str) -> State {
    let path = dir.path().join(name);
    fs::write(&path, text).unwrap();
    let mut state = State {
        requested: Some(path.clone()),
        ..State::default()
    };
    let _ = update(&mut state, Message::Loaded(Box::new(load(path))), &CTX);
    state
}

fn action(state: &mut State, message: Message) -> Option<Action> {
    update(state, message, &CTX).1
}

fn pressed(state: State) -> Rig<State, Ctx, Message, Action> {
    Rig {
        state,
        ctx: CTX,
        key: |state, _ctx, key, held| viewer_key(key, held, state.shows_markdown()),
        update: |state, message, ctx| update(state, message, ctx).1.into_iter().collect(),
        answers: |_| None,
    }
}

#[test]
fn markdown_opens_rendered_and_toggles_to_source() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = opened(&dir, "README.md", "# Title\n\nSome **text**.\n");
    assert_eq!(state.mode, Mode::Rendered);
    assert!(!state.doc.as_ref().unwrap().items.is_empty());
    action(&mut state, Message::ToggleMode);
    assert_eq!(state.mode, Mode::Source);
    action(&mut state, Message::ToggleMode);
    assert_eq!(state.mode, Mode::Rendered);
}

#[test]
fn other_text_is_source_only() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = opened(&dir, "notes.txt", "plain");
    assert_eq!(state.mode, Mode::Source);
    action(&mut state, Message::ToggleMode);
    assert_eq!(state.mode, Mode::Source);
}

#[test]
fn a_file_that_is_not_utf8_is_shown_lossy() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("latin.txt");
    fs::write(&path, [b'a', 0xE9, b'b']).unwrap();
    let Loaded::Doc(doc) = load(path) else {
        panic!("not loaded");
    };
    assert_eq!(doc.text, "a\u{FFFD}b");
}

#[test]
fn a_file_over_the_cap_asks_for_the_system_instead() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big.md");
    fs::write(&path, vec![b'x'; MAX_BYTES as usize + 1]).unwrap();
    let mut state = State {
        requested: Some(path.clone()),
        ..State::default()
    };
    let (_, action) = update(
        &mut state,
        Message::Loaded(Box::new(load(path.clone()))),
        &CTX,
    );
    assert!(!state.is_open());
    let Some(Action::OpenSystemInstead {
        path: asked,
        notice,
    }) = action
    else {
        panic!("no action: {action:?}");
    };
    assert_eq!(asked, path);
    assert!(notice.contains("big.md"), "{notice}");
}

#[test]
fn a_missing_file_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("gone.md");
    let mut state = State {
        requested: Some(missing.clone()),
        ..State::default()
    };
    let loaded = load(missing);
    let (_, action) = update(&mut state, Message::Loaded(Box::new(loaded)), &CTX);
    assert!(matches!(action, Some(Action::Error(_))), "{action:?}");
    assert!(!state.is_open());
}

#[tokio::test]
async fn links_go_to_the_right_place() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = opened(&dir, "README.md", "x");
    let click =
        |viewer: &mut State, target: &str| action(viewer, Message::LinkClicked(target.to_owned()));
    assert_eq!(
        click(&mut state, "https://example.org"),
        Some(Action::OpenUrl("https://example.org".into()))
    );
    assert_eq!(click(&mut state, "#top"), None);
    assert_eq!(
        click(&mut state, "scan.pdf"),
        Some(Action::Reveal(dir.path().join("scan.pdf")))
    );
    // A Markdown link loads in the same tab: no action, the answer comes as a message.
    assert_eq!(click(&mut state, "other.md"), None);
}

#[test]
fn escape_closes_the_tab_and_asks_the_app_to_leave() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = opened(&dir, "README.md", "x");
    let message = viewer_key(&Key::Named(Named::Escape), Modifiers::empty(), true).unwrap();
    assert_eq!(action(&mut state, message), Some(Action::Close));
    assert!(!state.is_open());
}

#[test]
fn tab_toggles_only_for_markdown() {
    let tab = Key::Named(Named::Tab);
    assert!(matches!(
        viewer_key(&tab, Modifiers::empty(), true),
        Some(Message::ToggleMode)
    ));
    assert!(viewer_key(&tab, Modifiers::empty(), false).is_none());
    assert_eq!(
        viewer_key(&tab, Modifiers::SHIFT, true),
        Some(Message::ToggleMode)
    );
    assert!(viewer_key(&tab, Modifiers::SHIFT, false).is_none());
}

#[test]
fn external_and_edit_name_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = opened(&dir, "README.md", "x");
    let path = dir.path().join("README.md");
    assert_eq!(
        action(&mut state, Message::OpenExternal),
        Some(Action::OpenExternal(path.clone()))
    );
    assert_eq!(action(&mut state, Message::Edit), Some(Action::Edit(path)));
}

#[test]
fn a_read_that_answers_after_a_newer_request_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("first.md");
    let second = dir.path().join("second.md");
    fs::write(&first, "first").unwrap();
    fs::write(&second, "second").unwrap();
    let mut state = State {
        requested: Some(second.clone()),
        ..State::default()
    };
    let _ = update(&mut state, Message::Loaded(Box::new(load(second))), &CTX);
    let _ = update(&mut state, Message::Loaded(Box::new(load(first))), &CTX);
    assert_eq!(state.title(), Some("second.md"));
}

#[test]
fn something_that_is_not_a_file_is_not_read() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = State {
        requested: Some(dir.path().to_path_buf()),
        ..State::default()
    };
    let loaded = load(dir.path().to_path_buf());
    assert!(matches!(loaded, Loaded::NotRegular { .. }), "{loaded:?}");
    let (_, action) = update(&mut state, Message::Loaded(Box::new(loaded)), &CTX);
    assert!(matches!(action, Some(Action::Error(_))), "{action:?}");
    assert!(!state.is_open());
}

#[test]
fn a_read_that_answers_after_the_tab_was_closed_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = opened(&dir, "late.md", "late");
    let path = dir.path().join("late.md");
    state.close();
    let _ = update(&mut state, Message::Loaded(Box::new(load(path))), &CTX);
    assert!(!state.is_open());
}

#[test]
fn every_key_of_the_viewer_does_its_work() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("README.md");
    let mut rig = pressed(opened(&dir, "README.md", "x"));
    assert_eq!(rig.press("up down pageup pagedown home end"), []);
    rig.press("tab");
    assert_eq!(rig.state.mode, Mode::Source);
    rig.press("shift+tab");
    assert_eq!(rig.state.mode, Mode::Rendered);
    assert_eq!(rig.press("f4"), [Action::Edit(path)]);
    assert_eq!(rig.press("esc"), [Action::Close]);
    assert!(!rig.state.is_open());
}

#[test]
fn every_scroll_key_is_its_own_step() {
    for (named, step) in [
        (Named::ArrowUp, Step::Up),
        (Named::ArrowDown, Step::Down),
        (Named::PageUp, Step::PageUp),
        (Named::PageDown, Step::PageDown),
        (Named::Home, Step::First),
        (Named::End, Step::Last),
    ] {
        assert_eq!(
            viewer_key(&Key::Named(named), Modifiers::empty(), false),
            Some(Message::Scroll(step)),
            "{named:?}"
        );
    }
}

#[test]
fn keys_that_act_on_nothing_here_are_left_to_the_app() {
    for named in [Named::F8, Named::Space, Named::Enter, Named::ArrowLeft] {
        assert_eq!(
            viewer_key(&Key::Named(named), Modifiers::empty(), true),
            None,
            "{named:?}"
        );
    }
}

#[tokio::test]
async fn a_link_that_leads_nowhere_says_so_until_the_next_key() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("gone.md");
    let mut rig = pressed(opened(&dir, "README.md", "the text"));
    assert_eq!(rig.send(Message::LinkClicked("gone.md".to_owned())), []);
    let answer = Message::Loaded(Box::new(load(missing)));
    assert_eq!(rig.send(answer), []);
    let failure = rig.state.failure.as_deref().unwrap();
    assert!(failure.contains("gone.md"), "{failure}");
    assert_eq!(rig.state.title(), Some("README.md"));

    let stale = load(dir.path().join("README.md"));
    rig.send(Message::Loaded(Box::new(stale)));
    assert!(rig.state.failure.is_some(), "a stale answer clears nothing");

    rig.press("down");
    assert_eq!(rig.state.failure, None);
    assert_eq!(rig.state.title(), Some("README.md"));
}

#[tokio::test]
async fn a_file_opened_from_the_panels_fails_there_with_a_document_still_open() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("gone.md");
    let mut state = opened(&dir, "README.md", "x");
    let _ = action(&mut state, Message::LinkClicked("other.md".to_owned()));
    let _ = open(&mut state, missing.clone());
    let asked = action(&mut state, Message::Loaded(Box::new(load(missing))));
    assert!(matches!(asked, Some(Action::Error(_))), "{asked:?}");
    assert_eq!(state.failure, None);
    assert_eq!(state.title(), Some("README.md"));
}

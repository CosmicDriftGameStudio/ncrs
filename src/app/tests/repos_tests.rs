//! The keys of the Repositories tab, from the key press to the shown tab.

use ncrs_repos::{Done, Message as ReposMessage};
use ncrs_ui_kit::page::keys::KeyMode;
use ncrs_ui_kit::page::list_page::PageMessage;

use crate::app::*;

/// The tab with one repository, opened as the menu entry does it.
fn opened(root: &Path) -> App {
    std::fs::create_dir(root.join(".git")).unwrap();
    let mut app = App::with_fixed_panels();
    drop(app.update(Message::OpenRepos));
    drop(app.update(Message::Repos(ReposMessage::Done(Done::Learn(
        root.to_path_buf(),
    )))));
    app
}

fn press(app: &mut App, key: Key, modifiers: Modifiers) {
    let pressed = route_key(&app.prompt_key_state(), key, modifiers);
    drop(app.update(pressed.unwrap()));
}

/// Escape comes through `InputState`, not the key routing; a text field captures it.
fn escape(app: &mut App) {
    app.publish_key_state();
    let pressed = iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
        key: Key::Named(Named::Escape),
        modified_key: Key::Named(Named::Escape),
        physical_key: iced::keyboard::key::Physical::Code(iced::keyboard::key::Code::Escape),
        location: iced::keyboard::Location::Standard,
        modifiers: Modifiers::empty(),
        text: None,
        repeat: false,
    });
    let status = if shown(app).takes_text() {
        event::Status::Captured
    } else {
        event::Status::Ignored
    };
    let message = app.input.lock().handle(&pressed, status);
    drop(app.update(message.expect("escape does nothing")));
}

fn shown(app: &App) -> &ncrs_repos::State {
    app.repos.as_ref().unwrap()
}

fn menu_cursor(app: &App) -> usize {
    shown(app).page.menu().unwrap().cursor()
}

#[tokio::test]
async fn enter_shows_the_git_tab_of_the_repository_under_the_cursor() {
    let root = tempfile::tempdir().unwrap();
    let mut app = opened(root.path());
    press(&mut app, Key::Named(Named::Enter), Modifiers::empty());
    assert!(matches!(app.shown_tab, ShownTab::Git(_)));
}

#[tokio::test]
async fn a_worktree_deleted_in_the_git_tab_leaves_the_list_of_the_closed_tab() {
    let config = tempfile::tempdir().unwrap();
    let mut app = App::with_fixed_panels();
    app.config_path = Some(config.path().join("config.toml"));
    let file = app.repos_file().unwrap();
    let folder = config.path().join("feature-wt");
    ncrs_repos::Store::learn_in(&file, folder.clone());
    assert!(ncrs_repos::Store::read(&file).unwrap().contains(&folder));
    drop(app.worktree_removed(folder.clone()));
    assert!(!ncrs_repos::Store::read(&file).unwrap().contains(&folder));
}

#[tokio::test]
async fn a_worktree_deleted_by_a_space_tab_leaves_the_list_whatever_became_of_the_tab() {
    for opened_again in [false, true] {
        worktrees_deleted_in_the_space_tab(opened_again);
    }
}

fn worktrees_deleted_in_the_space_tab(opened_again: bool) {
    let config = tempfile::tempdir().unwrap();
    let mut app = App::with_fixed_panels();
    app.config_path = Some(config.path().join("config.toml"));
    let file = app.repos_file().unwrap();
    let [gone, kept] = ["feature-wt", "other-wt"].map(|name| config.path().join(name));
    ncrs_repos::Store::learn_in(&file, gone.clone());
    ncrs_repos::Store::learn_in(&file, kept.clone());
    let row = |path: &std::path::Path, outcome| ncrs_space::LogRow {
        path: path.to_path_buf(),
        size: 1,
        outcome,
        last_used: None,
        use_checked: true,
        at: std::time::SystemTime::UNIX_EPOCH,
    };
    let log = ncrs_space::RunLog {
        started: std::time::SystemTime::UNIX_EPOCH,
        finished: std::time::SystemTime::UNIX_EPOCH,
        branch_kept: Vec::new(),
        rows: vec![
            row(&gone, Ok(1)),
            row(&kept, Err(ncrs_space::Skip::Changed)),
            row(&config.path().join("cache"), Ok(1)),
        ],
    };
    if opened_again {
        drop(app.update(Message::OpenSpace));
    }
    assert_eq!(app.space.is_some(), opened_again);
    drop(app.update_space(ncrs_space_view::Message::Done(
        ncrs_space_view::Done::RunFinished(ncrs_space_view::Finished {
            run: 1,
            log: std::sync::Arc::new(log),
            free_after: None,
            log_error: None,
        }),
    )));
    let store = ncrs_repos::Store::read(&file).unwrap();
    assert!(!store.contains(&gone));
    assert!(store.contains(&kept));
    if opened_again {
        assert_eq!(app.shown_tab, ShownTab::Space, "no other tab comes up");
    }
}

#[tokio::test]
async fn the_search_of_the_settings_does_not_stop_the_one_of_the_opened_tab() {
    let mut app = App::with_fixed_panels();
    app.repos_settings.sources = vec![app.home.join("code")];
    drop(app.scan_repos());
    let scan_ended = ReposMessage::Done(Done::Scanned(Box::default()));
    drop(app.update_repos(scan_ended));
    assert!(shown(&app).is_scanning());
}

#[tokio::test]
async fn the_menu_of_a_row_opens_and_runs_from_the_keyboard() {
    let root = tempfile::tempdir().unwrap();
    let mut app = opened(root.path());
    if cfg!(target_os = "macos") {
        press(&mut app, Key::Named(Named::Enter), Modifiers::CTRL);
        assert!(shown(&app).menu_open());
        escape(&mut app);
        assert!(!shown(&app).menu_open());
    }
    press(&mut app, Key::Named(Named::F10), Modifiers::SHIFT);
    assert_eq!(shown(&app).cursor().as_deref(), Some(root.path()));
    assert_eq!(menu_cursor(&app), 0);
    // The App Store build greys out the writing entries, so ↓ may skip some.
    press(&mut app, Key::Named(Named::ArrowDown), Modifiers::empty());
    assert_ne!(menu_cursor(&app), 0);
    press(&mut app, Key::Named(Named::ArrowUp), Modifiers::empty());
    assert_eq!(menu_cursor(&app), 0);
    press(&mut app, Key::Named(Named::Enter), Modifiers::empty());
    assert!(!shown(&app).menu_open());
    assert!(matches!(app.shown_tab, ShownTab::Git(_)));
}

#[tokio::test]
async fn a_tap_of_option_opens_the_menu_of_the_row_as_in_the_panels() {
    let root = tempfile::tempdir().unwrap();
    let mut app = opened(root.path());
    let tap = |target: &mut App| {
        target.publish_key_state();
        let mut input = target.input.lock();
        let modifiers = |held| iced::Event::Keyboard(iced::keyboard::Event::ModifiersChanged(held));
        assert_eq!(
            input.handle(&modifiers(Modifiers::ALT), event::Status::Ignored),
            None
        );
        input.handle(&modifiers(Modifiers::empty()), event::Status::Ignored)
    };
    let tapped = tap(&mut app).expect("the tap opens nothing");
    drop(app.update(tapped));
    assert!(shown(&app).menu_open());
    let again = tap(&mut app).expect("the second tap does nothing");
    drop(app.update(again));
    assert!(!shown(&app).menu_open(), "a second tap shuts it");
}

#[test]
fn a_held_arrow_repeats_in_the_repo_list_without_the_page_listing_it() {
    let state = PromptKeyState {
        page: Some(KeyPage::Repos(KeyMode::List)),
        ..PromptKeyState::default()
    };
    let held = |key: Named, modifiers: Modifiers| {
        route_press(
            &state,
            Key::Named(key),
            iced::keyboard::key::Physical::Code(iced::keyboard::key::Code::ArrowDown),
            modifiers,
            true,
        )
    };
    assert!(matches!(
        held(Named::ArrowDown, Modifiers::empty()),
        Some(Message::Repos(_))
    ));
    assert!(matches!(
        held(Named::PageDown, Modifiers::empty()),
        Some(Message::Repos(_))
    ));
    assert_eq!(held(Named::ArrowDown, Modifiers::COMMAND), None);
}

#[tokio::test]
async fn escape_leaves_the_filter_then_empties_it_then_closes_the_tab() {
    let root = tempfile::tempdir().unwrap();
    let mut app = opened(root.path());
    press(&mut app, Key::Character("/".into()), Modifiers::empty());
    assert!(shown(&app).takes_text());
    let typed = PageMessage::Typed("tmp".to_owned());
    drop(app.update(Message::Repos(ReposMessage::Page(typed))));
    escape(&mut app);
    assert_eq!(shown(&app).key_mode(), KeyMode::List);
    assert_eq!(shown(&app).filter(), "tmp");
    escape(&mut app);
    assert_eq!(shown(&app).filter(), "");
    escape(&mut app);
    assert!(app.repos.is_none());
    assert!(!app.repos_shown());
}

#[tokio::test]
async fn tab_leaves_the_filter() {
    let root = tempfile::tempdir().unwrap();
    let mut app = opened(root.path());
    press(&mut app, Key::Character("/".into()), Modifiers::empty());
    press(&mut app, Key::Named(Named::Tab), Modifiers::empty());
    assert_eq!(shown(&app).key_mode(), KeyMode::List);
}

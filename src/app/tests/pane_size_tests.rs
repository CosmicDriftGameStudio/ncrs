use crate::app::*;
use iced::futures::StreamExt as _;
use ncrs_config::panes::PaneKey;

fn app() -> App {
    App::with_environment(Environment::isolated()).0
}

#[test]
fn an_old_git_width_counts_until_the_panes_section_has_one() {
    let mut app = app();
    app.git_view_settings.sidebar_width = Some(410);
    assert_eq!(app.saved_pane_size(PaneKey::GitSidebar), Some(410));
    app.pane_sizes = app.pane_sizes.with(PaneKey::GitSidebar, Some(350));
    assert_eq!(app.saved_pane_size(PaneKey::GitSidebar), Some(350));
}

#[test]
fn saving_a_pane_drops_the_old_width_so_that_a_reset_stays_a_reset() {
    let mut app = app();
    app.git_view_settings.sidebar_width = Some(410);
    app.git_view_settings.detail_width = Some(520);
    drop(app.save_pane_size(PaneKey::GitSidebar, Some(350)));
    assert_eq!(app.saved_pane_size(PaneKey::GitSidebar), Some(350));
    assert_eq!(app.git_view_settings.sidebar_width, None);
    assert_eq!(app.saved_pane_size(PaneKey::GitDetail), Some(520));
    drop(app.save_pane_size(PaneKey::GitSidebar, None));
    assert_eq!(app.saved_pane_size(PaneKey::GitSidebar), None);
    drop(app.save_pane_size(PaneKey::GitDetail, None));
    assert_eq!(app.saved_pane_size(PaneKey::GitDetail), None);
}

#[test]
fn the_notes_panes_are_saved_apart_from_git_and_reach_the_notes_tab() {
    let mut app = app();
    drop(app.save_pane_size(PaneKey::NotesSidebar, Some(400)));
    drop(app.save_pane_size(PaneKey::NotesPreview, Some(500)));
    let panes = app.notes_ctx().panes;
    assert_eq!((panes.sidebar, panes.preview), (Some(400), Some(500)));
    assert_eq!(app.saved_pane_size(PaneKey::GitSidebar), None);
    drop(app.save_pane_size(PaneKey::NotesSidebar, None));
    assert_eq!(app.notes_ctx().panes.sidebar, None);
}

fn press(app: &App, key: Named, repeat: bool) -> Option<Message> {
    let unidentified =
        keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified);
    crate::app::keys::route_press(
        &app.prompt_key_state(),
        Key::Named(key),
        unidentified,
        Modifiers::empty(),
        repeat,
    )
}

#[test]
fn a_held_arrow_goes_on_moving_the_bar_that_has_the_keys() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    app.window_size = iced::Size::new(1740.0, 1130.0);
    drop(app.open_git_tab_at(dir.path().to_path_buf()));
    let hold = |shown: &mut App, repeat: bool| {
        let arrow = press(shown, Named::ArrowLeft, repeat).expect("a held arrow repeats");
        drop(shown.update(arrow));
        shown.pane_sizes.clone()
    };
    let standard = app.pane_sizes.clone();
    let mut first = standard.clone();
    for _ in 0..8 {
        let tab = press(&app, Named::Tab, false).expect("Tab goes to the next area");
        drop(app.update(tab));
        first = hold(&mut app, false);
        if first != standard {
            break;
        }
    }
    assert_ne!(first, standard, "Tab reaches no bar");
    let second = hold(&mut app, true);
    let third = hold(&mut app, true);
    assert_ne!(first, second);
    assert_ne!(second, third);
}

/// Runs `task` and what its answers start, as the window does.
async fn settle(app: &mut App, task: Task<Message>) {
    let mut waiting = vec![task];
    while let Some(next) = waiting.pop() {
        let Some(mut answers) = iced_test::runtime::task::into_stream(next) else {
            continue;
        };
        while let Some(answer) = answers.next().await {
            if let iced_test::runtime::Action::Output(message) = answer {
                waiting.push(app.update(message));
            }
        }
    }
}

#[tokio::test]
async fn steps_faster_than_the_disk_end_with_the_last_size_in_the_app_and_in_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let mut app = app().with_config_path_for_test(path.clone());
    let first = app.save_pane_size(PaneKey::NotesSidebar, Some(300));
    let others: Vec<Task<Message>> = [316, 332, 348]
        .into_iter()
        .map(|size| app.save_pane_size(PaneKey::NotesSidebar, Some(size)))
        .collect();
    // The later steps reach the disk first; only the last size may stay.
    for task in others.into_iter().rev().chain([first]) {
        settle(&mut app, task).await;
        assert_eq!(app.saved_pane_size(PaneKey::NotesSidebar), Some(348));
    }
    let stored = ncrs_config::config::load(&path).unwrap();
    assert_eq!(stored.panes.get(PaneKey::NotesSidebar), Some(348));
}

#[tokio::test]
async fn a_size_is_written_again_after_a_write_that_failed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    std::fs::write(&path, "this is = not = toml").unwrap();
    let mut app = app().with_config_path_for_test(path.clone());
    let refused = app.save_pane_size(PaneKey::NotesSidebar, Some(300));
    settle(&mut app, refused).await;
    std::fs::write(&path, "").unwrap();
    let saving = app.save_pane_size(PaneKey::NotesSidebar, Some(316));
    settle(&mut app, saving).await;
    let stored = ncrs_config::config::load(&path).unwrap();
    assert_eq!(stored.panes.get(PaneKey::NotesSidebar), Some(316));
}

#[derive(Clone, Copy)]
enum OnBar {
    /// One coarse step with the keys.
    Step,
    /// The button goes down on it.
    Press,
}

/// `act` on the bar of every pane, as its tab sends it.
fn on_every_bar(git_tab: crate::messages::GitTabId, act: OnBar) -> Vec<(PaneKey, Message)> {
    use ncrs_ui_kit::splitter::{Direction, SplitMessage, Step};
    let step = Acting(act);
    struct Acting(OnBar);
    impl Acting {
        fn on<Id>(&self, id: Id) -> SplitMessage<Id> {
            match self.0 {
                OnBar::Step => SplitMessage::Nudge(id, Step::Coarse, Direction::Wider),
                OnBar::Press => SplitMessage::Pressed(id),
            }
        }
    }
    let git = |id| Message::GitView(git_tab, ncrs_git_view::Message::Split(step.on(id)));
    let notes = |id| Message::Notes(ncrs_notes::Message::Split(step.on(id)));
    let repos = |id| Message::Repos(ncrs_repos::Message::PaneSplit(step.on(id)));
    let monitor = |id| Message::Monitor(MonitorMessage::Split(step.on(id)));
    let space = |id| Message::Space(ncrs_space_view::Message::Split(step.on(id)));
    vec![
        (PaneKey::GitSidebar, git(ncrs_git_view::Split::Sidebar)),
        (PaneKey::GitDetail, git(ncrs_git_view::Split::Detail)),
        (PaneKey::GitUnstaged, git(ncrs_git_view::Split::Unstaged)),
        (PaneKey::GitCommitBox, git(ncrs_git_view::Split::CommitBox)),
        (PaneKey::NotesSidebar, notes(ncrs_notes::Split::Sidebar)),
        (PaneKey::NotesPreview, notes(ncrs_notes::Split::Preview)),
        (PaneKey::ReposCleanup, repos(ncrs_repos::Split::Cleanup)),
        (PaneKey::ReposLog, repos(ncrs_repos::Split::Log)),
        (PaneKey::MonitorSide, monitor(ncrs_monitor::Split::Side)),
        (PaneKey::MonitorTop, monitor(ncrs_monitor::Split::Top)),
        (PaneKey::MonitorDetail, monitor(ncrs_monitor::Split::Detail)),
        (PaneKey::SpaceSide, space(ncrs_space_view::Split::Side)),
        (PaneKey::SpaceDetail, space(ncrs_space_view::Split::Detail)),
        (PaneKey::SpaceLog, space(ncrs_space_view::Split::Log)),
        (
            PaneKey::SettingsNav,
            Message::Settings(SettingsMessage::Split(step.on(ncrs_settings::Split::Nav))),
        ),
        (
            PaneKey::FilesLeft,
            Message::Panel(PanelMessage::Split(step.on(ncrs_files::Bar::Between))),
        ),
        (
            PaneKey::FilingLeft,
            Message::FilingView(ncrs_filing_view::Message::Split(
                step.on(ncrs_filing_view::Bar::Between),
            )),
        ),
    ]
}

#[tokio::test]
async fn every_bar_saves_its_own_pane_and_the_next_start_reads_it() {
    for key in PaneKey::ALL {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let mut app = app().with_config_path_for_test(path.clone());
        app.window_size = iced::Size::new(1740.0, 1130.0);
        drop(app.open_git_tab_at(dir.path().to_path_buf()));
        let git_tab = app.git_tab_ids_for_test()[0];
        drop(app.open_repos());
        drop(app.open_space());
        drop(app.update(Message::Settings(SettingsMessage::Toggle)));
        let step = on_every_bar(git_tab, OnBar::Step)
            .into_iter()
            .find_map(|(pane, step)| (pane == key).then_some(step));
        let saving = app.update(step.unwrap_or_else(|| panic!("{key:?} has no bar here")));
        if let Some(mut written) = iced_test::runtime::task::into_stream(saving) {
            while written.next().await.is_some() {}
        }
        let saved: Vec<PaneKey> = PaneKey::ALL
            .into_iter()
            .filter(|pane| app.pane_sizes.get(*pane).is_some())
            .collect();
        assert_eq!(saved, [key]);
        let stored = ncrs_config::config::load(&path).unwrap();
        assert_eq!(stored.panes.get(key), app.pane_sizes.get(key), "{key:?}");
    }
}

/// The fields of a tab may have the Escape first, so the app hears it also when the window says it
/// was taken; a dragged line is given up there before the tab closes.
#[tokio::test]
async fn escape_gives_up_the_drag_of_any_line_and_closes_nothing() {
    use ncrs_ui_kit::splitter::SplitMessage::Pressed;
    let dir = tempfile::tempdir().unwrap();
    let mut app = app().with_config_path_for_test(dir.path().join("config.toml"));
    app.window_size = iced::Size::new(1740.0, 1130.0);
    drop(app.open_repos());
    drop(app.open_space());
    drop(app.update(Message::Settings(SettingsMessage::Toggle)));
    drop(app.open_git_tab_at(dir.path().to_path_buf()));
    let git_tab = app.git_tab_ids_for_test()[0];
    let shown = app.shown_tab_for_test();
    let columns = [
        Message::GitView(
            git_tab,
            ncrs_git_view::Message::ColumnSplit(Pressed(
                ncrs_ui_kit::git_rows::CommitColumn::Author,
            )),
        ),
        Message::Repos(ncrs_repos::Message::Split(Pressed(
            ncrs_ui_kit::repo_row::RepoColumn::Branch,
        ))),
    ];
    let panes = on_every_bar(git_tab, OnBar::Press);
    assert_eq!(panes.len(), PaneKey::ALL.len());
    for press in panes.into_iter().map(|(_, press)| press).chain(columns) {
        drop(app.update(press.clone()));
        assert!(app.input.lock().line_drag.is_some(), "{press:?}");
        let give_up = app
            .input
            .lock()
            .handle(&escape_event(), iced::event::Status::Captured)
            .unwrap();
        drop(app.update(give_up));
        assert_eq!(app.input.lock().line_drag, None, "{press:?}");
        assert_eq!(app.shown_tab_for_test(), shown, "{press:?}");
    }
    assert!(app.git_tabs.get(git_tab).unwrap().root.is_some());
    assert!(PaneKey::ALL
        .into_iter()
        .all(|key| app.pane_sizes.get(key).is_none()));
}

fn escape_event() -> iced::Event {
    use iced::keyboard::{self, key};
    let escape = key::Key::Named(Named::Escape);
    iced::Event::Keyboard(keyboard::Event::KeyPressed {
        key: escape.clone(),
        modified_key: escape,
        physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::empty(),
        text: None,
        repeat: false,
    })
}

#[tokio::test]
async fn the_bar_of_the_settings_keeps_the_keys_while_its_size_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app().with_config_path_for_test(dir.path().join("config.toml"));
    app.window_size = iced::Size::new(1740.0, 1130.0);
    drop(app.update(Message::Settings(SettingsMessage::Toggle)));
    let on_the_bar = ncrs_settings::focus::Focus {
        area: ncrs_settings::focus::Area::Bar,
        ..ncrs_settings::focus::Focus::default()
    };
    drop(app.update(Message::Settings(SettingsMessage::SetFocus(on_the_bar))));
    let mut sizes = vec![app.saved_pane_size(PaneKey::SettingsNav)];
    for repeat in [false, true, true] {
        let arrow = press(&app, Named::ArrowRight, repeat).expect("the bar takes the arrow");
        let saving = app.update(arrow);
        settle(&mut app, saving).await;
        sizes.push(app.saved_pane_size(PaneKey::SettingsNav));
    }
    assert!(
        sizes.is_sorted_by(|narrow, wide| narrow < wide),
        "{sizes:?}"
    );
}

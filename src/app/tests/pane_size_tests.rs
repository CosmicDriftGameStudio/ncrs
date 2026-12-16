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

#[test]
fn a_held_arrow_on_a_bar_repeats_in_the_notes_and_the_git_tab() {
    use ncrs_ui_kit::splitter::{Direction, SplitMessage, Step};
    let notes = Message::Notes(ncrs_notes::Message::Split(SplitMessage::Nudge(
        ncrs_notes::Split::Sidebar,
        Step::Fine,
        Direction::Wider,
    )));
    assert!(crate::app::keys::repeats(&notes));
    let reset = Message::Notes(ncrs_notes::Message::Split(SplitMessage::Reset(
        ncrs_notes::Split::Sidebar,
    )));
    assert!(!crate::app::keys::repeats(&reset));
}

/// One coarse step on the bar of every pane, as its tab sends it.
fn step_on_every_bar(git_tab: crate::messages::GitTabId) -> Vec<(PaneKey, Message)> {
    use ncrs_ui_kit::splitter::{Direction, SplitMessage, Step};
    fn step<Id>(id: Id) -> SplitMessage<Id> {
        SplitMessage::Nudge(id, Step::Coarse, Direction::Wider)
    }
    let git = |id| Message::GitView(git_tab, ncrs_git_view::Message::Split(step(id)));
    let notes = |id| Message::Notes(ncrs_notes::Message::Split(step(id)));
    let repos = |id| Message::Repos(ncrs_repos::Message::PaneSplit(step(id)));
    let monitor = |id| Message::Monitor(MonitorMessage::Split(step(id)));
    let space = |id| Message::Space(ncrs_space_view::Message::Split(step(id)));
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
        (PaneKey::SpaceSide, space(ncrs_space_view::Split::Side)),
        (PaneKey::SpaceDetail, space(ncrs_space_view::Split::Detail)),
        (PaneKey::SpaceLog, space(ncrs_space_view::Split::Log)),
        (
            PaneKey::SettingsNav,
            Message::Settings(SettingsMessage::Split(step(ncrs_settings::Split::Nav))),
        ),
        (
            PaneKey::FilesLeft,
            Message::Panel(PanelMessage::Split(step(ncrs_files::Bar::Between))),
        ),
        (
            PaneKey::FilingLeft,
            Message::FilingView(ncrs_filing_view::Message::Split(step(
                ncrs_filing_view::Bar::Between,
            ))),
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
        let step = step_on_every_bar(git_tab)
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

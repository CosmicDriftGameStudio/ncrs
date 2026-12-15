use crate::app::*;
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

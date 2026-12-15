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

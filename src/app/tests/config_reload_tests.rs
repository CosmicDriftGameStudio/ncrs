use crate::app::*;

fn broken_file(dir: &std::path::Path) -> PathBuf {
    let path = dir.join("config.toml");
    std::fs::write(&path, "[theme\n").unwrap();
    path
}

fn app_with_broken(path: &std::path::Path) -> App {
    let mut app = App::with_fixed_panels();
    app.config_path = Some(path.to_path_buf());
    let error = config::load(path).expect_err("the file is broken");
    app.report(ConfigProblem::Invalid(error));
    app
}

#[test]
fn a_repaired_file_is_read_in_by_the_clock_and_the_error_goes() {
    let dir = tempfile::tempdir().unwrap();
    let path = broken_file(dir.path());
    let mut app = app_with_broken(&path);
    assert!(app.config_error.is_some());

    drop(app.update(Message::ConfigWatchTick));
    assert!(app.config_error.is_some(), "still broken, nothing changes");

    std::fs::write(&path, "").unwrap();
    drop(app.update(Message::ConfigWatchTick));

    assert!(app.config_error.is_none());
    assert!(app.config_problem.is_none());
    assert_eq!(
        app.notice.as_deref(),
        Some(app.lang.text(Msg::SettingsConfigReloaded))
    );
}

#[test]
fn the_button_rewords_the_error_for_what_the_file_says_now() {
    let dir = tempfile::tempdir().unwrap();
    let path = broken_file(dir.path());
    let mut app = app_with_broken(&path);
    std::fs::write(&path, "\n\n[theme\n").unwrap();

    drop(app.update(Message::ReloadConfig));

    let shown = app.config_error.clone().unwrap_or_default();
    assert!(shown.contains("3"), "{shown}");
    assert!(app.config_problem.is_some());
}

#[test]
fn the_clock_runs_only_while_the_file_is_broken() {
    let dir = tempfile::tempdir().unwrap();
    let path = broken_file(dir.path());
    let mut app = app_with_broken(&path);
    drop(app.update(Message::DismissConfigError));
    std::fs::write(&path, "").unwrap();

    drop(app.update(Message::ConfigWatchTick));

    assert!(app.notice.is_none());
}

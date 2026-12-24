use ncrs_config::system_monitor::{StatusValue, SystemSettings};
use ncrs_monitor::MonitorMessage;
use ncrs_ui_kit::page::keys::PageKey;
use ncrs_ui_kit::page::list_page::PageMessage;

use ncrs_ops::transfer::pace::Pace;

use super::about_tests::{app_with_launcher, calls};
use super::settings_pages_tests::settle;
use crate::app::*;
use crate::config::from_text;

fn press(app: &App, key: Key) -> Option<Message> {
    route_key(&app.prompt_key_state(), key, Modifiers::empty())
}

fn toggle() -> Message {
    Message::Monitor(MonitorMessage::Toggle)
}

#[test]
fn the_key_opens_the_page_and_closes_it_again() {
    let mut app = App::with_fixed_panels();
    assert_eq!(press(&app, Key::Named(Named::F12)), Some(toggle()));
    drop(app.update(toggle()));
    assert!(app.monitor.is_open());
    assert_eq!(press(&app, Key::Named(Named::F12)), Some(toggle()));
    drop(app.update(toggle()));
    assert!(!app.monitor.is_open());
}

#[test]
fn escape_closes_the_page() {
    let mut app = App::with_fixed_panels();
    drop(app.update(toggle()));
    drop(
        app.update(Message::Monitor(MonitorMessage::Page(PageMessage::Key(
            PageKey::Escape,
        )))),
    );
    assert!(!app.monitor.is_open());
}

#[test]
fn pressing_the_badge_opens_the_page() {
    let mut app = App::with_fixed_panels();
    app.monitor
        .set_settings(SystemSettings::default().toggled(StatusValue::Cpu, true));
    let badge = app.monitor_badge();
    assert!(badge
        .as_ref()
        .is_some_and(|shown| shown.parts.iter().any(|part| part.text.starts_with("CPU"))));
    if let Some(shown) = badge {
        drop(app.update(shown.on_press));
    }
    assert!(app.monitor.is_open());
}

#[test]
fn there_is_no_badge_without_a_chosen_value() {
    assert!(App::with_fixed_panels().monitor_badge().is_none());
}

#[tokio::test]
async fn go_to_folder_leaves_an_archive_for_the_local_folder() {
    let folder = std::env::temp_dir();
    let mut app = App::with_fixed_panels();
    let side = app.panels.active;
    let archive = folder.join("v.zip");
    let panel = app.panel_mut(side);
    panel.path = archive.clone();
    panel.archive = Some(archive);
    settle(
        &mut app,
        Message::Monitor(MonitorMessage::OpenDrive(folder.clone())),
    )
    .await;
    assert_eq!(app.panel(side).path, folder);
    assert!(app.panel(side).archive.is_none());
}

#[test]
fn a_config_without_the_section_gives_the_defaults() {
    let system = from_text("[keys]\n").map(|config| config.system).ok();
    assert_eq!(system, Some(SystemSettings::default()));
}

#[test]
fn loading_a_config_hands_the_system_and_space_settings_to_the_monitor() {
    let loaded = from_text("[space]\nwarn_from_percent = 95\n[system]\nnetwork_unit = \"bits\"\n");
    assert!(loaded.is_ok(), "{:?}", loaded.as_ref().err());
    let app = App::with_fixed_panels().with_config(loaded);
    assert_eq!(app.monitor.space.warn_from_percent, 95);
    assert_eq!(app.monitor.space.home, Some(app.home.clone()));
    assert_eq!(
        app.monitor.settings().network_unit,
        ncrs_config::system_monitor::NetworkUnit::Bits
    );
}

#[test]
fn a_config_that_gives_copy_the_key_f12_keeps_working_and_f12_copies() {
    let loaded = from_text("[keys]\ncopy = \"F12\"\n");
    assert!(loaded.is_ok(), "{:?}", loaded.as_ref().err());
    let app = App::with_fixed_panels().with_config(loaded);
    assert_eq!(
        press(&app, Key::Named(Named::F12)),
        Some(KeyAction::Copy.message())
    );
}

#[tokio::test]
async fn the_filing_status_the_rules_and_the_saved_queries_open_from_the_page() {
    let chord = Modifiers::COMMAND | Modifiers::SHIFT;
    for (letter, action, page) in [
        ("d", KeyAction::FilingStatus, HermesPage::Activity),
        ("b", KeyAction::Rules, HermesPage::Sorting),
        ("a", KeyAction::SavedQueries, HermesPage::SavedQueries),
    ] {
        let mut app = App::with_fixed_filing(Phase::Ready);
        drop(app.update(toggle()));
        let pressed = route_key(
            &app.prompt_key_state(),
            Key::Character(letter.into()),
            chord,
        );
        assert_eq!(pressed, Some(action.message()), "{letter}");
        if let Some(message) = pressed {
            drop(app.update(message));
        }
        assert!(!app.monitor_shown(), "{letter}");
        assert_eq!(app.open_hermes_page(), Some(page), "{letter}");
    }
}

#[test]
fn the_store_button_opens_the_systems_own_monitor() {
    let (mut app, launcher) = app_with_launcher(|| None);
    drop(app.update(toggle()));
    drop(app.update(Message::Monitor(MonitorMessage::OpenActivityMonitor)));
    let launched = format!("{:?}", calls(&launcher));
    assert!(launched.contains("Activity Monitor.app"), "{launched}");
}

#[test]
fn the_page_learns_how_fast_ncrs_itself_copies() {
    let mut app = App::with_fixed_panels();
    assert_eq!(app.monitor_ctx().own_copy_rate, None);
    let now = std::time::Instant::now();
    let mut pace = Pace::start(now - std::time::Duration::from_secs(5));
    pace.observe(500_000_000, now);
    app.ops.meter.pace = pace;
    app.ops.transfer = Some(ncrs_ops::Transfer::default());
    assert_eq!(app.monitor_ctx().own_copy_rate, Some(100_000_000));
    // The meter keeps its last speed, but nothing is copied any more.
    app.ops.transfer = None;
    assert_eq!(app.monitor_ctx().own_copy_rate, None);
}

#[test]
fn the_command_list_offers_the_keys_of_the_page() {
    let mut app = App::with_fixed_panels();
    drop(app.update(toggle()));
    assert_eq!(
        app.command_palette_page_title(),
        ncrs_i18n::Msg::MonitorTitle
    );
    let labels: Vec<String> = app
        .command_palette_git_commands()
        .into_iter()
        .map(|entry| entry.label)
        .collect();
    assert_eq!(
        labels.len(),
        ncrs_monitor::commands(&app.monitor, app.lang).len(),
        "{labels:?}"
    );
}

//! The "Remove" button of the Platz lists: it works on the folder last under the keyboard focus,
//! also after its own click moved the focus.

use std::path::Path;
use std::sync::Arc;

use ncrs_config::config;
use ncrs_config::file_list_tags::FileListTags;
use ncrs_config::keymap::Keymap;
use ncrs_config::SettingsFeature;
use ncrs_i18n::Language;

use super::update;
use crate::ctx::{Ctx, Services};
use crate::folders::AddAs;
use crate::message::{Message, SettingsMessage};
use crate::settings::view::{space_list_target, ListTarget};
use crate::settings::{SettingsState, SpaceSelection};
use crate::state::Settings;

fn services() -> Services {
    Services {
        fetch_extension: |_| panic!("no download in this test"),
        install_theme: |_, _| panic!("no download in this test"),
        download_ocr_models: |_, _| panic!("no download in this test"),
        download_ai_model: |_| panic!("no download in this test"),
        check_ai_server: |_| panic!("no request in this test"),
        store_ai_key: |_, _, _| panic!("no keychain in this test"),
        check_mail: |_| panic!("no mail server in this test"),
        sign_in_outlook: |_| panic!("no browser in this test"),
        open_link: |_| panic!("no browser in this test"),
    }
}

// Folders that are not absolute are dropped when the file is read, and `/home` is not absolute
// on Windows.
#[cfg(windows)]
const HOME: &str = r"C:\home";
#[cfg(not(windows))]
const HOME: &str = "/home";

fn settings_on_platz() -> (tempfile::TempDir, std::path::PathBuf, Settings) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("config.toml");
    std::fs::write(
        &path,
        format!(
            "[space]\nnever_touch = ['{HOME}/Backups', '{HOME}/Dropbox']\nown_regenerable = ['{HOME}/data/cache']\n"
        ),
    )
    .unwrap();
    let file = config::load(&path).unwrap();
    let mut state = SettingsState::new(false, Ok(Box::new(file)), false);
    state.feature = SettingsFeature::Space;
    let settings = Settings {
        page: Some(state),
        ..Settings::default()
    };
    (folder, path, settings)
}

fn send(settings: &mut Settings, path: &Path, message: SettingsMessage) -> usize {
    let keymap = Arc::<Keymap>::default();
    let tags = FileListTags::default();
    let ctx = Ctx {
        lang: Language::English,
        keymap: &keymap,
        config_path: Some(path),
        home: Path::new(HOME),
        sandbox_active: false,
        blocking_overlay_open: false,
        dialog_open: false,
        ocr_models_dir: None,
        ai_models_dir: None,
        file_list_tags: &tags,
        hermes_on: true,
        usage_log: None,
        git_shortcuts: Vec::new(),
        mail_secrets: Arc::new(ncrs_mail::InMemoryMailSecrets::new()),
        services: services(),
        window_width: 1200.0,
        nav_width: None,
    };
    let (task, _) = update(settings, Message::Settings(message), &ctx);
    task.units()
}

fn row_of(settings: &Settings, kind: AddAs, folder: usize) -> usize {
    let state = settings.page.as_ref().unwrap();
    let current = state.config().unwrap().space.clone();
    (0..60)
        .find(|row| {
            space_list_target(*row, &current, &[], false, Path::new(HOME))
                == Some(ListTarget {
                    kind,
                    folder: Some(folder),
                })
        })
        .unwrap()
}

#[test]
fn focusing_a_folder_selects_it_and_the_button_removes_it_after_the_focus_moved() {
    let (_folder, path, mut settings) = settings_on_platz();
    let cloud_row = row_of(&settings, AddAs::SpaceNeverTouch, 1);
    send(
        &mut settings,
        &path,
        SettingsMessage::FocusThen(cloud_row, None),
    );
    let selected = Some(SpaceSelection {
        kind: AddAs::SpaceNeverTouch,
        position: 1,
    });
    assert_eq!(settings.page.as_ref().unwrap().space_selected, selected);

    // The click on the button focuses the row of the buttons first.
    let add_row = cloud_row + 1;
    send(
        &mut settings,
        &path,
        SettingsMessage::FocusThen(
            add_row,
            Some(Box::new(SettingsMessage::RemoveSelectedSpaceFolder(
                AddAs::SpaceNeverTouch,
            ))),
        ),
    );
    assert_eq!(settings.page.as_ref().unwrap().space_selected, None);
}

#[test]
fn the_button_of_another_list_does_nothing() {
    let (_folder, path, mut settings) = settings_on_platz();
    send(
        &mut settings,
        &path,
        SettingsMessage::SelectSpaceFolder {
            kind: AddAs::SpaceNeverTouch,
            position: 0,
        },
    );
    let writes = send(
        &mut settings,
        &path,
        SettingsMessage::RemoveSelectedSpaceFolder(AddAs::SpaceRegenerable),
    );
    assert_eq!(writes, 0);
    assert!(settings.page.as_ref().unwrap().space_selected.is_some());
}

#[test]
fn the_button_writes_the_list_without_the_selected_entry() {
    let (_folder, path, mut settings) = settings_on_platz();
    send(
        &mut settings,
        &path,
        SettingsMessage::SelectSpaceFolder {
            kind: AddAs::SpaceRegenerable,
            position: 0,
        },
    );
    let writes = send(
        &mut settings,
        &path,
        SettingsMessage::RemoveSelectedSpaceFolder(AddAs::SpaceRegenerable),
    );
    assert_eq!(writes, 1);
    assert_eq!(settings.page.as_ref().unwrap().space_selected, None);
}

fn drive(name: &str) -> crate::message::DriveRow {
    crate::message::DriveRow {
        name: name.to_owned(),
        total: 10,
        used: 5,
        is_home: false,
    }
}

#[test]
fn a_drive_seen_for_the_first_time_is_remembered_and_a_known_one_writes_nothing() {
    let (_folder, path, mut settings) = settings_on_platz();
    let first_writes = send(
        &mut settings,
        &path,
        SettingsMessage::DrivesLoaded(vec![drive("Archiv")]),
    );
    assert_eq!(first_writes, 1);
    assert_eq!(settings.page.as_ref().unwrap().space_drives.len(), 1);

    let known = std::fs::read_to_string(&path).unwrap() + "known_drives = ['Archiv']\n";
    std::fs::write(&path, known).unwrap();
    let file = config::load(&path).unwrap();
    let state = settings.page.as_mut().unwrap();
    *state = SettingsState::new(false, Ok(Box::new(file)), false);
    let writes = send(
        &mut settings,
        &path,
        SettingsMessage::DrivesLoaded(vec![drive("Archiv")]),
    );
    assert_eq!(writes, 0);
}

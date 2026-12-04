use super::app_simulator as simulator;
use std::path::PathBuf;

use ncrs_config::config::{SourceSetting, TargetSetting};
use ncrs_index::TargetId;
use ncrs_intake::{
    LocationMode, LocationTransfer, OnNoText, OnSeveralTargets, SortSource, SortTarget,
};

use super::*;
use crate::config::{AiSetting, Filing, FilingLocation};
use crate::fs::OpenKind;
use crate::messages::{HermesPage, SettingChange, SettingField, SettingsFeature, SettingsMessage};
use crate::palette::ThemePreset;

fn hermes_config() -> Filing {
    Filing {
        enabled: true,
        locations: vec![
            FilingLocation {
                path: PathBuf::from("/home/test/Downloads/Scans"),
                mode: LocationMode::Inbox,
                images: true,
                is_target: false,
                transfer: Default::default(),
                continuous: false,
            },
            FilingLocation {
                path: PathBuf::from("/home/test/Documents/Filed"),
                mode: LocationMode::Archive,
                images: false,
                is_target: true,
                transfer: Default::default(),
                continuous: false,
            },
        ],
        load: Default::default(),
        ai: AiSetting::Local { threads: None },
        own_names: Vec::new(),
        own_ibans: Vec::new(),
        own_tax_ids: Vec::new(),
        first_run: false,
        targets: vec![TargetSetting {
            target: SortTarget {
                id: documents(),
                name: "Documents".to_owned(),
                path: PathBuf::from("/home/test/Documents/Filed"),
                own_volume: Some(false),
            },
            paused: None,
        }],
        sources: vec![SourceSetting {
            source: SortSource {
                path: PathBuf::from("/home/test/Downloads/Scans"),
                include: "*.pdf".to_owned(),
                exclude: String::new(),
                targets: vec![documents()],
                watch: true,
                transfer: LocationTransfer::Move,
                no_text: OnNoText::Ask,
                several: OnSeveralTargets::Ask,
                own_volume: Some(false),
            },
            paused: None,
        }],
        mail_sources: Vec::new(),
        dropped_entries: Vec::new(),
    }
}

fn documents() -> TargetId {
    TargetId::new("documents").expect("a valid id")
}

/// The filing page with a source and a target, as it is before the disk
/// answered.
pub fn filing_page_app() -> App {
    let mut app = App::with_settings_open(SettingsFeature::Hermes, hermes_config());
    drop(app.update(Message::Settings(SettingsMessage::Select(
        SettingsFeature::Hermes,
    ))));
    app
}

const BOARD_WINDOW: iced::Size = iced::Size::new(1740.0, 1130.0);

fn matches_snapshot(app: &App, name: &str) {
    matches_snapshot_in(app, name, iced::Size::new(1200.0, 760.0));
}

fn matches_snapshot_in(app: &App, name: &str, size: iced::Size) {
    let matches = Simulator::with_size(
        iced::Settings {
            default_font: ncrs_ui_kit::APP_FONT,
            ..iced::Settings::default()
        },
        size,
        app.view(),
    )
    .snapshot(&iced::Theme::Dark)
    .unwrap()
    .matches_reference_image(format!("tests/snapshots/{name}.png"))
    .expect("snapshot comparison");
    assert!(matches, "the tab does not match tests/snapshots/{name}.png");
}

/// The page scrolled to its end with the wheel, as in the app: the scroll messages go to `app`
/// (the pinned preview reacts to them) and the wheel turns again on the view that follows.
fn matches_scrolled_snapshot(app: &mut App, name: &str, size: iced::Size) {
    let settings = || iced::Settings {
        default_font: ncrs_ui_kit::APP_FONT,
        ..iced::Settings::default()
    };
    let wheel = || {
        [iced::Event::Mouse(iced::mouse::Event::WheelScrolled {
            delta: iced::mouse::ScrollDelta::Lines { x: 0.0, y: -80.0 },
        })]
    };
    let mut first = Simulator::with_size(settings(), size, app.view());
    first.point_at(iced::Point::new(700.0, 400.0));
    let _first_statuses = first.simulate(wheel());
    let messages: Vec<Message> = first.into_messages().collect();
    for message in messages {
        drop(app.update(message));
    }
    let mut second = Simulator::with_size(settings(), size, app.view());
    second.point_at(iced::Point::new(700.0, 400.0));
    let _second_statuses = second.simulate(wheel());
    let matches = second
        .snapshot(&iced::Theme::Dark)
        .unwrap()
        .matches_reference_image(format!("tests/snapshots/{name}.png"))
        .expect("snapshot comparison");
    assert!(matches, "the tab does not match tests/snapshots/{name}.png");
}

#[test]
fn the_appearance_page_matches_its_snapshots() {
    let app = || App::with_settings_open(SettingsFeature::Look, Filing::default());
    matches_snapshot_in(
        &app().in_language(Language::German),
        "settings_appearance_de",
        BOARD_WINDOW,
    );
    matches_snapshot_in(
        &app().in_language(Language::English),
        "settings_appearance_en",
        BOARD_WINDOW,
    );
}

#[test]
fn the_tags_row_of_the_appearance_page_matches_its_snapshots() {
    for (language, name) in [
        (Language::German, "settings_appearance_tags_de"),
        (Language::English, "settings_appearance_tags_en"),
    ] {
        let mut app =
            App::with_settings_open(SettingsFeature::Look, Filing::default()).in_language(language);
        matches_scrolled_snapshot(&mut app, name, BOARD_WINDOW);
    }
}

#[test]
fn the_filing_page_is_marked_beta_in_both_languages() {
    for language in [Language::English, Language::German] {
        let app =
            App::with_settings_open(SettingsFeature::Hermes, hermes_config()).in_language(language);
        assert!(simulator(&app).find("Beta").is_ok(), "{language:?}");
    }
}

#[test]
fn the_filing_page_matches_its_snapshots() {
    both_languages(filing_page_app, "settings_hermes");
}

fn both_languages(app: impl Fn() -> App, name: &str) {
    matches_snapshot(&app().in_language(Language::German), &format!("{name}_de"));
    matches_snapshot(&app().in_language(Language::English), &format!("{name}_en"));
}

fn settings_with(feature: SettingsFeature, source: &str) -> App {
    App::with_settings_file(feature, Ok(crate::config::from_text(source).unwrap()))
}

#[test]
fn the_programs_page_matches_its_snapshots_with_a_refused_editor() {
    both_languages(
        || {
            let mut app = settings_with(
                SettingsFeature::Programs,
                "[open]\nview = [\"less\", \"-R\"]\n\n[theme]\npreset = \"cosmic\"\n",
            );
            let editor = SettingField::Program(OpenKind::Edit);
            drop(app.update(Message::Settings(SettingsMessage::Edit {
                field: editor,
                text: "bin/edit {path}".to_owned(),
            })));
            drop(app.update(Message::Settings(SettingsMessage::Submit(editor))));
            app
        },
        "settings_programs",
    );
}

#[test]
fn the_keys_page_matches_its_snapshots() {
    both_languages(
        || App::with_settings_open(SettingsFeature::Keys, Filing::default()),
        "settings_keys",
    );
}

#[test]
fn the_colors_match_their_snapshots_with_a_contrast_warning_at_its_row() {
    for (language, suffix) in [(Language::German, "de"), (Language::English, "en")] {
        let mut app = settings_with(
            SettingsFeature::Look,
            "[theme]\ntext = \"#4a4a4a\"\naccent = \"#e0b050\"\npreset = \"cosmic\"\n",
        )
        .in_language(language);
        drop(app.update(Message::Settings(SettingsMessage::SearchChanged(
            "text".to_owned(),
        ))));
        matches_snapshot_in(&app, &format!("settings_colors_{suffix}"), BOARD_WINDOW);
    }
}

#[test]
fn a_config_that_does_not_load_is_named_at_the_top() {
    both_languages(
        || {
            App::with_settings_file(
                SettingsFeature::Language,
                crate::config::from_text("lang = \"en\"\n[open]\nview = \"less\"\n"),
            )
        },
        "settings_broken",
    );
}

fn messages_after_click(app: &App, label: &str) -> Vec<Message> {
    let mut sim = simulator(app);
    sim.click(label).expect("the clicked label");
    sim.into_messages().collect()
}

#[test]
fn a_preset_is_chosen_by_its_name() {
    let app = App::with_settings_open(SettingsFeature::Look, Filing::default());
    assert!(messages_after_click(&app, "Dracula").iter().any(|message| {
        matches!(
            message,
            Message::Settings(SettingsMessage::FocusThen(_, Some(inner)))
                if **inner == SettingsMessage::Change(SettingChange::Preset(ThemePreset::Dracula))
        )
    }));
}

#[test]
fn a_page_is_chosen_from_the_list() {
    let app = App::with_settings_open(SettingsFeature::Look, Filing::default());
    assert!(
        messages_after_click(&app, "Language").contains(&Message::Settings(
            SettingsMessage::Select(SettingsFeature::Language)
        ))
    );
}

#[test]
fn the_search_filters_the_rows_by_label() {
    let mut app = App::with_settings_open(SettingsFeature::Ai, hermes_config());
    simulator(&app).find("On").expect("the switch");
    drop(app.update(Message::Settings(SettingsMessage::SearchChanged(
        "rules".to_owned(),
    ))));
    let switch_hidden = simulator(&app).find("On").is_err();
    assert!(switch_hidden);
    simulator(&app)
        .find("Sorting")
        .expect("the page with the rules");
}

#[test]
fn the_pages_of_hermes_are_always_in_the_list() {
    let app = App::with_settings_open(SettingsFeature::Hermes, hermes_config());
    let shows = |label: &str| simulator(&app).find(label).is_ok();
    for label in ["Index", "Sorting", "Tags", "Reports", "Read errors"] {
        assert!(shows(label), "{label}");
    }
    for label in ["Rules", "Advanced"] {
        assert!(!shows(label), "{label}");
    }
}

#[test]
fn a_click_on_a_page_of_hermes_selects_it_and_the_search_finds_it_by_name() {
    let mut app = App::with_settings_open(SettingsFeature::Hermes, hermes_config());
    let mut sim = simulator(&app);
    sim.click("Read errors").expect("the page in the list");
    for message in sim.into_messages() {
        drop(app.update(message));
    }
    assert_eq!(app.open_hermes_page(), Some(HermesPage::Inspection));

    drop(app.update(Message::Settings(SettingsMessage::SearchChanged(
        "Reports".to_owned(),
    ))));
    simulator(&app)
        .find("Reports")
        .expect("the search finds the page by its name");
}

fn look_edit(app: &mut App, edit: ncrs_settings::look::LookEdit) {
    drop(app.update(Message::Settings(SettingsMessage::Look(edit))));
}

#[test]
fn the_open_colors_with_the_picker_match_their_snapshots() {
    use ncrs_settings::look::{LookEdit, LookSection};
    let app = || {
        let mut app = settings_with(
            SettingsFeature::Look,
            "[theme]\ntext = \"#e8e8f0\"\ntagged = \"#e0b050\"\npreset = \"cosmic\"\n",
        );
        look_edit(&mut app, LookEdit::Toggle(LookSection::Colors, true));
        look_edit(
            &mut app,
            LookEdit::OpenPicker(ncrs_core::palette::ColorRole::Tagged),
        );
        app
    };
    for (language, name) in [
        (Language::German, "settings_colors_open_de"),
        (Language::English, "settings_colors_open_en"),
    ] {
        matches_scrolled_snapshot(&mut app().in_language(language), name, BOARD_WINDOW);
    }
}

#[test]
fn the_advanced_section_matches_its_snapshots_with_a_partial_theme_and_a_contrast_error() {
    use ncrs_settings::look::{LookEdit, LookSection};
    let dir = tempfile::tempdir().unwrap();
    let theme = dir.path().join("One Dark Pro.json");
    std::fs::write(
        &theme,
        r##"{"colors": {"editor.background": "#282c34", "editor.foreground": "#abb2bf", "list.activeSelectionBackground": "#2c313a"}}"##,
    )
    .unwrap();
    let config = dir.path().join("config.toml");
    std::fs::write(
        &config,
        format!(
            "[theme]\ntext = \"#4a4a4a\"\npreset = \"cosmic\"\nvscode = \"{}\"\n",
            theme.display()
        ),
    )
    .unwrap();
    let app = || {
        let mut app = App::with_settings_file(
            SettingsFeature::Look,
            Ok(crate::config::load(&config).unwrap()),
        );
        look_edit(&mut app, LookEdit::Toggle(LookSection::Colors, true));
        look_edit(&mut app, LookEdit::Toggle(LookSection::Advanced, true));
        // The keyboard stands on the row with the contrast warning, the one to put right.
        drop(app.update(Message::Settings(SettingsMessage::SetFocus(
            ncrs_settings::focus::Focus::in_rows(12),
        ))));
        app
    };
    matches_snapshot_in(
        &app().in_language(Language::German),
        "settings_colors_theme_de",
        BOARD_WINDOW,
    );
    matches_snapshot_in(
        &app().in_language(Language::English),
        "settings_colors_theme_en",
        BOARD_WINDOW,
    );
}

#[test]
fn the_advanced_section_scrolled_into_view_matches_its_snapshots() {
    use ncrs_settings::look::{LookEdit, LookSection};
    let dir = tempfile::tempdir().unwrap();
    let theme = dir.path().join("One Dark Pro.json");
    std::fs::write(
        &theme,
        r##"{"colors": {"editor.background": "#282c34", "editor.foreground": "#abb2bf", "list.activeSelectionBackground": "#2c313a"}}"##,
    )
    .unwrap();
    let config = dir.path().join("config.toml");
    std::fs::write(
        &config,
        format!(
            "[theme]\ntext = \"#4a4a4a\"\npreset = \"cosmic\"\nvscode = \"{}\"\n",
            theme.display()
        ),
    )
    .unwrap();
    for (language, name) in [
        (Language::German, "settings_colors_theme_advanced_de"),
        (Language::English, "settings_colors_theme_advanced_en"),
    ] {
        let mut app = App::with_settings_file(
            SettingsFeature::Look,
            Ok(crate::config::load(&config).unwrap()),
        )
        .in_language(language);
        look_edit(&mut app, LookEdit::Toggle(LookSection::Colors, true));
        look_edit(&mut app, LookEdit::Toggle(LookSection::Advanced, true));
        matches_scrolled_snapshot(&mut app, name, BOARD_WINDOW);
    }
}

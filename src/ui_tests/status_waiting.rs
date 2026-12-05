//! The status bar line of a file Hermes waits on: wide, and narrow where the explanation goes
//! and the name is cut.

use super::status_notice::status_bar_with;
use super::*;
use crate::ui::statusbar::{HermesStatusLine, QuestionAnswer};

fn waiting_line() -> HermesStatusLine<Message> {
    HermesStatusLine {
        text: "Waiting for you: No rule matches".to_owned(),
        question: Some(QuestionAnswer {
            explanation: Some("Hermes does not know which folder it belongs in".to_owned()),
            key: Some("\u{2318}\u{21e7}D".to_owned()),
            link: "Answer question".to_owned(),
            on_press: Message::FilingStatus(ncrs_hermes_ui::FilingStatusMessage::OpenQuestion),
        }),
    }
}

fn matches_at(width: f32, name: &str) {
    let mut app = App::with_fixed_panels();
    let panel = app.panel_mut_for_test(crate::messages::PanelSide::Left);
    panel.entries = vec![
        crate::fs::FileEntry::parent(std::path::Path::new("/home/test")),
        waiting_file("2026-05 Vertrag ing.pdf"),
    ];
    panel.selected = 1;
    let palette = crate::palette::ThemePreset::Cosmic.palette();
    let view = status_bar_with(&app, None, Some(waiting_line()), &palette);
    let matches = Simulator::with_size(
        iced::Settings {
            default_font: ncrs_ui_kit::APP_FONT,
            ..iced::Settings::default()
        },
        iced::Size::new(width, 28.0),
        view,
    )
    .snapshot(&iced::Theme::Dark)
    .unwrap()
    .matches_reference_image(format!("tests/snapshots/{name}.png"))
    .expect("snapshot comparison");
    assert!(matches, "the status bar does not match {name}.png");
}

#[test]
fn the_wide_bar_says_why_hermes_waits_and_how_to_answer() {
    matches_at(1400.0, "status_waiting_wide");
}

#[test]
fn the_narrow_bar_drops_the_explanation_first() {
    matches_at(780.0, "status_waiting_narrow");
}

fn waiting_file(name: &str) -> crate::fs::FileEntry {
    crate::fs::FileEntry {
        name: name.into(),
        path: std::path::PathBuf::from("/home/test").join(name),
        is_dir: false,
        is_symlink: false,
        is_parent: false,
        size: 100,
        modified: None,
        folder_size: None,
        details: Default::default(),
    }
}

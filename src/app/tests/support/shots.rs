//! The helpers every whole-window acceptance shot shares.

use crate::app::*;
use ncrs_mail_view::Job;

pub(in crate::app) fn matches_snapshot(app: &App, name: &str) {
    use ncrs_ui_kit::snapshot_support::ReferenceSnapshot as _;
    // The App Store build has no Updates page in the settings, so a picture with the settings
    // has a reference of its own there. iced stores a reference with its renderer's suffix.
    let store = format!("{name}_store");
    let reference = if cfg!(feature = "sandbox")
        && Path::new(&format!("tests/snapshots/{store}-tiny-skia.png")).exists()
    {
        store
    } else {
        name.to_string()
    };
    let matches = iced_test::Simulator::with_size(
        iced::Settings {
            default_font: ncrs_ui_kit::APP_FONT,
            ..iced::Settings::default()
        },
        iced::Size::new(1740.0, 1130.0),
        app.view(),
    )
    .snapshot(&iced::Theme::Dark)
    .unwrap()
    .matches_reference_image(format!("tests/snapshots/{reference}.png"))
    .expect("snapshot comparison");
    assert!(
        matches,
        "the view does not match tests/snapshots/{reference}.png"
    );
}

/// Runs `job` against the mail source of the app and delivers what it reports.
pub(in crate::app) fn feed(app: &mut App, job: Job) {
    let source = app.mail_source.clone().unwrap();
    drop(app.update_mail(ncrs_mail_view::run_job(source.as_ref(), job)));
}

/// The window of a mail board: German, with the left panel on ~/Documents, which the mail covers.
pub(in crate::app) fn mail_board_app() -> App {
    let mut app = App::with_fixed_panels().in_language(Language::German);
    app.panels.left.path = PathBuf::from(BOARD_DOCUMENTS);
    app
}

const BOARD_DOCUMENTS: &str = "/Users/marc/Documents";

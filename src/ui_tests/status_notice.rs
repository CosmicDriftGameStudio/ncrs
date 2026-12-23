use super::*;
use crate::messages::ClipboardKind;

fn copied() -> App {
    let mut app = App::with_fixed_panels();
    drop(app.update(Message::CopyToClipboard(ClipboardKind::Path)));
    app
}

#[test]
fn the_notice_is_drawn_in_the_status_bar() {
    let matches = simulator(&copied())
        .snapshot(&iced::Theme::Dark)
        .unwrap()
        .matches_reference_image("tests/snapshots/status_notice.png")
        .expect("snapshot comparison");
    assert!(
        matches,
        "the status bar notice does not match status_notice.png"
    );
}

/// CPU rising until now, memory busy in the past and calm again.
#[test]
fn the_badge_draws_the_last_minutes_of_cpu_and_memory() {
    let app = App::with_fixed_panels();
    let trail = |percent: fn(u16) -> f32| {
        let columns = (0..16).map(|index: u16| {
            let peak = percent(index);
            Some(ncrs_ui_kit::history_graph::Column { mean: peak, peak })
        });
        Some(columns.collect())
    };
    let badge = crate::ui::statusbar::MonitorBadge {
        parts: vec![
            ncrs_monitor::StatusPart {
                text: "CPU".into(),
                trail: trail(|index| f32::from(index) * 6.0),
            },
            ncrs_monitor::StatusPart {
                text: "MEM".into(),
                trail: trail(|index| if index < 8 { 90.0 } else { 20.0 }),
            },
            ncrs_monitor::StatusPart {
                text: "SWAP 12%".into(),
                trail: None,
            },
        ],
        on_press: Message::Monitor(ncrs_monitor::MonitorMessage::Toggle),
    };
    let palette = crate::palette::Palette::default();
    let matches = Simulator::with_size(
        iced::Settings::default(),
        iced::Size::new(1200.0, 40.0),
        bar_with_badge(&app, None, None, Some(badge), &palette),
    )
    .snapshot(&iced::Theme::Dark)
    .unwrap()
    .matches_reference_image("tests/snapshots/status_monitor_trail.png")
    .expect("snapshot comparison");
    assert!(matches, "the badge does not match status_monitor_trail.png");
}

const NOTICE_TEXT: &str = "\u{2713} Path copied";

fn status_bar<'a>(app: &'a App, failure: Option<&'a str>) -> iced::Element<'a, Message> {
    status_bar_with(app, failure, None, &crate::palette::Palette::default())
}

pub(in crate::ui_tests) fn status_bar_with<'a>(
    app: &'a App,
    failure: Option<&'a str>,
    hermes_line: Option<crate::ui::statusbar::HermesStatusLine<Message>>,
    palette: &crate::palette::Palette,
) -> iced::Element<'a, Message> {
    bar_with_badge(app, failure, hermes_line, None, palette)
}

fn bar_with_badge<'a>(
    app: &'a App,
    failure: Option<&'a str>,
    hermes_line: Option<crate::ui::statusbar::HermesStatusLine<Message>>,
    monitor: Option<crate::ui::statusbar::MonitorBadge<Message>>,
    palette: &crate::palette::Palette,
) -> iced::Element<'a, Message> {
    crate::ui::statusbar::view(
        app.active_panel(),
        crate::i18n::Language::English,
        palette,
        crate::ui::statusbar::Activity {
            side: crate::messages::PanelSide::Left,
            theme_name: None,
            job: None,
            job_press: None,
            filing: None,
            on_blocked_press: None,
            on_failure_press: None,
            blocked_by_sandbox: false,
            notice: app.notice_for_test(),
            hermes_line,
            git: None,
            note_line: None,
            version: None,
            monitor,
            store: None,
            space_hint: None,
            space_free: None,
            test_folder: None,
            date_format: ncrs_core::DateFormat::Iso,
            mail_trouble: None,
            mail: None,
            mail_sync: None,
        },
        failure,
        None,
        crate::ui::statusbar::PathBar {
            editing: None,
            home: std::path::Path::new(""),
            on_input: |typed| Message::Panel(PanelMessage::PathFieldInput(typed)),
            on_submit: Message::Panel(PanelMessage::PathFieldSubmit),
            on_copy: Message::Panel(PanelMessage::PathFieldCancel),
            hit_line: None,
        },
    )
}

fn shows_notice(view: iced::Element<'_, Message>) -> bool {
    Simulator::with_size(
        iced::Settings::default(),
        iced::Size::new(1200.0, 40.0),
        view,
    )
    .find(NOTICE_TEXT)
    .is_ok()
}

#[test]
fn the_status_bar_shows_the_notice_beside_an_error() {
    let app = copied();
    assert!(shows_notice(status_bar(&app, None)));
    assert!(shows_notice(status_bar(&app, Some("Copy failed"))));
}

#[test]
fn a_config_warning_and_a_notice_are_drawn_together() {
    let mut app = App::with_fixed_panels()
        .with_config_warning("Config file config.toml, line 2: directory on panel is hard to read");
    assert!(app.status_error().is_some());
    drop(app.update(Message::CopyToClipboard(ClipboardKind::Path)));
    let matches = simulator(&app)
        .snapshot(&iced::Theme::Dark)
        .unwrap()
        .matches_reference_image("tests/snapshots/status_notice_with_error.png")
        .expect("snapshot comparison");
    assert!(
        matches,
        "the status bar does not match status_notice_with_error.png"
    );
}

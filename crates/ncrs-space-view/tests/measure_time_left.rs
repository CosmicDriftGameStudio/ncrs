//! The head of a running measure says how long it will take, once the pace means something.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod common;

use std::path::Path;
use std::time::Duration;

use iced::Size;
use iced_test::Simulator;
use ncrs_i18n::Language;
use ncrs_space_view::{open, view, Done, Message, SavedPanes, SpaceKeys, ViewCtx};
use ncrs_ui_kit::palette::ThemePreset;
use ncrs_ui_kit::snapshot_support::native_separators;

use common::{ctx, now, send, HOME};

#[test]
fn the_head_names_the_minutes_left_before_the_folder_it_is_on() {
    let app = ctx();
    let (mut state, _task) = open(&app);
    let run = state.scan_run();
    let progress = ncrs_space::MeasureProgress {
        bytes: 3 * common::GB,
        done: 23,
        total: 112,
        current: Some(Path::new(&native_separators("/Users/marc/code/foo/target")).to_path_buf()),
        ..ncrs_space::MeasureProgress::default()
    };
    send(
        &mut state,
        Message::Done(Done::ScanProgress { run, progress }),
        &app,
    );
    let palette = ThemePreset::Cosmic.palette();
    let keys = SpaceKeys::defaults_for(true);
    let view_ctx = ViewCtx {
        panes: SavedPanes::default(),
        lang: Language::German,
        palette: &palette,
        window: Size::new(1740.0, 1130.0),
        keys: &keys,
        home: Path::new(HOME),
        now: now() + Duration::from_secs(60),
        store_build: app.store_build,
        processes_known: app.processes_known,
        trash_can_purge: app.trash_can_purge,
        can_undo_trash: app.can_undo_trash,
        failure: None,
        warn_from_percent: 90,
        open_key: None,
    };
    let mut simulator = Simulator::with_size(
        iced::Settings::default(),
        Size::new(1740.0, 1130.0),
        view(&state, view_ctx).map(|message: Message| message),
    );
    let with_minutes =
        native_separators("Ordner 23 von 112 · noch etwa 4 Min. · gerade ~/code/foo/target");
    simulator
        .find(with_minutes.as_str())
        .expect("the step text with the minutes left");
}

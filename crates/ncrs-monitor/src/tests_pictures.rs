//! The page as the draft shows it, drawn from a recording made up here.

#[cfg(not(feature = "sandbox"))]
use std::time::Instant;

use iced::Size;
use iced_test::Simulator;
use ncrs_i18n::Language;
use ncrs_ui_kit::palette::ThemePreset;
use ncrs_ui_kit::snapshot_support::ReferenceSnapshot as _;
use ncrs_ui_kit::theme;

use crate::sample_day::*;
use crate::*;

const DRAFT: Size = Size::new(1740.0, 1130.0);

pub fn ctx(window: Size) -> Ctx {
    Ctx {
        window_size: window,
        unix_now: NOW,
        lang: Language::German,
        ..crate::tests::ctx()
    }
}

/// The page as it opens on the recording.
pub fn opened(window: Size) -> State {
    opened_on(recorded(), window)
}

fn opened_on(recording: Recording, window: Size) -> State {
    sample_day::opened_on(recording, &ctx(window))
}

fn matches_image(state: &State, window: Size, name: &str) {
    let palette = ThemePreset::DEFAULT.palette();
    let view_ctx = ViewCtx {
        disk_warning: Some(95),
        space_key: "\u{2325}\u{2318}P",
        lang: Language::German,
        palette: &palette,
        window_size: window,
        panes: SavedPanes::default(),
    };
    let mut layers = iced::widget::stack![view(state, view_ctx)];
    if let Some(dialog) = dialog_view(state, view_ctx) {
        layers = layers.push(ncrs_ui_kit::kit::scrim(dialog));
    }
    let content = iced::widget::container(layers)
        .width(iced::Length::Fill)
        .height(iced::Length::Fill)
        .style(theme::root(&palette));
    let mut simulator = Simulator::with_size(
        iced::Settings {
            default_font: ncrs_ui_kit::APP_FONT,
            ..iced::Settings::default()
        },
        window,
        content,
    );
    let matches = simulator
        .snapshot(&iced::Theme::Dark)
        .expect("the page draws")
        .matches_reference_image(format!("tests/snapshots/{name}.png"))
        .expect("the image can be read");
    assert!(matches, "{name} differs from its image");
}

#[cfg(not(feature = "sandbox"))]
fn send(state: &mut State, message: MonitorMessage) {
    let _ = update(state, message, &ctx(DRAFT));
}

#[cfg(not(feature = "sandbox"))]
#[test]
fn now_matches_its_picture() {
    let mut recording = recorded();
    let mut tasks = processes(0, true);
    // The build has left 40 ended processes behind.
    tasks.extend((0..40).map(|left| TaskRow {
        parent: Some(5_000),
        zombie: true,
        ..process(6_000 + left, "rustc", "/Users/anna/.rustup/bin", "anna")
    }));
    recording.grouped = group_programs(&tasks, CORES);
    if let Some(latest) = &mut recording.latest {
        latest.tasks = tasks;
    }
    matches_image(&opened_on(recording, DRAFT), DRAFT, "monitor-now");
}

#[cfg(not(feature = "sandbox"))]
#[test]
fn a_time_without_a_queue_matches_its_picture() {
    let state = opened_on(recorded_with(|_| false), DRAFT);
    matches_image(&state, DRAFT, "monitor-quiet");
}

/// A calm computer on which pictures go to a slow external drive for a minute.
/// `finder` while the program that copies says itself what it moves.
fn copying_to_a_slow_drive(finder: bool) -> Recording {
    const RATE: u64 = 90 * MB;
    let mut recording = recorded_as(
        |_| false,
        |ago, seen| {
            if ago <= 60 {
                (seen.read, seen.written) = (RATE, RATE);
            }
        },
    );
    const FINDER: &str = "/System/Library/CoreServices/Finder.app/Contents/MacOS";
    let mut tasks = processes(0, false);
    if finder {
        tasks.push(TaskRow {
            cpu: Some(4.0),
            resident: 0x0800_0000,
            read_per_second: Some(RATE),
            written_per_second: Some(RATE),
            ..process(5_900, "Finder", FINDER, "anna")
        });
    }
    recording.grouped = group_programs(&tasks, CORES);
    let programs: Vec<_> = group_programs(&tasks, CORES)
        .into_iter()
        .map(|program| (program.facts, program.usage))
        .collect();
    for ago in (0..=60).rev().step_by(10) {
        recording.programs.push(NOW - ago, 10, programs.clone());
        recording.trails.push(NOW - ago, &tasks, CORES);
    }
    if let Some(latest) = &mut recording.latest {
        latest.tasks = tasks;
    }
    let mut rows = drives(false);
    for row in &mut rows {
        let (read, written, reading, writing) = match row.name.as_str() {
            "Macintosh HD" => (RATE, 0, 0.1, 0.0),
            "T7 Fotos" => (0, RATE, 0.0, 0.9),
            _ => continue,
        };
        row.read_per_second = Some(read);
        row.written_per_second = Some(written);
        row.busy = Some(DriveBusy { reading, writing });
        row.removable = row.name == "T7 Fotos";
    }
    recording.drive_rounds = std::iter::repeat_n(rows.clone(), crate::copying::ROUNDS).collect();
    recording.drives = rows;
    if let Some(latest) = &mut recording.latest {
        latest.disk = Some(DiskRate {
            read: RATE,
            written: RATE,
        });
    }
    recording
}

/// A calm computer on which pictures go to a slow external drive for a minute.
#[cfg(not(feature = "sandbox"))]
#[test]
fn a_copy_matches_its_picture() {
    let recording = copying_to_a_slow_drive(true);
    matches_image(&opened_on(recording, DRAFT), DRAFT, "monitor-copy");
}

#[test]
fn a_copy_nobody_can_be_named_for_is_still_told() {
    let unnamed = opened_on(copying_to_a_slow_drive(false), DRAFT);
    assert!(unnamed.head.verdict.lead.starts_with("Kopie von "));
    assert!(unnamed.list.unlisted_is_copy);
    let named = opened_on(copying_to_a_slow_drive(true), DRAFT);
    assert!(named.head.verdict.lead.starts_with("Finder kopiert von "));
    assert!(!named.list.unlisted_is_copy);
}

#[cfg(not(feature = "sandbox"))]
#[test]
fn a_day_matches_its_picture() {
    let mut state = opened(DRAFT);
    send(&mut state, MonitorMessage::SetSpan(Span::Day));
    matches_image(&state, DRAFT, "monitor-day");
}

#[cfg(not(feature = "sandbox"))]
#[test]
fn looking_back_matches_its_picture() {
    let mut state = opened(DRAFT);
    send(&mut state, MonitorMessage::SetSpan(Span::Hour));
    send(
        &mut state,
        MonitorMessage::LookAt {
            at: NOW - 2_700,
            sort: None,
        },
    );
    matches_image(&state, DRAFT, "monitor-back");
}

#[cfg(not(feature = "sandbox"))]
#[test]
fn all_processes_match_their_picture() {
    let mut state = opened(DRAFT);
    send(&mut state, MonitorMessage::SetKind(ListKind::Processes));
    // This app's row carries the number of the test run.
    for row in state.list.rows.iter_mut().filter(|row| row.own) {
        row.pid = 4_200;
    }
    matches_image(&state, DRAFT, "monitor-processes");
}

/// The one picture with somebody walking.
#[cfg(not(feature = "sandbox"))]
#[test]
fn the_tree_matches_its_picture() {
    let mut state = opened(DRAFT);
    send(&mut state, MonitorMessage::SetKind(ListKind::Tree));
    state.head.cpu.walk = Some(ncrs_ui_kit::pixel_words::Walk {
        who: ncrs_ui_kit::pixel_words::Walker::Cat,
        since: Instant::now(),
        held: Some(ncrs_ui_kit::pixel_words::STEP * 150),
    });
    matches_image(&state, DRAFT, "monitor-tree");
}

#[cfg(not(feature = "sandbox"))]
#[test]
fn growth_matches_its_picture() {
    let mut state = opened(DRAFT);
    send(&mut state, MonitorMessage::SetSpan(Span::Day));
    send(&mut state, MonitorMessage::SortBy(SortKey::Growth));
    matches_image(&state, DRAFT, "monitor-growth");
}

#[cfg(not(feature = "sandbox"))]
#[test]
fn the_question_matches_its_picture() {
    let mut state = opened(DRAFT);
    send(&mut state, MonitorMessage::AskEnd);
    assert!(state.dialog_is_open());
    matches_image(&state, DRAFT, "monitor-ask");
}

#[cfg(not(feature = "sandbox"))]
#[test]
fn a_small_window_matches_its_picture() {
    let window = Size::new(1100.0, 700.0);
    matches_image(&opened(window), window, "monitor-small");
}

#[cfg(feature = "sandbox")]
#[test]
fn the_app_store_page_matches_its_picture() {
    // The sandbox lists no processes, so nothing was recorded about programs.
    let mut recording = recorded();
    recording.programs = ProgramHistory::default();
    recording.trails = Default::default();
    recording.grouped = Vec::new();
    if let Some(latest) = &mut recording.latest {
        latest.tasks = Vec::new();
    }
    let state = opened_on(recording, DRAFT);
    assert!(state.head.cpu.names.is_empty());
    matches_image(&state, DRAFT, "monitor-store");
}

/// The size of the window the columns once cut their words in.
#[cfg(not(feature = "sandbox"))]
#[test]
fn a_medium_window_matches_its_picture() {
    let window = Size::new(1372.0, 925.0);
    let mut state = opened(window);
    state.list.unlisted = Some(35);
    for row in state.list.rows.iter_mut().skip(1).take(1) {
        row.about.zombies_left = Some(41);
    }
    if let Some(detail) = &mut state.list.detail {
        detail.growth = crate::program_history::Growth::By(100 * MB as i64);
    }
    matches_image(&state, window, "monitor-medium");
}

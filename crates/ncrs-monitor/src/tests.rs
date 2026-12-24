//! The page through its messages.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use iced::keyboard::{key::Named, Key, Modifiers};
use iced::mouse::ScrollDelta;
use iced::{Point, Size};
use ncrs_config::system_monitor::{StatusStyle, StatusValue, SystemSettings, Visibility};
use ncrs_i18n::Language;
use ncrs_ui_kit::page::keys::{KeyMode, PageKey, Step};
use ncrs_ui_kit::page::list_page::PageMessage;
use ncrs_ui_kit::page::test_support::Rig;
use ncrs_ui_kit::splitter::{Resized, SplitMessage};

#[path = "tests_pictures.rs"]
mod pictures;

use crate::history::Sample;
use crate::menu::menu_items;
use crate::sample_day::{build_of, drive, recorded, NOW};
use crate::state::CursorBy;
#[cfg(not(feature = "sandbox"))]
use crate::state::Failure;
use crate::*;
use pictures::opened;

const WINDOW: Size = Size::new(1200.0, 780.0);

pub fn ctx() -> Ctx {
    Ctx {
        window_size: WINDOW,
        now: Instant::now(),
        unix_now: NOW,
        lang: Language::English,
        own_copy_rate: None,
        panes: SavedPanes::default(),
    }
}

fn send(state: &mut State, message: MonitorMessage) -> Option<Action> {
    update(state, message, &ctx()).1
}

/// A key that the page takes whatever has the keyboard.
fn send_key(state: &mut State, key: PageKey) -> Option<Action> {
    send(state, MonitorMessage::Page(PageMessage::Key(key)))
}

fn walk_down(state: &mut State, rows: usize) {
    for _ in 0..rows {
        send_key(state, PageKey::Move(Step::Down));
    }
}

fn typed(text: &str) -> MonitorMessage {
    MonitorMessage::Page(PageMessage::Typed(text.to_owned()))
}

fn pressed(key: RowKey) -> MonitorMessage {
    MonitorMessage::Page(PageMessage::Pressed(key))
}

fn menu_at(key: RowKey) -> MonitorMessage {
    MonitorMessage::Page(PageMessage::MenuAt(key))
}

fn chosen_key(state: &State) -> Option<RowKey> {
    state.selected_row().map(|row| row.key.clone())
}

fn page() -> State {
    opened(WINDOW)
}

fn detached() -> State {
    State {
        recorder: Some(Recorder::detached()),
        ..State::default()
    }
}

fn badge_settings(values: &[StatusValue], style: StatusStyle) -> SystemSettings {
    SystemSettings {
        status_values: values.to_vec(),
        status_style: style,
        ..SystemSettings::default()
    }
}

fn key_of(state: &State, name: &str) -> RowKey {
    state
        .list
        .rows
        .iter()
        .find(|row| row.name == name)
        .map(|row| row.key.clone())
        .unwrap_or_else(|| panic!("no row called {name}"))
}

fn selected_name(state: &State) -> Option<&str> {
    state.selected_row().map(|row| row.name.as_str())
}

#[test]
fn the_page_asks_often_until_the_first_measurement_has_arrived() {
    let mut state = detached();
    assert_eq!(tick_every(&state), None, "closed, nothing selected");
    send(&mut state, MonitorMessage::Toggle);
    assert_eq!(tick_every(&state), Some(Duration::from_millis(150)));
    state.show_recording(recorded(), &ctx());
    assert!(state.drives_are_listed());
    assert_eq!(tick_every(&state), Some(Duration::from_secs(2)));
}

#[test]
fn the_badge_is_filled_while_the_page_is_closed_and_forgotten_once_nothing_is_selected() {
    let values = [StatusValue::Cpu, StatusValue::Memory];
    let mut state = detached();
    state.set_settings(badge_settings(&values, StatusStyle::Symbol));
    state.show_recording(recorded(), &ctx());
    let parts = status_parts(&state).expect("a badge");
    assert!(parts.iter().all(|part| part.trail.is_some()));

    state.set_settings(badge_settings(&[], StatusStyle::Symbol));
    assert!(state.snapshot().is_none());
    assert_eq!(tick_every(&state), None);
}

#[test]
fn the_cursor_stays_on_top_until_it_is_moved_and_then_follows_its_row() {
    let mut state = page();
    assert_eq!(selected_name(&state), Some("cargo build"));
    walk_down(&mut state, 2);
    let chosen = chosen_key(&state);
    state.show_recording(recorded(), &ctx());
    assert_eq!(chosen_key(&state), chosen);
}

#[test]
fn a_touch_of_the_trackpad_that_moves_no_row_leaves_the_cursor_unchosen() {
    let mut state = page();
    let touch = ScrollDelta::Pixels { x: 0.0, y: -2.0 };
    send(&mut state, MonitorMessage::Scroll(touch));
    assert!(state.cursor_by != CursorBy::User);
}

#[test]
fn a_tick_waits_while_a_key_has_just_moved_the_cursor() {
    let mut state = page();
    walk_down(&mut state, 1);
    let shared = state
        .recorder
        .as_ref()
        .map(Recorder::shared)
        .expect("a recorder");
    shared.lock().expect("the recording").round += 1;
    let seen = state.seen_round;
    send(&mut state, MonitorMessage::Tick);
    assert_eq!(state.seen_round, seen);
}

// The sandbox records no programs, so its sentence names none.
#[cfg(not(feature = "sandbox"))]
#[test]
fn the_cursor_goes_to_the_program_the_sentence_names_unless_one_was_chosen() {
    let mut state = page();
    send(&mut state, MonitorMessage::SortBy(SortKey::Growth));
    assert_eq!(
        state.cursor_index(),
        0,
        "the sentence speaks of the processor"
    );
    send(&mut state, MonitorMessage::SortBy(SortKey::Cpu));
    send(&mut state, MonitorMessage::SetSpan(Span::Day));
    assert_eq!(selected_name(&state), Some("cargo build"));
    walk_down(&mut state, 1);
    let chosen = selected_name(&state).map(str::to_owned);
    assert_ne!(chosen.as_deref(), Some("cargo build"));
    send(&mut state, MonitorMessage::SetSpan(Span::Hour));
    assert_eq!(selected_name(&state), chosen.as_deref());
}

#[cfg(not(feature = "sandbox"))]
#[test]
fn the_tree_starts_with_the_marked_group_open_and_keeps_what_was_toggled() {
    let open = |state: &State| {
        let rows = &state.list.rows;
        rows.iter().filter(|row| row.open == Some(true)).count()
    };
    let mut state = page();
    send(&mut state, MonitorMessage::SetKind(ListKind::Tree));
    assert_eq!(open(&state), 1);
    walk_down(&mut state, 1);
    send(&mut state, MonitorMessage::ToggleGroup(None));
    assert_eq!(open(&state), 0, "from a process its group is closed");
    assert_eq!(selected_name(&state), Some("cargo build"));
    state.show_recording(recorded(), &ctx());
    assert_eq!(open(&state), 0);
    send(&mut state, MonitorMessage::ToggleGroup(None));
    assert_eq!(open(&state), 1);
}

#[test]
fn a_click_and_the_space_bar_show_the_rest_of_a_group_and_fold_it_again() {
    let mut state = page();
    send(&mut state, MonitorMessage::SetKind(ListKind::Tree));
    let folded = state.list.rows.len();
    let (at, program) = state
        .list
        .rows
        .iter()
        .enumerate()
        .find_map(|(at, row)| match &row.key {
            RowKey::More(program) => Some((at, program.clone())),
            _ => None,
        })
        .expect("a group with a rest");
    send(&mut state, MonitorMessage::ToggleRest(program.clone()));
    assert!(state.list.rows.len() > folded);
    assert_eq!(chosen_key(&state), Some(RowKey::More(program)));
    assert_eq!(state.cursor_index(), at);
    send(&mut state, MonitorMessage::ToggleGroup(None));
    assert_eq!(state.list.rows.len(), folded);
}

// The sandbox records no programs, so its sentence names none.
#[cfg(not(feature = "sandbox"))]
#[test]
fn a_time_whose_sentence_names_nobody_shows_the_top_of_the_list() {
    let mut state = page();
    send(&mut state, MonitorMessage::SortBy(SortKey::Growth));
    state.window.ensure_visible(30, 40, 5);
    assert_ne!(state.window.offset(40, 5), 0);
    send(&mut state, MonitorMessage::LookBack(-10));
    assert_eq!(state.cursor_index(), 0);
    assert_eq!(state.window.offset(40, 5), 0);
}

#[test]
fn leaving_the_processes_leaves_the_order_by_cpu_time() {
    let mut state = page();
    send(&mut state, MonitorMessage::SortBy(SortKey::CpuTime));
    send(&mut state, MonitorMessage::SetKind(ListKind::Tree));
    assert_eq!(state.looking.sort, SortKey::Cpu);
}

#[cfg(feature = "sandbox")]
#[test]
fn find_leaves_the_keys_with_the_list_where_there_is_no_filter() {
    let mut state = page();
    send_key(&mut state, PageKey::Find);
    assert_eq!(state.key_mode(), KeyMode::List);
}

#[test]
fn another_order_view_or_filter_starts_at_the_top() {
    for message in [
        MonitorMessage::SortBy(SortKey::Memory),
        MonitorMessage::SetKind(ListKind::Processes),
        typed("o"),
    ] {
        let mut state = page();
        walk_down(&mut state, 3);
        send(&mut state, message);
        assert_eq!(state.cursor_index(), 0);
    }
}

#[cfg(not(feature = "sandbox"))]
#[test]
fn the_question_is_about_every_process_of_a_program_and_keeps_it_while_the_list_changes() {
    let mut state = page();
    send(&mut state, MonitorMessage::AskEnd);
    let asked = state
        .end_dialog
        .as_ref()
        .expect("a question")
        .request
        .clone();
    assert_eq!(asked.targets.len(), 14, "cargo and its thirteen rustc");
    send(&mut state, MonitorMessage::SortBy(SortKey::Memory));
    state.show_recording(recorded(), &ctx());
    assert_eq!(state.end_dialog.map(|dialog| dialog.request), Some(asked));
}

#[cfg(not(feature = "sandbox"))]
#[test]
fn the_own_process_and_a_part_of_the_system_are_refused_with_a_notice() {
    for name in ["ncrs", "WindowServer"] {
        let mut state = page();
        let key = key_of(&state, name);
        send(&mut state, pressed(key));
        send(&mut state, MonitorMessage::AskEnd);
        assert!(!state.dialog_is_open(), "{name}");
        assert!(
            matches!(state.notice, Some(crate::state::Notice::Refused { .. })),
            "{name}"
        );
    }
}

#[test]
fn the_menu_acts_on_the_row_it_was_opened_on() {
    let mut state = page();
    let key = key_of(&state, "bun");
    assert_ne!(chosen_key(&state), Some(key.clone()));
    send(&mut state, menu_at(key.clone()));
    assert!(state.menu_is_open());
    send(&mut state, MonitorMessage::SortBy(SortKey::Memory));
    assert!(!state.menu_is_open(), "another order closes it");
    assert_ne!(chosen_key(&state), Some(key.clone()));
    send(&mut state, menu_at(key));
    state.show_recording(recorded(), &ctx());
    let folder = state
        .page
        .menu()
        .expect("the menu")
        .groups()
        .iter()
        .flatten()
        .position(|entry| entry.message == Some(MonitorMessage::GoToSelectedFolder))
        .expect("the entry");
    let chosen = MonitorMessage::Page(PageMessage::MenuPressed(folder));
    let action = send(&mut state, chosen);
    let project = std::env::home_dir().expect("a home").join("code/shop");
    assert!(
        matches!(action, Some(Action::GoToFolder { folder: opened, file: None }) if opened == project)
    );
    assert!(!state.is_open());
}

#[test]
fn go_to_folder_and_copy_take_the_row_under_the_cursor() {
    let mut state = page();
    assert!(matches!(
        send(&mut state, MonitorMessage::CopySelectedCommand),
        Some(Action::CopyToClipboard(command)) if command == "cargo build --release -p ncrs"
    ));
    assert!(matches!(
        send(&mut state, MonitorMessage::GoToSelectedFolder),
        Some(Action::GoToFolder { file: None, .. })
    ));
}

#[test]
fn a_folder_that_is_not_absolute_is_no_folder_to_go_to() {
    let mut row = page().selected_row().expect("a row").clone();
    row.folder = Some(PathBuf::from("sftp://host/srv"));
    assert_eq!(crate::state::folder_to_go_to(&row), None);
}

#[test]
fn arrows_go_back_in_time_and_shift_takes_the_long_step() {
    let mut state = page();
    let looked_at = |on: &State| on.looking().at;
    press(&mut state, Named::ArrowLeft, Modifiers::empty());
    let one = looked_at(&state);
    press(&mut state, Named::ArrowLeft, Modifiers::SHIFT);
    assert!(one.is_some());
    assert!(looked_at(&state) < one);
}

#[test]
fn tab_out_of_the_filter_takes_the_keys_from_the_field() {
    for back in [false, true] {
        let mut state = page();
        send(&mut state, typed("o"));
        let key = MonitorMessage::Page(PageMessage::Key(PageKey::NextStop { back }));
        let (task, _) = update(&mut state, key, &ctx());
        assert_eq!(task.units(), 1);
        assert!(state.key_mode() == KeyMode::List);
    }
}

#[test]
fn escape_and_back_to_now_choose_the_same_program() {
    let chosen = |message: MonitorMessage| {
        let mut state = page();
        send(&mut state, MonitorMessage::LookBack(-10));
        let other = key_of(&state, "claude");
        send(&mut state, pressed(other));
        // As the sentence of the past would have placed it, not the user.
        state.cursor_by = CursorBy::Verdict;
        send(&mut state, message);
        (state.looking().at, state.cursor_index())
    };
    assert_eq!(
        chosen(MonitorMessage::Page(PageMessage::Key(PageKey::Escape))),
        chosen(MonitorMessage::LookNow)
    );
}

#[test]
fn escape_closes_one_layer_at_a_time() {
    let mut state = page();
    send(&mut state, MonitorMessage::LookBack(-5));
    send(&mut state, typed("cargo"));
    assert_eq!(state.list.rows.len(), 1);
    press(&mut state, Named::Tab, Modifiers::empty());
    assert!(state.drive_list_has_focus());
    let entries = menu_items(state.selected_row().expect("the row"));
    let _ = state.page.show_menu(entries);
    assert!(state.menu_is_open());

    send_key(&mut state, PageKey::Escape);
    assert!(!state.menu_is_open());
    send_key(&mut state, PageKey::Escape);
    assert!(!state.drive_list_has_focus());
    assert!(state.looking().at.is_some());
    send_key(&mut state, PageKey::Escape);
    assert_eq!(state.looking().at, None);
    assert_eq!(state.filter_text(), "cargo");
    send_key(&mut state, PageKey::Escape);
    assert_eq!(state.filter_text(), "");
    assert!(state.is_open());
    send_key(&mut state, PageKey::Escape);
    assert!(!state.is_open());
}

#[test]
fn the_previous_peak_lies_in_an_earlier_busy_stretch() {
    let mut state = page();
    send(&mut state, MonitorMessage::PreviousPeak);
    let first = state.looking().at.expect("a peak");
    send(&mut state, MonitorMessage::PreviousPeak);
    let second = state.looking().at.expect("a peak");
    assert!(second < first);
    assert_ne!(
        build_of(NOW - first),
        build_of(NOW - second),
        "both peaks lie in one busy stretch"
    );
}

/// Samples every two seconds in each of `stretches`, given as `from`, `to` and CPU use.
fn measured(stretches: &[(u64, u64, f32)], pressure: Option<f32>) -> Recording {
    let mut recording = Recording {
        latest: recorded().latest,
        ..Recording::default()
    };
    for &(from, to, cpu) in stretches {
        for at in (from..=to).step_by(2) {
            let sample = Sample {
                at,
                cpu,
                pressure,
                ..Sample::default()
            };
            recording.history.push(sample, &[]);
        }
    }
    recording
}

#[test]
fn a_flat_full_load_is_one_stretch_for_the_previous_peak() {
    let mut state = page();
    let stretches = [
        (NOW - 900, NOW - 700, 100.0),
        (NOW - 698, NOW - 402, 5.0),
        (NOW - 400, NOW - 2, 100.0),
    ];
    state.show_recording(measured(&stretches, None), &ctx());
    send(&mut state, MonitorMessage::PreviousPeak);
    assert_eq!(state.looking().at, Some(NOW - 2));
    send(&mut state, MonitorMessage::PreviousPeak);
    assert_eq!(state.looking().at, Some(NOW - 700));
}

#[test]
fn a_gap_keeps_the_pressure_graph_and_claims_nothing_about_it() {
    let mut state = page();
    let stretches = [(NOW - 400, NOW - 300, 5.0), (NOW - 100, NOW, 5.0)];
    state.show_recording(measured(&stretches, Some(30.0)), &ctx());
    assert_eq!(state.head.pressure_raised, Some(false));
    send(
        &mut state,
        MonitorMessage::LookAt {
            at: NOW - 200,
            sort: None,
        },
    );
    let value = state
        .head
        .pressure
        .as_ref()
        .map(|(value, _)| value.as_str());
    assert_eq!(value, Some("\u{2013}"));
    assert_eq!(state.head.pressure_raised, None);
}

#[test]
fn a_moment_before_the_graphs_has_no_cursor_on_them() {
    let mut state = page();
    send(&mut state, MonitorMessage::SetSpan(Span::Day));
    let sort = None;
    send(&mut state, MonitorMessage::LookAt { at: NOW - 60, sort });
    send(&mut state, MonitorMessage::SetSpan(Span::TenMinutes));
    assert!(state.head.cpu.cursor.is_some());
    send(&mut state, MonitorMessage::SetSpan(Span::Day));
    let at = NOW - 5 * 3600;
    send(&mut state, MonitorMessage::LookAt { at, sort });
    assert!(state.head.cpu.cursor.is_some());
    send(&mut state, MonitorMessage::SetSpan(Span::TenMinutes));
    assert!(state.head.cpu.cursor.is_none());
}

#[test]
fn a_click_into_a_graph_keeps_the_row_chosen_by_hand() {
    let mut state = page();
    walk_down(&mut state, 2);
    let chosen = chosen_key(&state);
    let sort = Some(state.looking().sort);
    send(&mut state, MonitorMessage::LookAt { at: NOW - 60, sort });
    assert_eq!(chosen_key(&state), chosen);
}

#[test]
fn a_click_on_a_drive_opens_its_mount_point() {
    let mut state = page();
    let mount = PathBuf::from("/Volumes/Backup");
    let action = send(&mut state, MonitorMessage::OpenDrive(mount.clone()));
    assert!(matches!(action, Some(Action::GoToFolder { folder, .. }) if folder == mount));
}

#[test]
fn a_system_volume_is_listed_only_when_asked_for() {
    for (show, listed) in [(Visibility::Hide, 3), (Visibility::Show, 4)] {
        let mut recording = recorded();
        let mut hidden = drive("VM", "/System/Volumes/VM", 1 << 40, 1 << 39);
        hidden.is_system_volume = true;
        recording.drives.push(hidden);
        let mut state = page();
        state.set_settings(SystemSettings {
            system_volumes: show,
            ..SystemSettings::default()
        });
        state.show_recording(recording, &ctx());
        assert_eq!(state.head.drives.len(), listed);
    }
}

#[test]
fn a_drive_name_cannot_turn_its_row_around() {
    let mut recording = recorded();
    recording.drives = vec![drive("T7\u{202e}gpj", "/Volumes/T7", 1 << 40, 1 << 39)];
    let mut state = page();
    state.show_recording(recording, &ctx());
    let name = state.head.drives.first().map(|drive| drive.name.as_str());
    assert!(name.is_some_and(|shown| shown.starts_with("T7") && !shown.contains('\u{202e}')));
}

#[test]
fn a_drive_is_in_warning_from_the_threshold_of_the_settings() {
    let mut state = page();
    let calm = state.head.drives.get(1).map(|drive| drive.level);
    state.set_space_facts(SpaceFacts {
        warn_from_percent: 60,
        warn_drives: Some(vec!["T7".to_owned()]),
        ..SpaceFacts::default()
    });
    state.show_recording(recorded(), &ctx());
    assert_ne!(state.head.drives.get(1).map(|drive| drive.level), calm);

    let mut recording = recorded();
    if let Some(image) = recording.drives.get_mut(1) {
        image.read_only = true;
    }
    state.show_recording(recording, &ctx());
    assert_eq!(state.head.drives.get(1).map(|drive| drive.level), calm);
}

#[test]
fn the_home_folder_belongs_to_the_deepest_mount_that_holds_it_and_space_can_be_asked_for() {
    let mut state = page();
    state.space.home = Some(PathBuf::from("/Volumes/Backup/anna"));
    assert_eq!(state.home_drive_position(), Some(2));
    assert!(matches!(
        send(&mut state, MonitorMessage::OpenSpace),
        Some(Action::AskWhyDiskFull)
    ));
}

fn press(state: &mut State, named: Named, modifiers: Modifiers) -> Option<Action> {
    let message = monitor_key(
        state.key_mode(),
        state.drive_list_has_focus(),
        &Key::Named(named),
        modifiers,
        false,
    )?;
    send(state, message)
}

fn drag(state: &mut State, split: Split, from: Point, to: Point) -> Option<Action> {
    send(state, MonitorMessage::Split(SplitMessage::Pressed(split)));
    for point in [from, to] {
        send(state, MonitorMessage::Split(SplitMessage::Moved(point)));
    }
    send(state, MonitorMessage::Split(SplitMessage::Released))
}

#[test]
fn a_handle_stays_in_its_bounds_and_a_double_click_sets_it_back() {
    let mut state = page();
    let dragged = drag(
        &mut state,
        Split::Side,
        Point::ORIGIN,
        Point::new(5_000.0, 0.0),
    );
    let Some(Action::PaneResized(Resized {
        size: Some(size), ..
    })) = dragged
    else {
        panic!("the app is told the width");
    };
    assert!(f32::from(size) < WINDOW.width);
    let saved = Ctx {
        panes: SavedPanes {
            side: Some(size),
            ..SavedPanes::default()
        },
        ..ctx()
    };
    let (_, reset) = update(
        &mut state,
        MonitorMessage::Split(SplitMessage::Reset(Split::Side)),
        &saved,
    );
    assert!(matches!(
        reset,
        Some(Action::PaneResized(Resized { size: None, .. }))
    ));
}

#[test]
fn tab_walks_over_the_drives_and_every_handle_and_arrows_move_the_handle() {
    let mut state = page();
    let stops = |on: &State| (on.drive_list_has_focus(), on.bar_focus());
    // The App Store build draws neither list nor detail, so only the top handle.
    let (bars, last): (&[Split], Split) = if cfg!(feature = "sandbox") {
        (&[Split::Top], Split::Top)
    } else {
        (&[Split::Side, Split::Top, Split::Detail], Split::Detail)
    };
    let handles = bars.iter().map(|&split| (false, Some(split)));
    for expected in [(true, None)]
        .into_iter()
        .chain(handles)
        .chain([(false, None)])
    {
        press(&mut state, Named::Tab, Modifiers::empty());
        assert_eq!(stops(&state), expected);
    }
    press(&mut state, Named::Tab, Modifiers::SHIFT);
    assert_eq!(stops(&state), (false, Some(last)));
    assert!(matches!(
        press(&mut state, Named::ArrowUp, Modifiers::empty()),
        Some(Action::PaneResized(Resized {
            id,
            size: Some(_)
        })) if id == last
    ));
    press(&mut state, Named::Escape, Modifiers::empty());
    assert_eq!(state.bar_focus(), None);
    assert!(state.is_open());
}

#[test]
fn a_click_takes_the_keys_from_a_handle_and_a_tick_does_not() {
    let mut state = page();
    while state.bar_focus() != Some(Split::Top) {
        press(&mut state, Named::Tab, Modifiers::empty());
    }
    send(&mut state, MonitorMessage::Tick);
    assert_eq!(state.bar_focus(), Some(Split::Top));
    let key = key_of(&state, "cargo build");
    send(&mut state, pressed(key));
    assert_eq!(state.bar_focus(), None);
}

#[test]
fn a_copied_command_line_cannot_run_by_itself() {
    assert_eq!(
        crate::update::one_line("echo a\nrm -rf x\r\u{1b}[2J\u{2028}end"),
        "echo a rm -rf x  [2J end"
    );
    assert_eq!(crate::update::one_line("rm \u{202e}x\u{200b}y"), "rm  x y");
}

#[cfg(not(feature = "sandbox"))]
#[test]
fn a_program_that_kept_running_is_said_until_the_user_moves_on() {
    let mut state = page();
    let failed = MonitorMessage::Ended {
        name: "Sim".to_owned(),
        part: None,
        result: Err(crate::ending::EndFailure::StillRunning(3)),
    };
    send(&mut state, failed);
    state.show_recording(recorded(), &ctx());
    assert!(matches!(state.failure, Some(Failure::End { .. })));
    send(&mut state, MonitorMessage::AskEnd);
    assert!(state.failure.is_none());
}

type Keys = Rig<State, Ctx, MonitorMessage, Action>;

fn rig() -> Keys {
    Rig {
        state: page(),
        ctx: ctx(),
        key: |state, _, key, held| {
            let is_menu = *key == Key::Named(Named::ContextMenu);
            let on_drives = state.drive_list_has_focus();
            monitor_key(state.key_mode(), on_drives, key, held, is_menu)
        },
        update: |state, message, ctx| update(state, message, ctx).1.into_iter().collect(),
        answers: |_| None,
    }
}

// The App Store build has no filter field and shows no programs.
#[cfg(not(feature = "sandbox"))]
#[test]
fn escape_leaves_the_field_then_the_look_back_then_the_text_and_keeps_the_chosen_row() {
    for looks_back in [false, true] {
        let mut on = rig();
        if looks_back {
            on.press("left");
        }
        on.press("/");
        on.send(typed("o"));
        on.press("down");
        let chosen = chosen_key(&on.state);
        assert!(chosen.is_some() && on.state.cursor_index() == 1);

        on.press("esc");
        assert_eq!(on.state.key_mode(), KeyMode::List);
        assert_eq!(on.state.filter_text(), "o");
        if looks_back {
            assert!(on.state.looking().at.is_some());
            on.press("esc");
            assert_eq!(on.state.looking().at, None);
            assert_eq!(on.state.filter_text(), "o");
        }
        assert_eq!(on.press("esc"), []);
        assert_eq!(on.state.filter_text(), "");
        assert_eq!(chosen_key(&on.state), chosen);
        assert_eq!(on.press("esc"), [Action::Closed]);
    }
}

#[cfg(not(feature = "sandbox"))]
#[test]
fn end_shows_the_last_row_with_its_trail_and_page_up_keeps_one_row() {
    let mut on = rig();
    let visible = crate::layout::Areas::of(&on.state, WINDOW, SavedPanes::default()).visible_rows();
    let rows = on.state.list.rows.len();
    assert!(rows > visible && visible > 2);
    let has_trail = |state: &State| {
        state
            .list
            .rows
            .last()
            .is_some_and(|row| !row.trail.is_empty())
    };
    assert!(!has_trail(&on.state), "the last row is out of view");

    on.press("end");
    let first = on.state.window.offset(rows, visible);
    assert_eq!(on.state.cursor_index(), rows - 1);
    assert_eq!(first + visible, rows);
    assert!(has_trail(&on.state));

    on.press("pageup");
    assert_eq!(on.state.cursor_index(), first, "still on the page shown");
}

#[cfg(not(feature = "sandbox"))]
#[test]
fn the_menu_key_opens_and_closes_the_menu_and_its_entries_act_on_the_row() {
    let mut on = rig();
    on.press("menu");
    assert!(on.state.menu_is_open());
    on.press("menu");
    assert!(!on.state.menu_is_open());
    assert_eq!(
        on.press("menu down enter"),
        [Action::CopyToClipboard(
            "cargo build --release -p ncrs".to_owned()
        )]
    );
    assert!(!on.state.menu_is_open());

    on.press("menu");
    let idle = crate::sample_day::recorded_with(|_| false);
    on.state.show_recording(idle, &ctx());
    assert!(!on.state.menu_is_open(), "the program has ended");
}

#[cfg(not(feature = "sandbox"))]
#[test]
fn the_menu_goes_with_the_only_row_of_a_filtered_list() {
    let mut on = rig();
    on.send(typed("cargo"));
    on.press("esc menu");
    assert!(on.state.menu_is_open());
    let idle = crate::sample_day::recorded_with(|_| false);
    on.state.show_recording(idle, &ctx());
    assert!(on.state.list.rows.is_empty());
    assert!(!on.state.menu_is_open());
}

#[test]
fn closing_a_page_that_is_not_open_leaves_the_keys_where_they_are() {
    let (task, action) = update(&mut State::default(), MonitorMessage::Close, &ctx());
    assert_eq!((task.units(), action), (0, None));
}

#[test]
fn the_cursor_on_the_drives_stays_on_one_when_drives_go() {
    let mut on = rig();
    on.press("tab end");
    let mut left = recorded();
    left.drives.truncate(1);
    on.state.show_recording(left, &ctx());
    assert_eq!(on.state.drive_focus(), Some(0));
    let opened = Action::GoToFolder {
        folder: PathBuf::from("/"),
        file: None,
    };
    assert_eq!(on.press("enter"), [opened]);
}

#[test]
fn the_row_for_the_rest_of_a_group_has_no_menu() {
    let mut on = rig();
    on.send(MonitorMessage::SetKind(ListKind::Tree));
    let rest = on
        .state
        .list
        .rows
        .iter()
        .find(|row| matches!(row.key, RowKey::More(_)))
        .map(|row| row.key.clone())
        .expect("a group with a rest");
    on.send(pressed(rest.clone()));
    on.press("menu");
    assert!(!on.state.menu_is_open());
    on.send(menu_at(rest));
    assert!(!on.state.menu_is_open());
}

#[test]
fn keys_on_the_drives_change_nothing_in_the_list() {
    let mut on = rig();
    on.send(MonitorMessage::SetKind(ListKind::Tree));
    let list = |state: &State| (state.list.rows.len(), chosen_key(state));
    let before = list(&on.state);
    on.press("tab end");
    assert_eq!(on.state.drive_focus(), Some(2));
    on.press("space menu");
    assert!(!on.state.menu_is_open());
    assert_eq!(on.state.drive_focus(), Some(2));
    on.press("home");
    assert_eq!(on.state.drive_focus(), Some(0));
    assert_eq!(list(&on.state), before);
}

#[cfg(not(feature = "sandbox"))]
#[test]
fn a_key_for_a_program_does_nothing_on_the_drives_and_is_not_offered_there() {
    let offered = |state: &State| -> Vec<String> {
        crate::commands(state, ncrs_i18n::Language::English)
            .into_iter()
            .map(|(_, key)| key)
            .collect()
    };
    let mut on = rig();
    assert!(offered(&on.state).contains(&"K".to_owned()));

    on.press("tab");
    assert!(on.state.drive_list_has_focus());
    for (letter, held) in [
        ("k", Modifiers::empty()),
        ("o", Modifiers::empty()),
        ("m", Modifiers::empty()),
        ("c", Modifiers::COMMAND),
    ] {
        let key = Key::Character(letter.into());
        let pressed = monitor_key(on.state.key_mode(), true, &key, held, false);
        assert_eq!(pressed, None, "{letter}");
        assert!(!offered(&on.state)
            .iter()
            .any(|shown| shown.eq_ignore_ascii_case(letter)));
    }
    let places = offered(&on.state).len();
    assert!(crate::message_of_command(&on.state, places).is_none());
    assert!((0..places)
        .filter_map(|place| crate::message_of_command(&on.state, place))
        .all(|message| !message.acts_on_programs()));
}

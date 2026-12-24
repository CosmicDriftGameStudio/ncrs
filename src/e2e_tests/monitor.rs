//! The System page, driven the way a person drives it: real keys, real
//! clicks on the laid-out view, and the machine's own measurement.

#[cfg(all(unix, not(feature = "sandbox")))]
use std::process::{Child, Command, Stdio};
#[cfg(not(feature = "sandbox"))]
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use iced::keyboard::{key::Named, Key, Modifiers};
#[cfg(not(feature = "sandbox"))]
use iced_test::core::widget::operation::Focusable;
#[cfg(not(feature = "sandbox"))]
use iced_test::core::widget::{Id, Operation};
#[cfg(not(feature = "sandbox"))]
use iced_test::core::{Point, Rectangle};
#[cfg(all(unix, not(feature = "sandbox")))]
use ncrs_monitor::ListKind;
#[cfg(not(feature = "sandbox"))]
use ncrs_monitor::RowKey;
use ncrs_monitor::{MonitorMessage, SortKey};
#[cfg(all(unix, not(feature = "sandbox")))]
use ncrs_ui_kit::page::list_page::PageMessage;
#[cfg(not(feature = "sandbox"))]
use ncrs_ui_kit::page::list_page::FILTER_ID;

use super::*;

#[cfg(not(feature = "sandbox"))]
/// Finds where the filter field is on screen.
struct FindBounds {
    target: Id,
    found: Arc<Mutex<Option<Rectangle>>>,
}

#[cfg(not(feature = "sandbox"))]
impl Operation for FindBounds {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn focusable(&mut self, id: Option<&Id>, bounds: Rectangle, _state: &mut dyn Focusable) {
        if id == Some(&self.target) {
            if let Ok(mut slot) = self.found.lock() {
                *slot = Some(bounds);
            }
        }
    }
}

#[cfg(not(feature = "sandbox"))]
fn filter_bounds<P: iced::Program<State = App, Message = Message> + 'static>(
    session: &mut Session<P>,
) -> Rectangle {
    let found = Arc::new(Mutex::new(None));
    session.operate(Box::new(FindBounds {
        target: Id::new(FILTER_ID),
        found: Arc::clone(&found),
    }));
    let bounds = *found.lock().expect("the bounds slot");
    bounds.expect("the filter field is on the page")
}

fn f12<P: iced::Program<State = App, Message = Message> + 'static>(session: &mut Session<P>) {
    session.press(Key::Named(Named::F12));
}

/// The page open with a measurement on it.
fn open_page(
    label: &str,
) -> (
    tempfile::TempDir,
    Session<impl iced::Program<State = App, Message = Message> + 'static>,
) {
    let dir = scratch(label);
    let mut session = session_in(dir.path());
    session.app.start_monitor_recorder();
    f12(&mut session);
    session.settle();
    assert!(
        session.app.monitor_for_test().is_open(),
        "F12 did not open the page"
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    // CPU use is there from the second measurement on; the App Store build lists no processes.
    while !session
        .app
        .monitor_for_test()
        .snapshot()
        .is_some_and(|snapshot| {
            if cfg!(feature = "sandbox") {
                snapshot
                    .cpu
                    .as_ref()
                    .is_some_and(|cpu| cpu.percent.is_some())
            } else {
                snapshot.tasks.iter().any(|task| task.cpu.is_some())
            }
        })
    {
        assert!(Instant::now() < deadline, "the measurement did not arrive");
        std::thread::sleep(Duration::from_millis(20));
        session.send(Message::Monitor(MonitorMessage::Tick));
        session.settle();
    }
    (dir, session)
}

#[cfg(not(feature = "sandbox"))]
fn selected(monitor: &ncrs_monitor::State) -> Option<RowKey> {
    monitor.selected_row().map(|row| row.key.clone())
}

/// Lists single processes and puts the cursor on the one with `pid`.
#[cfg(all(unix, not(feature = "sandbox")))]
fn select_process<P: iced::Program<State = App, Message = Message> + 'static>(
    session: &mut Session<P>,
    pid: u32,
) -> RowKey {
    let deadline = Instant::now() + Duration::from_secs(20);
    session.send(Message::Monitor(MonitorMessage::SetKind(
        ListKind::Processes,
    )));
    let key = loop {
        let found = session
            .app
            .monitor_for_test()
            .list
            .rows
            .iter()
            .map(|row| row.key.clone())
            .find(|key| matches!(key, RowKey::Process { pid: listed, .. } if *listed == pid));
        if let Some(key) = found {
            break key;
        }
        assert!(Instant::now() < deadline, "process {pid} was not listed");
        std::thread::sleep(Duration::from_millis(20));
        session.send(Message::Monitor(MonitorMessage::Tick));
        session.settle();
    };
    session.send(Message::Monitor(MonitorMessage::Page(
        PageMessage::Pressed(key.clone()),
    )));
    assert_eq!(selected(session.app.monitor_for_test()), Some(key.clone()));
    key
}

#[cfg(not(feature = "sandbox"))]
/// The first place under `top` that reads `text`.
fn text_under<P: iced::Program<State = App, Message = Message> + 'static>(
    session: &mut Session<P>,
    text: &str,
    top: f32,
) -> Point {
    let found = Arc::new(Mutex::new(None));
    session.operate(Box::new(FindText {
        text: text.to_owned(),
        top,
        found: Arc::clone(&found),
    }));
    let bounds: Option<Rectangle> = *found.lock().expect("the bounds slot");
    bounds.expect("the text is on the page").center()
}

#[cfg(not(feature = "sandbox"))]
struct FindText {
    text: String,
    top: f32,
    found: Arc<Mutex<Option<Rectangle>>>,
}

#[cfg(not(feature = "sandbox"))]
impl Operation for FindText {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn text(&mut self, _id: Option<&Id>, bounds: Rectangle, text: &str) {
        if text == self.text && bounds.y > self.top {
            if let Ok(mut slot) = self.found.lock() {
                if slot.is_none_or(|first| bounds.y < first.y) {
                    *slot = Some(bounds);
                }
            }
        }
    }
}

#[cfg(not(feature = "sandbox"))]
fn focus_filter_and_type<P: iced::Program<State = App, Message = Message> + 'static>(
    session: &mut Session<P>,
    text: &str,
) -> Rectangle {
    let bounds = filter_bounds(session);
    session.click_at(bounds.center());
    session.type_into_widgets(text);
    assert_eq!(
        session.app.monitor_for_test().filter_text(),
        text,
        "typing did not reach the filter"
    );
    assert!(session.app.monitor_for_test().filter_has_focus());
    bounds
}

#[test]
fn f12_opens_escape_closes_and_the_letters_sort() {
    let (_dir, mut session) = open_page("monitor-keys");
    assert_eq!(session.app.monitor_for_test().looking().sort, SortKey::Cpu);

    session.press(Key::Character("m".into()));
    assert_eq!(
        session.app.monitor_for_test().looking().sort,
        SortKey::Memory
    );
    session.press(Key::Character("t".into()));
    assert_eq!(
        session.app.monitor_for_test().looking().sort,
        SortKey::CpuTime
    );
    session.press(Key::Character("c".into()));
    assert_eq!(session.app.monitor_for_test().looking().sort, SortKey::Cpu);

    session.press(Key::Named(Named::Escape));
    assert!(!session.app.monitor_for_test().is_open());
    f12(&mut session);
    session.settle();
    assert!(session.app.monitor_for_test().is_open());
    f12(&mut session);
    assert!(
        !session.app.monitor_for_test().is_open(),
        "F12 on the page closes it"
    );
}

#[cfg(not(feature = "sandbox"))]
#[test]
fn the_arrows_move_the_row_and_go_back_in_time() {
    let (_dir, mut session) = open_page("monitor-arrows");
    session.press(Key::Named(Named::ArrowDown));
    let first = selected(session.app.monitor_for_test());
    assert!(first.is_some(), "Down put the cursor on no row");
    assert_eq!(session.app.monitor_for_test().cursor_index(), 1);
    session.press(Key::Named(Named::ArrowDown));
    assert_ne!(selected(session.app.monitor_for_test()), first);
    session.press(Key::Named(Named::ArrowUp));
    assert_eq!(session.app.monitor_for_test().cursor_index(), 1);

    assert_eq!(session.app.monitor_for_test().looking().at, None);
    session.press(Key::Named(Named::ArrowLeft));
    session.press(Key::Named(Named::Escape));
    assert!(
        session.app.monitor_for_test().is_open(),
        "Escape in the look back returns to now"
    );
    assert_eq!(session.app.monitor_for_test().looking().at, None);
}

#[cfg(not(feature = "sandbox"))]
#[test]
fn a_click_beside_the_filter_gives_the_keys_back_and_escape_closes_once() {
    let (_dir, mut session) = open_page("monitor-click-away");
    let bounds = focus_filter_and_type(&mut session, "x");

    session.click_at(Point::new(bounds.x - 40.0, bounds.center_y()));
    assert!(
        !session.app.monitor_for_test().filter_has_focus(),
        "the click took the focus from the field, the page still thinks it has it"
    );

    session.press(Key::Character("m".into()));
    assert_eq!(
        session.app.monitor_for_test().looking().sort,
        SortKey::Memory
    );

    session.press(Key::Named(Named::Escape));
    assert!(
        session.app.monitor_for_test().is_open(),
        "the filter is the layer above the page"
    );
    assert_eq!(session.app.monitor_for_test().filter_text(), "");
    session.press(Key::Named(Named::Escape));
    assert!(!session.app.monitor_for_test().is_open());
}

#[cfg(not(feature = "sandbox"))]
#[test]
fn a_click_on_a_column_title_gives_the_keys_back() {
    let (_dir, mut session) = open_page("monitor-click-title");
    let filter = focus_filter_and_type(&mut session, "e");

    let heading = ncrs_i18n::Language::default().text(ncrs_i18n::Msg::MonitorColumnMemory);
    // The list head lies under the filter; the graphs above say "Memory" too.
    let title = text_under(&mut session, heading, filter.y);
    session.click_at(title);
    assert_eq!(
        session.app.monitor_for_test().looking().sort,
        SortKey::Memory,
        "the click did not land on the title of the memory column"
    );
    assert!(!session.app.monitor_for_test().filter_has_focus());

    session.press(Key::Character("c".into()));
    assert_eq!(session.app.monitor_for_test().looking().sort, SortKey::Cpu);
    session.press(Key::Named(Named::Escape));
    session.press(Key::Named(Named::Escape));
    assert!(!session.app.monitor_for_test().is_open());
}

#[cfg(not(feature = "sandbox"))]
#[test]
fn escape_leaves_the_filter_field_then_clears_it_then_closes() {
    let (_dir, mut session) = open_page("monitor-escape-order");
    focus_filter_and_type(&mut session, "x");
    session.press_in_widgets(Key::Named(Named::Escape), Modifiers::default());
    assert!(session.app.monitor_for_test().is_open());
    assert_eq!(session.app.monitor_for_test().filter_text(), "x");
    assert!(!session.app.monitor_for_test().filter_has_focus());
    session.press(Key::Named(Named::Escape));
    assert!(session.app.monitor_for_test().is_open());
    assert_eq!(session.app.monitor_for_test().filter_text(), "");
    session.press(Key::Named(Named::Escape));
    assert!(!session.app.monitor_for_test().is_open());
}

#[cfg(not(feature = "sandbox"))]
/// Keys once stopped arriving after this order in the running app.
#[test]
fn f12_still_opens_the_page_after_filtering_and_looking_back() {
    let (_dir, mut session) = open_page("monitor-keys-after");
    let find = |running: &mut Session<_>| {
        running.press_in_widgets(Key::Character("f".into()), Modifiers::COMMAND);
    };
    find(&mut session);
    session.type_into_widgets("cogno");
    session.press_in_widgets(Key::Named(Named::Escape), Modifiers::default());
    for key in ["c", "p"] {
        session.press(Key::Character(key.into()));
    }
    for _ in 0..3 {
        if session.app.monitor_for_test().is_open() {
            session.press(Key::Named(Named::Escape));
        }
    }
    assert!(!session.app.monitor_for_test().is_open());
    find(&mut session);
    session.type_into_widgets("text");
    f12(&mut session);
    assert!(
        session.app.monitor_for_test().is_open(),
        "after the sequence"
    );

    // Closed while the filter field still has the keys.
    find(&mut session);
    session.type_into_widgets("x");
    session.press_in_widgets(Key::Named(Named::F12), Modifiers::default());
    assert!(
        !session.app.monitor_for_test().is_open(),
        "with the filter in use"
    );
    session.press_in_widgets(Key::Named(Named::F12), Modifiers::default());
    assert!(session.app.monitor_for_test().is_open(), "again after it");
}

#[cfg(not(feature = "sandbox"))]
#[test]
fn escape_over_the_command_list_closes_only_the_command_list() {
    let (_dir, mut session) = open_page("monitor-palette");
    focus_filter_and_type(&mut session, "x");

    session.press(Key::Named(Named::F1));
    assert!(session.app.command_palette_for_test().is_some());

    session.press(Key::Named(Named::Escape));
    assert!(session.app.command_palette_for_test().is_none());
    assert!(
        session.app.monitor_for_test().is_open(),
        "the page went with the command list"
    );
    assert_eq!(session.app.monitor_for_test().filter_text(), "x");
}

/// A child process of the test, killed when the test ends.
#[cfg(all(unix, not(feature = "sandbox")))]
struct Sleeper(Child);

#[cfg(all(unix, not(feature = "sandbox")))]
impl Sleeper {
    fn start(seconds: &str) -> Self {
        Self(
            Command::new("sleep")
                .arg(seconds)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .expect("the sleep command"),
        )
    }
}

#[cfg(all(unix, not(feature = "sandbox")))]
impl Drop for Sleeper {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[cfg(all(unix, not(feature = "sandbox")))]
fn wait_until_exited(child: &mut Child) -> Option<std::process::ExitStatus> {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if let Ok(Some(status)) = child.try_wait() {
            return Some(status);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    None
}

#[cfg(all(unix, not(feature = "sandbox")))]
#[test]
fn kill_ends_the_chosen_task_and_only_that_one() {
    let mut chosen = Sleeper::start("7001");
    let mut other = Sleeper::start("7002");
    let (_dir, mut session) = open_page("monitor-kill");
    select_process(&mut session, chosen.0.id());

    session.press(Key::Character("k".into()));
    assert!(
        session.app.monitor_for_test().dialog_is_open(),
        "k asked nothing"
    );
    // The dialog starts on Cancel; Tab moves to the button that kills.
    session.press(Key::Named(Named::Tab));
    session.press(Key::Named(Named::Enter));
    session.settle();

    assert!(
        wait_until_exited(&mut chosen.0).is_some(),
        "the chosen task is still running"
    );
    assert!(
        matches!(other.0.try_wait(), Ok(None)),
        "the other task was ended as well"
    );
}

#[cfg(all(unix, not(feature = "sandbox")))]
#[test]
fn copy_command_line_puts_the_whole_line_on_the_clipboard() {
    let task = Sleeper::start("7003");
    let (_dir, mut session) = open_page("monitor-copy");
    let key = select_process(&mut session, task.0.id());
    session.send(Message::Monitor(MonitorMessage::Page(PageMessage::MenuAt(
        key,
    ))));
    assert!(session.app.monitor_for_test().menu_is_open());
    // Kill, then Copy command line.
    session.press(Key::Named(Named::ArrowDown));
    session.press(Key::Named(Named::Enter));
    session.settle();

    let pasted = session
        .widgets
        .clipboard
        .content
        .clone()
        .unwrap_or_default();
    assert!(
        pasted.ends_with("sleep 7003"),
        "the clipboard holds {pasted:?}, not the command with its argument"
    );
}

#[test]
fn a_click_on_a_drive_shows_its_mount_point_in_the_panel() {
    let (dir, mut session) = open_page("monitor-drive");
    let mount = std::fs::canonicalize(dir.path().join("files")).expect("the files folder");
    session.send(Message::Monitor(MonitorMessage::OpenDrive(mount.clone())));
    assert_eq!(session.app.active_panel().path, mount);
    assert!(
        !session.app.monitor_for_test().is_open(),
        "the page stayed open"
    );
}

#[test]
fn a_changed_system_setting_is_written_and_read_back() {
    use crate::messages::{SettingChange, SettingsFeature, SettingsMessage};
    use ncrs_config::system_monitor::{RefreshEvery, StatusValue};

    let dir = scratch("monitor-settings");
    let file = dir.path().join("config.toml");
    std::fs::write(&file, "").expect("an empty config");
    let left = std::fs::canonicalize(dir.path()).expect("a canonical scratch path");
    let right = left.join("home");
    let config_file = file.clone();
    let mut session = Session::boot(crate::program(
        crate::ui::layout::INITIAL_WINDOW_SIZE,
        move || {
            let (app, task) = App::starting_in(left.clone(), right.clone());
            (app.with_config_path_for_test(config_file.clone()), task)
        },
    ));

    session.send(Message::Settings(SettingsMessage::Toggle));
    session.send(Message::Settings(SettingsMessage::Select(
        SettingsFeature::System,
    )));
    let toggled = session
        .app
        .monitor_for_test()
        .settings()
        .clone()
        .toggled(StatusValue::Memory, true);
    let changed = ncrs_config::system_monitor::SystemSettings {
        refresh: RefreshEvery::FiveSeconds,
        ..toggled
    };
    session.send(Message::Settings(SettingsMessage::Change(
        SettingChange::System(changed.clone()),
    )));

    let text = std::fs::read_to_string(&file).expect("the config file");
    assert!(text.contains("[system]"), "{text}");
    assert!(text.contains("refresh = \"5s\""), "{text}");
    assert_eq!(session.app.monitor_for_test().settings(), &changed);
    let reloaded = crate::config::load(&file).expect("the file loads again");
    assert_eq!(reloaded.system, changed);
}

fn tap_option<P: iced::Program<State = App, Message = Message> + 'static>(
    session: &mut Session<P>,
) {
    session.press_raw(keyboard::Event::ModifiersChanged(Modifiers::ALT));
    session.press_raw(keyboard::Event::ModifiersChanged(Modifiers::empty()));
}

#[cfg(not(feature = "sandbox"))]
#[test]
fn an_option_tap_opens_the_menu_on_the_first_row_and_the_choice_is_copied() {
    let dir = scratch("monitor-tap");
    let mut session = session_in(dir.path());
    f12(&mut session);
    session.app.show_tasks_for_test(vec![ncrs_monitor::TaskRow {
        pid: 4_321,
        name: "backup".to_owned(),
        command: "backup --all".to_owned(),
        ..ncrs_monitor::TaskRow::default()
    }]);
    session.settle();
    tap_option(&mut session);
    assert!(session.app.monitor_for_test().menu_is_open(), "no menu");
    assert!(
        !session.app.context_menu_is_open(),
        "the panel under the page opened a menu"
    );
    // Kill is the first entry; Copy command line is next.
    session.press(Key::Named(Named::ArrowDown));
    session.press(Key::Named(Named::Enter));
    session.settle();
    assert_eq!(
        session
            .widgets
            .clipboard
            .content
            .clone()
            .unwrap_or_default(),
        "backup --all"
    );
}

#[cfg(not(feature = "sandbox"))]
#[test]
fn a_second_option_tap_closes_the_menu() {
    let (_dir, mut session) = open_page("monitor-tap-twice");
    tap_option(&mut session);
    assert!(session.app.monitor_for_test().menu_is_open());
    tap_option(&mut session);
    assert!(!session.app.monitor_for_test().menu_is_open());
}

#[cfg(not(feature = "sandbox"))]
#[test]
fn an_option_tap_with_the_filter_in_use_opens_nothing() {
    let (_dir, mut session) = open_page("monitor-tap-filter");
    focus_filter_and_type(&mut session, "x");
    tap_option(&mut session);
    assert!(!session.app.monitor_for_test().menu_is_open());
    assert!(!session.app.context_menu_is_open());
}

#[test]
fn an_option_tap_over_the_command_list_opens_nothing() {
    let (_dir, mut session) = open_page("monitor-tap-palette");
    session.press(Key::Named(Named::F1));
    assert!(session.app.command_palette_for_test().is_some());
    tap_option(&mut session);
    assert!(!session.app.monitor_for_test().menu_is_open());
    assert!(session.app.command_palette_for_test().is_some());
}

#[cfg(not(feature = "sandbox"))]
#[test]
fn shift_f10_right_after_f12_opens_the_menu_on_the_first_row() {
    let (_dir, mut session) = open_page("monitor-shift-f10");
    session.press_with(Key::Named(Named::F10), Modifiers::SHIFT);
    assert!(session.app.monitor_for_test().menu_is_open());
    assert!(!session.app.context_menu_is_open());
}

#[test]
fn the_page_opens_with_the_cursor_on_row_zero_and_a_tick_does_not_move_it() {
    let (_dir, mut session) = open_page("monitor-row-zero");
    let monitor = session.app.monitor_for_test();
    assert_eq!(monitor.cursor_index(), 0);
    assert_eq!(monitor.window.offset(monitor.list.rows.len(), 1), 0);

    session.send(Message::Monitor(MonitorMessage::Tick));
    session.settle();
    let measured = session.app.monitor_for_test();
    assert!(measured.snapshot().is_some());
    assert_eq!(measured.cursor_index(), 0, "a measurement moved the cursor");
    assert_eq!(
        measured.window.offset(measured.list.rows.len(), 1),
        0,
        "a measurement scrolled the list"
    );
}

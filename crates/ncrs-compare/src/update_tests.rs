use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use ncrs_core::{CompareMark, CompareMarks, FileEntry, PanelSide};
use ncrs_fs::remote::session::Pool;
use ncrs_fs::remote::KnownHostsFiles;
use ncrs_i18n::Language;
use ncrs_ui_kit::confirm::ConfirmFocus;
use ncrs_ui_kit::page::test_support::Rig;

use crate::action::Action;
use crate::core::{Compared, Direction};
use crate::ctx::Ctx;
use crate::keys::{bar_key, dialog_key};
use crate::message::Message;
use crate::scan::ScanError;
use crate::state::{Choice, Compare, Line};
use crate::update::{update, COPY_ROWS, DELETE_ROWS};

fn pool() -> Arc<Pool> {
    Arc::new(Pool::over_tcp(KnownHostsFiles::default()))
}

fn run(compare: &mut Compare, message: Message, left: &Path, right: &Path) -> Vec<Action> {
    let pool = pool();
    let ctx = Ctx {
        lang: Language::English,
        pool: &pool,
        left,
        right,
        blocking_overlay_open: false,
    };
    update(compare, message, &ctx).1
}

/// Presses `chords` as the app sends them, over the panels of `LEFT` and `RIGHT`.
#[track_caller]
fn press(compare: &mut Compare, chords: &str) -> Vec<Action> {
    let mut rig = Rig {
        state: std::mem::take(compare),
        ctx: (),
        key: |compare: &Compare, _ctx, key, held| {
            if compare.dialog_is_open() {
                dialog_key(key, held)
            } else {
                bar_key(key, held)
            }
        },
        update: |compare, message, _ctx| run(compare, message, Path::new(LEFT), Path::new(RIGHT)),
        answers: |_| None,
    };
    let actions = rig.press(chords);
    *compare = rig.state;
    actions
}

fn send(compare: &mut Compare, message: Message) -> Vec<Action> {
    run(compare, message, Path::new(LEFT), Path::new(RIGHT))
}

fn cursor(compare: &Compare) -> Option<Line> {
    let stops = compare.stops();
    compare.list.cursor(&stops).map(|stop| stop.key)
}

const LEFT: &str = "/scans/left";
const RIGHT: &str = "/scans/right";

fn entry(side: &str, name: &str) -> FileEntry {
    let mut entry = FileEntry::parent(Path::new("/"));
    entry.name = OsString::from(name);
    entry.path = PathBuf::from(side).join(name);
    entry.is_parent = false;
    entry.is_dir = false;
    entry.size = 7;
    entry
}

fn compared() -> Compared {
    let name = |text: &str| OsString::from(text);
    Compared {
        left: CompareMarks::from([
            (name("new.pdf"), CompareMark::OnlyHere),
            (name("same.pdf"), CompareMark::Same),
        ]),
        right: CompareMarks::from([
            (name("old.pdf"), CompareMark::OnlyHere),
            (name("same.pdf"), CompareMark::Same),
        ]),
        left_rows: vec![entry(LEFT, "new.pdf"), entry(LEFT, "same.pdf")],
        right_rows: vec![entry(RIGHT, "old.pdf"), entry(RIGHT, "same.pdf")],
        left_folder: PathBuf::from(LEFT),
        right_folder: PathBuf::from(RIGHT),
        ..Compared::default()
    }
}

/// `copies` files that are only on the left and `deletions` that are only on the right.
fn compared_with(copies: usize, deletions: usize) -> Compared {
    let entries = |side: &str, count: usize| -> Vec<FileEntry> {
        let names = (0..count).map(|at| format!("{at:02}.pdf"));
        names.map(|name| entry(side, &name)).collect()
    };
    let only_here = |rows: &[FileEntry]| -> CompareMarks {
        rows.iter()
            .map(|row| (row.name.clone(), CompareMark::OnlyHere))
            .collect()
    };
    let (left_rows, right_rows) = (entries(LEFT, copies), entries(RIGHT, deletions));
    Compared {
        left: only_here(&left_rows),
        right: only_here(&right_rows),
        left_rows,
        right_rows,
        left_folder: PathBuf::from(LEFT),
        right_folder: PathBuf::from(RIGHT),
        ..Compared::default()
    }
}

/// A comparison of `LEFT` and `RIGHT` that has its result.
fn finished_comparison() -> Compare {
    finished_with(compared())
}

fn finished_with(result: Compared) -> Compare {
    let mut compare = Compare::default();
    let (left, right) = (Path::new(LEFT), Path::new(RIGHT));
    run(&mut compare, Message::Open, left, right);
    run(&mut compare, Message::Confirm, left, right);
    let generation = compare.generation;
    run(
        &mut compare,
        Message::Finished {
            generation,
            result: Ok(Box::new(result)),
        },
        left,
        right,
    );
    compare
}

#[test]
fn the_start_dialog_opens_on_the_folders_of_the_panels_and_cancel_closes_it() {
    let mut compare = Compare::default();
    run(
        &mut compare,
        Message::Open,
        Path::new(LEFT),
        Path::new(RIGHT),
    );
    let folders = &compare.start.as_ref().unwrap().folders;
    assert_eq!(folders.left, Path::new(LEFT));
    assert_eq!(folders.right, Path::new(RIGHT));

    run(
        &mut compare,
        Message::Cancel,
        Path::new(LEFT),
        Path::new(RIGHT),
    );
    assert!(!compare.dialog_is_open());
    assert!(compare.run.is_none());
}

#[test]
fn the_choices_are_kept_for_the_next_time() {
    let mut compare = Compare::default();
    let (left, right) = (Path::new(LEFT), Path::new(RIGHT));
    run(&mut compare, Message::Open, left, right);
    press(&mut compare, "down down space up space");
    run(&mut compare, Message::Cancel, left, right);

    run(&mut compare, Message::Open, left, right);

    assert!(compare.choices.content);
    assert!(!compare.choices.date);
}

#[test]
fn the_marks_reach_the_panels_once_the_comparison_is_done() {
    let mut compare = Compare::default();
    let (left, right) = (Path::new(LEFT), Path::new(RIGHT));
    run(&mut compare, Message::Open, left, right);
    run(&mut compare, Message::Confirm, left, right);
    assert!(compare.run.is_some());
    assert!(compare.marks(PanelSide::Left).is_none());

    let generation = compare.generation;
    let actions = run(
        &mut compare,
        Message::Finished {
            generation,
            result: Ok(Box::new(compared())),
        },
        left,
        right,
    );

    assert!(actions.contains(&Action::MarksChanged));
    let marks = compare.marks(PanelSide::Left).unwrap();
    assert_eq!(
        marks.get(&OsString::from("new.pdf")),
        Some(&CompareMark::OnlyHere)
    );
}

#[test]
fn the_result_of_an_older_comparison_is_dropped() {
    let mut compare = Compare::default();
    let (left, right) = (Path::new(LEFT), Path::new(RIGHT));
    run(&mut compare, Message::Open, left, right);
    run(&mut compare, Message::Confirm, left, right);
    let first = compare.generation;
    run(&mut compare, Message::Open, left, right);
    run(&mut compare, Message::Confirm, left, right);
    assert_ne!(first, compare.generation);

    let actions = run(
        &mut compare,
        Message::Finished {
            generation: first,
            result: Ok(Box::new(compared())),
        },
        left,
        right,
    );

    assert!(compare.marks(PanelSide::Left).is_none());
    assert!(compare.run.is_some());
    assert!(actions.is_empty());
}

#[test]
fn a_comparison_that_could_not_read_a_folder_ends_with_the_error_and_no_marks() {
    let mut compare = Compare::default();
    let (left, right) = (Path::new(LEFT), Path::new(RIGHT));
    run(&mut compare, Message::Open, left, right);
    run(&mut compare, Message::Confirm, left, right);
    let generation = compare.generation;

    let actions = run(
        &mut compare,
        Message::Finished {
            generation,
            result: Err(ScanError::Failed("permission denied".to_owned())),
        },
        left,
        right,
    );

    assert!(compare.run.is_none());
    assert!(actions.iter().any(
        |action| matches!(action, Action::ShowError(text) if text.contains("permission denied"))
    ));
}

#[test]
fn a_refusal_by_the_disk_is_told_without_the_system_text() {
    let mut compare = Compare::default();
    let (left, right) = (Path::new(LEFT), Path::new(RIGHT));
    run(&mut compare, Message::Open, left, right);
    run(&mut compare, Message::Confirm, left, right);
    let generation = compare.generation;

    let actions = run(
        &mut compare,
        Message::Finished {
            generation,
            result: Err(ScanError::Io {
                kind: std::io::ErrorKind::PermissionDenied,
                text: "Permission denied (os error 13)".to_owned(),
            }),
        },
        left,
        right,
    );

    assert!(compare.run.is_none());
    assert!(actions
        .iter()
        .any(|action| matches!(action, Action::ShowError(text) if !text.contains("os error"))));
}

#[test]
fn done_stops_the_scan_and_takes_the_bar_away() {
    let mut compare = Compare::default();
    let (left, right) = (Path::new(LEFT), Path::new(RIGHT));
    run(&mut compare, Message::Open, left, right);
    run(&mut compare, Message::Confirm, left, right);
    let stop = Arc::clone(&compare.run.as_ref().unwrap().stop);

    let actions = run(&mut compare, Message::Done, left, right);

    assert!(compare.run.is_none());
    assert!(stop.load(std::sync::atomic::Ordering::Relaxed));
    assert!(actions.contains(&Action::MarksChanged));
}

#[test]
fn a_panel_that_leaves_its_folder_ends_the_comparison() {
    let mut compare = finished_comparison();

    let still_there = run(
        &mut compare,
        Message::PanelsChanged,
        Path::new(LEFT),
        Path::new(RIGHT),
    );
    assert!(still_there.is_empty());
    assert!(compare.run.is_some());

    let moved = run(
        &mut compare,
        Message::PanelsChanged,
        Path::new("/scans/left/2025"),
        Path::new(RIGHT),
    );
    assert!(compare.run.is_none());
    assert!(moved.contains(&Action::MarksChanged));
}

#[test]
fn only_differences_hides_the_rows_that_are_the_same() {
    let mut compare = finished_comparison();
    let (left, right) = (Path::new(LEFT), Path::new(RIGHT));
    assert!(compare.shows_row(PanelSide::Left, &entry(LEFT, "same.pdf")));

    run(&mut compare, Message::ToggleOnlyDifferences, left, right);

    assert!(!compare.shows_row(PanelSide::Left, &entry(LEFT, "same.pdf")));
    assert!(compare.shows_row(PanelSide::Left, &entry(LEFT, "new.pdf")));
    assert!(compare.shows_row(PanelSide::Right, &FileEntry::parent(Path::new("/"))));
}

#[test]
fn a_sync_copies_through_the_queue_and_deletes_nothing_unless_ticked() {
    let mut compare = finished_comparison();
    let (left, right) = (Path::new(LEFT), Path::new(RIGHT));
    run(
        &mut compare,
        Message::OpenSync(crate::core::Direction::ToRight),
        left,
        right,
    );
    assert!(!compare.sync.unwrap().delete);

    let actions = run(&mut compare, Message::Confirm, left, right);
    assert_eq!(
        actions,
        [Action::Copy {
            rows: vec![(PathBuf::from(LEFT).join("new.pdf"), PathBuf::from(RIGHT))],
        }]
    );

    let after_copies = run(
        &mut compare,
        Message::OpsIdle { completed: true },
        left,
        right,
    );
    assert!(
        after_copies
            .iter()
            .all(|action| !matches!(action, Action::Delete { .. })),
        "{after_copies:?}"
    );
    assert!(
        compare.run.as_ref().unwrap().result.is_none(),
        "compares again"
    );
}

#[test]
fn a_ticked_delete_is_asked_for_after_the_copies_through_the_delete_flow() {
    let mut compare = finished_comparison();
    let (left, right) = (Path::new(LEFT), Path::new(RIGHT));
    run(
        &mut compare,
        Message::OpenSync(crate::core::Direction::ToRight),
        left,
        right,
    );
    press(&mut compare, "space");
    let (_, plan) = compare.plan().unwrap();
    assert_eq!(plan.deletions.len(), 1);

    let copy = run(&mut compare, Message::Confirm, left, right);
    assert!(copy
        .iter()
        .all(|action| !matches!(action, Action::Delete { .. })));

    let after_copies = run(
        &mut compare,
        Message::OpsIdle { completed: true },
        left,
        right,
    );
    assert_eq!(
        after_copies,
        [Action::Delete {
            side: PanelSide::Right,
            sources: vec![PathBuf::from(RIGHT).join("old.pdf")],
        }]
    );

    let after_delete = run(
        &mut compare,
        Message::OpsIdle { completed: true },
        left,
        right,
    );
    assert!(after_delete.contains(&Action::MarksChanged));
    assert!(!compare.waits_for_ops());
}

#[test]
fn a_cancelled_or_failed_copy_does_not_go_on_to_delete() {
    let mut compare = finished_comparison();
    let (left, right) = (Path::new(LEFT), Path::new(RIGHT));
    run(
        &mut compare,
        Message::OpenSync(crate::core::Direction::ToRight),
        left,
        right,
    );
    press(&mut compare, "space");
    run(&mut compare, Message::Confirm, left, right);

    let after_copies = run(
        &mut compare,
        Message::OpsIdle { completed: false },
        left,
        right,
    );

    assert!(
        after_copies
            .iter()
            .all(|action| !matches!(action, Action::Delete { .. })),
        "{after_copies:?}"
    );
    assert!(!compare.waits_for_ops());
}

#[test]
fn the_delete_box_starts_unticked_every_time() {
    let mut compare = finished_comparison();
    let (left, right) = (Path::new(LEFT), Path::new(RIGHT));
    let to_right = Message::OpenSync(crate::core::Direction::ToRight);
    run(&mut compare, to_right.clone(), left, right);
    press(&mut compare, "space");
    run(&mut compare, Message::Cancel, left, right);

    run(&mut compare, to_right, left, right);

    assert!(!compare.sync.unwrap().delete);
}

fn start_dialog() -> Compare {
    let mut compare = Compare::default();
    send(&mut compare, Message::Open);
    compare
}

fn sync_dialog(result: Compared) -> Compare {
    let mut compare = finished_with(result);
    press(&mut compare, "cmd+right");
    assert!(compare.sync.is_some());
    compare
}

#[test]
fn space_ticks_the_choice_under_the_cursor_and_no_other() {
    let mut compare = start_dialog();
    let before = compare.choices;
    press(&mut compare, "down space");
    let expected = crate::core::Choices {
        date: !before.date,
        ..before
    };
    assert_eq!(compare.choices, expected);
    press(&mut compare, "end");
    assert_eq!(cursor(&compare), Some(Line::Choice(Choice::Subfolders)));
}

#[test]
fn a_click_on_a_choice_ticks_it_and_takes_the_cursor_along() {
    let mut compare = start_dialog();
    let before = compare.choices.content;
    send(
        &mut compare,
        Message::Pressed(Line::Choice(Choice::Content)),
    );
    assert_ne!(compare.choices.content, before);
    assert_eq!(cursor(&compare), Some(Line::Choice(Choice::Content)));
}

#[test]
fn enter_starts_the_comparison_and_cancel_starts_none() {
    let mut compare = start_dialog();
    press(&mut compare, "enter");
    assert!(compare.run.is_some() && !compare.dialog_is_open());
    for chords in ["tab enter", "esc"] {
        let mut compare = start_dialog();
        press(&mut compare, chords);
        assert!(!compare.dialog_is_open(), "{chords}");
        assert!(compare.run.is_none(), "{chords}");
    }
}

#[test]
fn enter_copies_as_long_as_nothing_is_deleted() {
    let mut compare = sync_dialog(compared());
    let actions = press(&mut compare, "enter");
    assert!(
        matches!(actions.as_slice(), [Action::Copy { .. }]),
        "{actions:?}"
    );
}

#[test]
fn enter_alone_deletes_nothing() {
    let mut compare = sync_dialog(compared());
    assert_eq!(press(&mut compare, "space enter"), []);
    assert!(!compare.dialog_is_open() && !compare.waits_for_ops());

    let mut compare = sync_dialog(compared());
    let actions = press(&mut compare, "space tab enter");
    assert!(
        matches!(actions.as_slice(), [Action::Copy { .. }]),
        "{actions:?}"
    );
    let after_copies = send(&mut compare, Message::OpsIdle { completed: true });
    assert!(
        matches!(after_copies.as_slice(), [Action::Delete { .. }]),
        "{after_copies:?}"
    );
}

#[test]
fn unticking_the_delete_box_goes_back_to_copy() {
    let mut compare = sync_dialog(compared());
    press(&mut compare, "space");
    let focus = |compare: &Compare| compare.sync.unwrap().question.focus();
    assert_eq!(focus(&compare), ConfirmFocus::Cancel);
    press(&mut compare, "space");
    assert_eq!(focus(&compare), ConfirmFocus::Confirm);
    assert!(compare.plan().unwrap().1.deletions.is_empty());
}

#[test]
fn the_lists_follow_the_cursor() {
    let (copies, deletions) = (30, 10);
    let mut compare = sync_dialog(compared_with(copies, deletions));
    let offsets = |compare: &Compare| {
        let sync = compare.sync.unwrap();
        (
            sync.copy_window.offset(copies, COPY_ROWS),
            sync.delete_window.offset(deletions, DELETE_ROWS),
        )
    };
    press(&mut compare, "space pagedown");
    assert_eq!(cursor(&compare), Some(Line::Copy(COPY_ROWS - 1)));
    assert_eq!(offsets(&compare), (0, 0));
    press(&mut compare, "down");
    assert_eq!(offsets(&compare), (1, 0));
    press(&mut compare, "end");
    assert_eq!(cursor(&compare), Some(Line::Deletion(deletions - 1)));
    assert_eq!(offsets(&compare), (1, deletions - DELETE_ROWS));
    press(&mut compare, "home");
    assert_eq!(cursor(&compare), Some(Line::Copy(0)));
    assert_eq!(offsets(&compare).0, 0);
}

#[test]
fn the_cursor_stays_in_the_dialog_when_its_deletion_goes() {
    let mut compare = sync_dialog(compared_with(30, 10));
    press(&mut compare, "space");
    send(&mut compare, Message::Pressed(Line::Deletion(3)));
    press(&mut compare, "space");
    assert_eq!(cursor(&compare), Some(Line::Copy(29)));
    let window = compare.sync.unwrap().copy_window;
    assert_eq!(window.offset(30, COPY_ROWS), 30 - COPY_ROWS);
}

#[test]
fn nothing_can_be_ticked_for_a_server() {
    let mut compare = finished_comparison();
    let server = PathBuf::from("sftp://nas.example/scans");
    compare.run.as_mut().unwrap().folders.right = server;
    press(&mut compare, "cmd+right space");
    let sync = compare.sync.unwrap();
    assert!(!sync.delete);
    assert_eq!(sync.question.focus(), ConfirmFocus::Confirm);
}

#[test]
fn every_control_of_the_bar_has_its_key() {
    let character = |letter: &str| Key::Character(letter.into());
    let sent = [
        (
            Key::Named(Named::ArrowRight),
            Message::OpenSync(Direction::ToRight),
        ),
        (
            Key::Named(Named::ArrowLeft),
            Message::OpenSync(Direction::ToLeft),
        ),
        (character("r"), Message::Again),
        (character("e"), Message::ToggleOnlyDifferences),
    ];
    for (key, message) in sent {
        assert_eq!(bar_key(&key, Modifiers::COMMAND), Some(message));
        assert_eq!(bar_key(&key, Modifiers::empty()), None, "{key:?}");
    }
    let escape = Key::Named(Named::Escape);
    assert_eq!(bar_key(&escape, Modifiers::empty()), Some(Message::Done));
    assert_eq!(bar_key(&escape, Modifiers::SHIFT), None);
    assert_eq!(bar_key(&character("x"), Modifiers::COMMAND), None);
}

#[test]
fn the_keys_of_the_bar_do_only_what_its_buttons_would() {
    let mut reading = start_dialog();
    press(&mut reading, "enter");
    let mut waiting = sync_dialog(compared());
    press(&mut waiting, "enter");
    for compare in [&mut reading, &mut waiting] {
        let generation = compare.generation;
        assert_eq!(press(compare, "cmd+r cmd+right cmd+left"), []);
        assert_eq!(compare.generation, generation);
        assert!(!compare.dialog_is_open());
    }

    let mut nothing_to_copy = finished_with(compared_with(0, 3));
    press(&mut nothing_to_copy, "cmd+right");
    assert!(!nothing_to_copy.dialog_is_open());
    press(&mut nothing_to_copy, "cmd+left");
    assert!(nothing_to_copy.dialog_is_open());
}

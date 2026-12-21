use std::path::{Path, PathBuf};

use super::*;
use crate::source_identity::QueuedIdentities;
use crate::state::{ArchiveWrite, ArchiveWriteKind};
use crate::test_support::with_ctx;
use crate::waiting::{start_next_waiting, Waiting};
use ncrs_core::PanelSide;

fn unpack(name: &str) -> Waiting {
    Waiting::Extract {
        archives: vec![PathBuf::from(name)],
        side: PanelSide::Left,
        identities: QueuedIdentities::known(Vec::new()),
    }
}

fn running() -> Option<ArchiveWrite> {
    Some(ArchiveWrite {
        side: PanelSide::Left,
        archive: PathBuf::from("/x/running.zip"),
        what: ArchiveWriteKind::CopyIn,
    })
}

fn queue_of(names: &[&str]) -> Ops {
    let mut ops = Ops {
        archive_write: running(),
        ..Ops::default()
    };
    ops.waiting.extend(names.iter().map(|name| unpack(name)));
    send(&mut ops, QueueMessage::Open);
    ops
}

fn send(ops: &mut Ops, message: QueueMessage) -> Vec<Action> {
    with_ctx(false, |ctx| update_queue(ops, message, ctx)).1
}

fn order(ops: &Ops) -> Vec<&Path> {
    ops.waiting
        .iter()
        .filter_map(|job| match job {
            Waiting::Extract { archives, .. } => archives.first().map(PathBuf::as_path),
            _ => None,
        })
        .collect()
}

fn cursor(ops: &Ops) -> usize {
    ops.queue_mask.unwrap().cursor
}

#[test]
fn a_job_moves_up_and_the_cursor_goes_with_it() {
    let mut ops = queue_of(&["a", "b", "c"]);
    send(&mut ops, QueueMessage::Last);
    send(&mut ops, QueueMessage::Shift(-1));
    assert_eq!(
        order(&ops),
        [Path::new("a"), Path::new("c"), Path::new("b")]
    );
    assert_eq!(cursor(&ops), 2);
}

#[test]
fn no_job_moves_past_the_ends_or_before_the_running_one() {
    let mut ops = queue_of(&["a", "b"]);
    send(&mut ops, QueueMessage::Shift(-1));
    send(&mut ops, QueueMessage::First);
    send(&mut ops, QueueMessage::Shift(1));
    send(&mut ops, QueueMessage::Last);
    send(&mut ops, QueueMessage::Shift(1));
    assert_eq!(order(&ops), [Path::new("a"), Path::new("b")]);
}

#[test]
fn removing_takes_out_the_selected_job_and_leaves_the_running_one() {
    let mut ops = queue_of(&["a", "b"]);
    send(&mut ops, QueueMessage::Move(1));
    assert!(send(&mut ops, QueueMessage::Remove).is_empty());
    assert_eq!(order(&ops), [Path::new("a")]);
    assert_eq!(cursor(&ops), 1);
    assert!(ops.archive_write.is_some());
}

#[test]
fn removing_on_the_running_job_stops_it_and_keeps_the_waiting_ones() {
    let mut ops = queue_of(&["a"]);
    send(&mut ops, QueueMessage::First);
    let asked = send(&mut ops, QueueMessage::Remove);
    assert!(matches!(asked.as_slice(), [Action::AbortJob]));
    assert_eq!(order(&ops), [Path::new("a")]);
}

#[test]
fn emptying_the_queue_never_stops_the_running_job() {
    let mut ops = queue_of(&["a", "b"]);
    for _press in 0..4 {
        assert!(send(&mut ops, QueueMessage::Remove).is_empty());
    }
    assert!(ops.waiting.is_empty());
    send(&mut ops, QueueMessage::Move(-1));
    let asked = send(&mut ops, QueueMessage::Remove);
    assert!(
        matches!(asked.as_slice(), [Action::AbortJob]),
        "only once the running job is selected"
    );
}

#[tokio::test]
async fn the_cursor_stays_on_its_job_when_the_queue_moves_on() {
    let mut ops = queue_of(&["a", "b", "c"]);
    send(&mut ops, QueueMessage::Select(2));
    ops.archive_write = None;
    drop(with_ctx(false, |ctx| start_next_waiting(&mut ops, ctx)));
    assert_eq!(order(&ops), [Path::new("b"), Path::new("c")]);
    assert_eq!(cursor(&ops), 1, "still on b");
}

#[tokio::test]
async fn a_cursor_on_the_ended_running_job_selects_nothing_when_the_queue_moves_on() {
    let mut ops = queue_of(&["a", "b"]);
    send(&mut ops, QueueMessage::First);
    ops.archive_write = None;
    drop(with_ctx(false, |ctx| start_next_waiting(&mut ops, ctx)));
    assert_eq!(order(&ops), [Path::new("b")]);
    assert!(ops.starting.is_some(), "the next job is being checked");

    let asked = send(&mut ops, QueueMessage::Remove);

    assert!(
        !asked
            .iter()
            .any(|action| matches!(action, Action::AbortJob)),
        "the job that just started was never selected"
    );
    assert_eq!(order(&ops), [Path::new("b")], "no waiting job went either");
}

#[tokio::test]
async fn continue_only_works_while_the_queue_is_held() {
    let mut ops = queue_of(&["a"]);
    ops.archive_write = None;
    assert!(send(&mut ops, QueueMessage::Continue).is_empty());
    assert_eq!(
        ops.waiting.len(),
        1,
        "a queue that is not held is untouched"
    );

    ops.queue_paused = true;
    send(&mut ops, QueueMessage::Continue);
    assert!(ops.waiting.is_empty());
    assert!(!ops.queue_paused);
}

#[test]
fn closing_the_mask_touches_no_job() {
    let mut ops = queue_of(&["a"]);
    assert!(send(&mut ops, QueueMessage::Close).is_empty());
    assert!(ops.queue_mask.is_none());
    assert_eq!(ops.waiting.len(), 1);
    assert!(ops.archive_write.is_some());
}

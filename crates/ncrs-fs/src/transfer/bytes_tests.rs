use super::*;
use crate::archive::fixtures::{noise, scratch, Recorder};

const MIB: u64 = 1 << 20;

fn ticks_of(receiver: &mut mpsc::UnboundedReceiver<Tick>) -> Vec<Tick> {
    std::iter::from_fn(|| receiver.try_recv().ok()).collect()
}

#[test]
fn copying_one_big_file_reports_every_block_and_ends_on_the_full_size() {
    let dir = scratch("copy-bytes");
    let (src, dst) = (dir.path().join("src"), dir.path().join("dst"));
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(&dst).unwrap();
    let data = noise(5 * MIB as usize + 123);
    std::fs::write(src.join("big.bin"), &data).unwrap();
    let mut recorder = Recorder::default();

    run_with(
        &src.join("big.bin"),
        &dst,
        ncrs_core::TransferKind::Copy,
        OnConflict::Fail,
        &mut recorder,
    )
    .unwrap();

    assert_eq!(recorder.known, [data.len() as u64]);
    assert_eq!(recorder.wrote, data.len() as u64);
    assert!(recorder.writes >= 5, "{} reports", recorder.writes);
    assert_eq!(std::fs::read(dst.join("big.bin")).unwrap(), data);
}

#[test]
fn the_bar_climbs_block_by_block_and_the_last_tick_is_the_full_total() {
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let mut reporting = Reporting::new(&sender);
    reporting.bytes_known(4 * MIB);

    for _ in 0..4 {
        reporting.wrote(MIB).unwrap();
    }

    let ticks = ticks_of(&mut receiver);
    assert_eq!(ticks.first().map(|tick| tick.bytes_done), Some(MIB));
    let last = ticks.last().unwrap();
    assert_eq!((last.bytes_done, last.bytes_total), (4 * MIB, 4 * MIB));
    assert!(ticks.is_sorted_by_key(|tick| tick.bytes_done));
}

#[test]
fn a_second_run_adds_to_the_total_instead_of_resetting_it() {
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let mut reporting = Reporting::new(&sender);
    reporting.bytes_known(2 * MIB);
    reporting.wrote(2 * MIB).unwrap();
    reporting.bytes_known(3 * MIB);
    reporting.wrote(3 * MIB).unwrap();

    let ticks = ticks_of(&mut receiver);
    assert!(ticks.iter().all(|tick| tick.bytes_done <= tick.bytes_total));
    let last = ticks.last().unwrap();
    assert_eq!((last.bytes_done, last.bytes_total), (5 * MIB, 5 * MIB));
}

#[test]
fn a_size_that_was_too_small_never_puts_the_bar_past_full() {
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let mut reporting = Reporting::new(&sender);
    reporting.bytes_known(MIB);
    reporting.wrote(2 * MIB).unwrap();

    let ticks = ticks_of(&mut receiver);
    assert!(ticks.iter().all(|tick| tick.bytes_done <= tick.bytes_total));
}

#[test]
fn each_run_of_a_batch_adds_its_items_even_when_the_counts_are_equal() {
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let mut reporting = Reporting::new(&sender);
    for _archive in 0..2 {
        reporting.bytes_known(0);
        reporting.advanced(1, 1).unwrap();
    }

    let ticks = ticks_of(&mut receiver);
    assert!(ticks.is_sorted_by_key(|tick| tick.done));
    let last = ticks.last().unwrap();
    assert_eq!((last.done, last.total), (2, 2));
}

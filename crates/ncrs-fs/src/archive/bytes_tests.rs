//! Unpacking reports bytes: from the archive's own list of sizes, in every
//! format, and across a batch of archives unpacked one after the other.

use std::path::Path;

use tokio::sync::mpsc;

use super::fixtures::{noise, scratch, write_archive, Item, Recorder, ALL_FORMATS};
use super::{copy_out, extract_here};
use crate::transfer::{OnConflict, Reporting, Tick};

const MIB: u64 = 1 << 20;

#[test]
fn unpacking_one_big_file_reports_bytes_all_the_way_in_every_format() {
    let size = 3 * MIB + 5;
    for (file, _) in ALL_FORMATS {
        let dir = scratch("copy-out-bytes");
        let archive = dir.path().join(file);
        write_archive(
            &archive,
            &[
                Item::File("big.bin", &noise(usize::try_from(size).unwrap())),
                Item::File("other.txt", b"not asked for"),
            ],
        );
        let out = dir.path().join("out");
        std::fs::create_dir(&out).unwrap();
        let mut recorder = Recorder::default();

        copy_out(
            &archive.join("big.bin"),
            &out,
            &mut recorder,
            OnConflict::Fail,
        )
        .unwrap();

        assert_eq!(recorder.known, [size], "{file}");
        assert_eq!(recorder.wrote, size, "{file}");
        assert!(recorder.writes >= 3, "{file}: {}", recorder.writes);
        assert_eq!(recorder.current, [("big.bin".to_owned(), size)], "{file}");
    }
}

fn archive_with_three_entries(dir: &Path, name: &str, big: usize) -> u64 {
    write_archive(
        &dir.join(name),
        &[
            Item::File("pack/a.bin", &noise(big)),
            Item::File("pack/b.txt", b"b"),
            Item::File("pack/sub/c.txt", b"cc"),
        ],
    );
    big as u64 + 3
}

#[test]
fn unpacking_two_archives_here_never_moves_the_bar_back_or_past_full() {
    for (first, second) in [("one.zip", "two.tar.gz"), ("one.7z", "two.tar")] {
        let dir = scratch("here-bytes");
        let a = archive_with_three_entries(dir.path(), first, 2 * MIB as usize + 11);
        let b = archive_with_three_entries(dir.path(), second, MIB as usize + 3);
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let mut reporting = Reporting::new(&sender);

        extract_here(&dir.path().join(first), &mut reporting).unwrap();
        extract_here(&dir.path().join(second), &mut reporting).unwrap();

        let ticks: Vec<Tick> = std::iter::from_fn(|| receiver.try_recv().ok()).collect();
        assert!(ticks.len() >= 2, "{first}");
        assert!(
            ticks.is_sorted_by_key(|tick| tick.bytes_done),
            "{first}: bytes back"
        );
        assert!(
            ticks.is_sorted_by_key(|tick| tick.done),
            "{first}: count back"
        );
        assert!(
            ticks.iter().all(|tick| tick.bytes_done <= tick.bytes_total),
            "{first}: past full"
        );
        let last = ticks.last().unwrap();
        assert_eq!(
            (last.bytes_done, last.bytes_total),
            (a + b, a + b),
            "{first}"
        );
    }
}

//! Packing and rewriting report their bytes while a file is being read.

use super::*;
use crate::archive::fixtures::{noise, scratch, write_archive, Item, Recorder, ALL_FORMATS};

const MIB: u64 = 1 << 20;
const FORMATS: [&str; 5] = ["zip", "tar", "tar.gz", "tar.zst", "7z"];

fn big_file(dir: &Path, len: u64) -> PathBuf {
    let path = dir.join("big.bin");
    std::fs::write(&path, noise(usize::try_from(len).unwrap())).unwrap();
    path
}

#[test]
fn packing_one_big_file_reports_bytes_all_the_way_in_every_format() {
    let size = 3 * MIB + 77;
    for extension in FORMATS {
        let dir = scratch("pack-bytes");
        let source = big_file(dir.path(), size);
        let archive = dir.path().join(format!("out.{extension}"));
        let mut recorder = Recorder::default();

        pack(&[source], &archive, &mut recorder).unwrap();

        assert_eq!(recorder.known, [size], "{extension}");
        assert_eq!(recorder.wrote, size, "{extension}");
        assert!(recorder.writes >= 3, "{extension}: {}", recorder.writes);
        assert_eq!(
            recorder.current,
            [("big.bin".to_owned(), size)],
            "{extension}"
        );
    }
}

#[test]
fn a_folder_counts_the_sizes_of_all_its_files() {
    let dir = scratch("pack-folder-bytes");
    let folder = dir.path().join("album");
    std::fs::create_dir_all(folder.join("sub")).unwrap();
    std::fs::write(folder.join("a.bin"), noise(1000)).unwrap();
    std::fs::write(folder.join("sub/b.bin"), noise(MIB as usize + 5)).unwrap();
    let mut recorder = Recorder::default();

    pack(&[folder], &dir.path().join("album.zip"), &mut recorder).unwrap();

    assert_eq!(recorder.known, [1000 + MIB + 5]);
    assert_eq!(recorder.wrote, 1000 + MIB + 5);
}

#[test]
fn cancelling_in_the_middle_of_a_big_file_stops_within_a_block_and_leaves_nothing() {
    let size = 6 * MIB;
    for extension in FORMATS {
        let dir = scratch("pack-cancel");
        let source = big_file(dir.path(), size);
        let archive = dir.path().join(format!("out.{extension}"));
        let mut recorder = Recorder {
            cancel_after: Some(2 * MIB),
            ..Recorder::default()
        };

        let err = pack(&[source], &archive, &mut recorder).unwrap_err();

        assert!(err.to_string().contains("cancelled"), "{extension}: {err}");
        assert!(recorder.wrote < size, "{extension}: {}", recorder.wrote);
        assert!(!archive.exists(), "{extension}");
        let names: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, ["big.bin"], "{extension}");
    }
}

#[test]
fn adding_to_an_archive_counts_the_kept_entries_too() {
    for (file, _) in ALL_FORMATS {
        let dir = scratch("add-bytes");
        let archive = dir.path().join(file);
        let old = noise(2 * MIB as usize);
        write_archive(&archive, &[Item::File("old.bin", &old), Item::Dir("d")]);
        let source = big_file(dir.path(), MIB + 9);
        let mut recorder = Recorder::default();

        add(&archive, &[], &[source], OnConflict::Fail, &mut recorder).unwrap();

        let all = 3 * MIB + 9;
        assert_eq!(recorder.known, [all], "{file}");
        assert_eq!(recorder.wrote, all, "{file}");
    }
}

#[test]
fn deleting_from_an_archive_still_ends_on_the_full_size() {
    for (file, _) in ALL_FORMATS {
        let dir = scratch("delete-bytes");
        let archive = dir.path().join(file);
        let one = noise(MIB as usize + 1);
        let two = noise(MIB as usize + 2);
        write_archive(
            &archive,
            &[Item::File("one.bin", &one), Item::File("two.bin", &two)],
        );
        let mut recorder = Recorder::default();

        delete(&archive, &[vec!["one.bin".to_owned()]], &mut recorder).unwrap();

        assert_eq!(recorder.known, [2 * MIB + 3], "{file}");
        assert_eq!(recorder.wrote, 2 * MIB + 3, "{file}");
    }
}

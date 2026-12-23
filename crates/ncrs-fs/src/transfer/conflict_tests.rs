use super::*;
use std::fs;
use std::time::SystemTime;

fn scratch() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("ncrs-conflict-")
        .tempdir()
        .expect("a scratch directory")
}

fn write_dated(path: &Path, content: &str, seconds_after_epoch: u64) {
    fs::write(path, content).unwrap();
    let file = fs::File::options().write(true).open(path).unwrap();
    file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds_after_epoch))
        .unwrap();
}

#[test]
fn keep_both_puts_the_new_file_beside_the_old_one() {
    let dir = scratch();
    let (src, dst) = (dir.path().join("src"), dir.path().join("dst"));
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(&dst).unwrap();
    fs::write(src.join("a.txt"), "new").unwrap();
    fs::write(dst.join("a.txt"), "old").unwrap();
    fs::write(dst.join("a (2).txt"), "older").unwrap();

    run(
        &src.join("a.txt"),
        &dst,
        ncrs_core::TransferKind::Copy,
        OnConflict::KeepBoth,
    )
    .unwrap();

    assert_eq!(fs::read_to_string(dst.join("a.txt")).unwrap(), "old");
    assert_eq!(fs::read_to_string(dst.join("a (2).txt")).unwrap(), "older");
    assert_eq!(fs::read_to_string(dst.join("a (3).txt")).unwrap(), "new");
}

#[test]
fn keep_both_numbers_a_folder_too() {
    let dir = scratch();
    let (src, dst) = (dir.path().join("src"), dir.path().join("dst"));
    fs::create_dir_all(src.join("Strand")).unwrap();
    fs::create_dir_all(dst.join("Strand")).unwrap();
    fs::write(src.join("Strand/x.jpg"), "x").unwrap();

    run(
        &src.join("Strand"),
        &dst,
        ncrs_core::TransferKind::Copy,
        OnConflict::KeepBoth,
    )
    .unwrap();

    assert!(dst.join("Strand (2)/x.jpg").is_file());
    assert!(!dst.join("Strand/x.jpg").exists());
}

#[test]
fn only_newer_replaces_a_file_when_the_source_is_newer() {
    let dir = scratch();
    let (src, dst) = (dir.path().join("src"), dir.path().join("dst"));
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(&dst).unwrap();
    write_dated(&src.join("new.txt"), "fresh", 2_000);
    write_dated(&dst.join("new.txt"), "stale", 1_000);
    write_dated(&src.join("old.txt"), "stale", 1_000);
    write_dated(&dst.join("old.txt"), "fresh", 2_000);
    write_dated(&src.join("same.txt"), "src", 1_000);
    write_dated(&dst.join("same.txt"), "dst", 1_000);

    for name in ["new.txt", "old.txt", "same.txt"] {
        run(
            &src.join(name),
            &dst,
            ncrs_core::TransferKind::Copy,
            OnConflict::OverwriteIfNewer,
        )
        .unwrap();
    }

    assert_eq!(fs::read_to_string(dst.join("new.txt")).unwrap(), "fresh");
    assert_eq!(fs::read_to_string(dst.join("old.txt")).unwrap(), "fresh");
    assert_eq!(fs::read_to_string(dst.join("same.txt")).unwrap(), "dst");
}

#[test]
fn only_newer_merges_a_folder_and_replaces_only_the_newer_files() {
    let dir = scratch();
    let (src, dst) = (dir.path().join("src"), dir.path().join("dst"));
    fs::create_dir_all(src.join("d")).unwrap();
    fs::create_dir_all(dst.join("d")).unwrap();
    write_dated(&src.join("d/newer.txt"), "fresh", 2_000);
    write_dated(&dst.join("d/newer.txt"), "stale", 1_000);
    write_dated(&src.join("d/older.txt"), "stale", 1_000);
    write_dated(&dst.join("d/older.txt"), "fresh", 2_000);
    write_dated(&src.join("d/added.txt"), "added", 1_000);
    write_dated(&dst.join("d/only_here.txt"), "mine", 1_000);

    run(
        &src.join("d"),
        &dst,
        ncrs_core::TransferKind::Copy,
        OnConflict::OverwriteIfNewer,
    )
    .unwrap();

    let read = |name: &str| fs::read_to_string(dst.join("d").join(name)).unwrap();
    assert_eq!(read("newer.txt"), "fresh");
    assert_eq!(read("older.txt"), "fresh");
    assert_eq!(read("added.txt"), "added");
    assert_eq!(read("only_here.txt"), "mine");
}

#[test]
fn a_move_that_leaves_an_older_file_behind_keeps_it_in_the_source() {
    let dir = scratch();
    let (src, dst) = (dir.path().join("src"), dir.path().join("dst"));
    fs::create_dir_all(src.join("d")).unwrap();
    fs::create_dir_all(dst.join("d")).unwrap();
    write_dated(&src.join("d/older.txt"), "stale", 1_000);
    write_dated(&dst.join("d/older.txt"), "fresh", 2_000);

    run(
        &src.join("d"),
        &dst,
        ncrs_core::TransferKind::Move,
        OnConflict::OverwriteIfNewer,
    )
    .unwrap();

    assert_eq!(
        fs::read_to_string(src.join("d/older.txt")).unwrap(),
        "stale"
    );
    assert_eq!(
        fs::read_to_string(dst.join("d/older.txt")).unwrap(),
        "fresh"
    );
}

#[test]
fn a_report_carries_bytes_name_and_what_was_left_out() {
    let dir = scratch();
    let (src, dst) = (dir.path().join("src"), dir.path().join("dst"));
    fs::create_dir_all(src.join("sub")).unwrap();
    fs::create_dir_all(&dst).unwrap();
    fs::write(src.join("sub/big.bin"), vec![7; 3000]).unwrap();

    let (tx, mut rx) = mpsc::unbounded_channel();
    run_with(
        &src,
        &dst,
        ncrs_core::TransferKind::Copy,
        OnConflict::Fail,
        &mut Reporting::new(&tx),
    )
    .unwrap();

    let ticks: Vec<Tick> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
    let last = ticks.last().expect("ticks");
    assert_eq!(last.bytes_total, 3000);
    assert_eq!(last.bytes_done, 3000);
    assert_eq!(last.current, Some(("sub/big.bin".to_owned(), 3000)));
    assert_eq!(last.left_out, 0);
}

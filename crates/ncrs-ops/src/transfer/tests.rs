use super::*;

fn never() -> AtomicBool {
    AtomicBool::new(false)
}

fn write(path: &Path, bytes: usize) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, vec![b'x'; bytes]).unwrap();
}

#[test]
fn the_scan_counts_files_folders_and_bytes() {
    let root = tempfile::tempdir().unwrap();
    write(&root.path().join("tree/a.txt"), 10);
    write(&root.path().join("tree/deep/b.txt"), 5);
    write(&root.path().join("loose.txt"), 1);
    let sources = vec![root.path().join("tree"), root.path().join("loose.txt")];

    let found = scan(&sources, &never());

    assert_eq!(
        found,
        Scan {
            files: 3,
            folders: 2,
            bytes: 16,
            largest: 10,
            unreadable: 0
        }
    );
}

#[cfg(unix)]
#[test]
fn the_scan_does_not_follow_a_link_and_counts_it_as_one_file() {
    let root = tempfile::tempdir().unwrap();
    write(&root.path().join("elsewhere/big.bin"), 1000);
    write(&root.path().join("tree/small.txt"), 1);
    std::os::unix::fs::symlink(root.path().join("elsewhere"), root.path().join("tree/link"))
        .unwrap();
    let link_size = std::fs::symlink_metadata(root.path().join("tree/link"))
        .unwrap()
        .len();

    let found = scan(&[root.path().join("tree")], &never());

    assert_eq!(found.files, 2, "the small file and the link itself");
    assert_eq!(found.folders, 1, "the folder behind the link was entered");
    assert_eq!(found.bytes, 1 + link_size);
}

#[cfg(unix)]
#[test]
fn the_scan_counts_what_it_cannot_read() {
    use std::os::unix::fs::PermissionsExt as _;
    let root = tempfile::tempdir().unwrap();
    write(&root.path().join("tree/sealed/inside.txt"), 3);
    let sealed = root.path().join("tree/sealed");
    std::fs::set_permissions(&sealed, std::fs::Permissions::from_mode(0o000)).unwrap();
    // Whoever may read it anyway (root) cannot show the case.
    let can_still_read = std::fs::read_dir(&sealed).is_ok();

    let found = scan(&[root.path().join("tree")], &never());
    std::fs::set_permissions(&sealed, std::fs::Permissions::from_mode(0o755)).unwrap();

    if can_still_read {
        eprintln!(
            "permissions do not stop this user; counting unreadable entries is covered by \
             a_vanished_source_is_unreadable_not_a_panic"
        );
        return;
    }
    assert_eq!(found.unreadable, 1);
    assert_eq!(found.folders, 2, "the sealed folder itself still counts");
    assert_eq!(found.files, 0);
}

#[test]
fn a_vanished_source_is_unreadable_not_a_panic() {
    let root = tempfile::tempdir().unwrap();

    let found = scan(&[root.path().join("gone")], &never());

    assert_eq!(found.unreadable, 1);
    assert_eq!(found.files + found.folders, 0);
}

#[test]
fn a_stopped_scan_returns_what_it_has() {
    let root = tempfile::tempdir().unwrap();
    write(&root.path().join("a.txt"), 1);

    let found = scan(&[root.path().join("a.txt")], &AtomicBool::new(true));

    assert_eq!(found, Scan::default());
}

#[test]
fn conflicts_are_the_top_level_names_the_target_has() {
    let root = tempfile::tempdir().unwrap();
    write(&root.path().join("from/a.txt"), 1);
    write(&root.path().join("from/b.txt"), 1);
    write(&root.path().join("from/dir/inner.txt"), 1);
    write(&root.path().join("to/a.txt"), 2);
    // A folder of the same name is in the way too, and what is inside the
    // source folder is nobody's business.
    write(&root.path().join("to/dir/other.txt"), 2);
    let sources = vec![
        root.path().join("from/a.txt"),
        root.path().join("from/b.txt"),
        root.path().join("from/dir"),
    ];

    let count = find_taken(&sources, &root.path().join("to"), &never()).0;

    assert_eq!(count, 2);
}

#[cfg(unix)]
#[test]
fn a_dangling_link_in_the_target_is_a_taken_name() {
    let root = tempfile::tempdir().unwrap();
    write(&root.path().join("from/a.txt"), 1);
    std::fs::create_dir_all(root.path().join("to")).unwrap();
    std::os::unix::fs::symlink(root.path().join("nowhere"), root.path().join("to/a.txt")).unwrap();

    let count = find_taken(
        &[root.path().join("from/a.txt")],
        &root.path().join("to"),
        &never(),
    )
    .0;

    assert_eq!(count, 1);
}

#[test]
fn a_missing_target_is_refused() {
    let root = tempfile::tempdir().unwrap();
    write(&root.path().join("from/a.txt"), 1);

    let result = validate(
        TransferKind::Copy,
        &[root.path().join("from/a.txt")],
        &root.path().join("nope"),
    );

    assert_eq!(result, Err(Refusal::Missing));
}

#[test]
fn a_source_folder_that_is_gone_is_not_blamed_on_the_target() {
    let root = tempfile::tempdir().unwrap();
    write(&root.path().join("from/a.txt"), 1);
    std::fs::create_dir_all(root.path().join("to")).unwrap();
    let source = root.path().join("from/a.txt");
    std::fs::remove_dir_all(root.path().join("from")).unwrap();

    let result = validate(TransferKind::Copy, &[source], &root.path().join("to"));

    assert_eq!(result, Err(Refusal::SourceGone));
}

#[test]
fn a_file_is_not_a_target() {
    let root = tempfile::tempdir().unwrap();
    write(&root.path().join("from/a.txt"), 1);
    write(&root.path().join("file.txt"), 1);

    let result = validate(
        TransferKind::Copy,
        &[root.path().join("from/a.txt")],
        &root.path().join("file.txt"),
    );

    assert_eq!(result, Err(Refusal::NotAFolder));
}

#[test]
fn the_folder_of_the_source_is_refused() {
    let root = tempfile::tempdir().unwrap();
    write(&root.path().join("from/a.txt"), 1);

    let result = validate(
        TransferKind::Copy,
        &[root.path().join("from/a.txt")],
        &root.path().join("from"),
    );

    assert_eq!(result, Err(Refusal::SameFolder));
}

#[test]
fn a_folder_cannot_go_into_itself_or_below_itself() {
    let root = tempfile::tempdir().unwrap();
    write(&root.path().join("from/tree/deep/x.txt"), 1);
    let sources = vec![root.path().join("from/tree")];

    assert_eq!(
        validate(TransferKind::Copy, &sources, &root.path().join("from/tree")),
        Err(Refusal::InsideSource)
    );
    assert_eq!(
        validate(
            TransferKind::Copy,
            &sources,
            &root.path().join("from/tree/deep")
        ),
        Err(Refusal::InsideSource)
    );
}

#[test]
fn dots_in_the_typed_target_do_not_get_past_the_check() {
    let root = tempfile::tempdir().unwrap();
    write(&root.path().join("from/tree/deep/x.txt"), 1);
    std::fs::create_dir_all(root.path().join("to")).unwrap();
    let sneaky = root.path().join("to/../from/tree/deep");

    let result = validate(
        TransferKind::Copy,
        &[root.path().join("from/tree")],
        &sneaky,
    );

    assert_eq!(result, Err(Refusal::InsideSource));
}

#[cfg(unix)]
#[test]
fn a_link_into_the_source_does_not_get_past_the_check() {
    let root = tempfile::tempdir().unwrap();
    write(&root.path().join("from/tree/deep/x.txt"), 1);
    std::fs::create_dir_all(root.path().join("to")).unwrap();
    std::os::unix::fs::symlink(
        root.path().join("from/tree/deep"),
        root.path().join("to/shortcut"),
    )
    .unwrap();

    let result = validate(
        TransferKind::Copy,
        &[root.path().join("from/tree")],
        &root.path().join("to/shortcut"),
    );

    assert_eq!(result, Err(Refusal::InsideSource));
}

#[cfg(unix)]
#[test]
fn a_selected_link_is_the_link_not_what_it_points_to() {
    let root = tempfile::tempdir().unwrap();
    write(&root.path().join("from/real/x.txt"), 1);
    std::os::unix::fs::symlink(root.path().join("from/real"), root.path().join("from/link"))
        .unwrap();

    let result = validate(
        TransferKind::Copy,
        &[root.path().join("from/link")],
        &root.path().join("from/real"),
    );

    assert_eq!(
        result,
        Ok(std::fs::canonicalize(root.path().join("from/real")).unwrap()),
        "copying a link copies the link, so its target folder is a fine place"
    );
}

#[test]
fn a_sibling_folder_is_accepted_and_resolved() {
    let root = tempfile::tempdir().unwrap();
    write(&root.path().join("from/tree/x.txt"), 1);
    std::fs::create_dir_all(root.path().join("to")).unwrap();

    let result = validate(
        TransferKind::Copy,
        &[root.path().join("from/tree")],
        &root.path().join("to/../to"),
    );

    assert_eq!(
        result,
        Ok(std::fs::canonicalize(root.path().join("to")).unwrap())
    );
}

fn zip_in(root: &Path) -> PathBuf {
    use ncrs_fs::archive::fixtures::{write_archive, Item};
    let archive = root.join("box.zip");
    write_archive(
        &archive,
        &[Item::File("in/a.txt", b"abc"), Item::File("b.txt", b"12")],
    );
    archive
}

#[test]
fn an_archive_or_a_place_in_one_takes_a_copy_but_no_move() {
    let root = tempfile::tempdir().unwrap();
    write(&root.path().join("from/a.txt"), 1);
    let archive = zip_in(root.path());
    let canonical = std::fs::canonicalize(&archive).unwrap();
    let sources = [root.path().join("from/a.txt")];

    for (target, expected) in [
        (archive.clone(), canonical.clone()),
        (archive.join("in"), canonical.join("in")),
    ] {
        assert_eq!(
            validate(TransferKind::Copy, &sources, &target),
            Ok(expected),
            "{target:?}"
        );
        assert_eq!(
            validate(TransferKind::Move, &sources, &target),
            Err(Refusal::IntoArchive),
            "{target:?}"
        );
    }
    // Whether the folder is in the archive is for the job to find out: it
    // would have to read the whole archive here.
    assert_eq!(
        validate(TransferKind::Copy, &sources, &archive.join("gone")),
        Ok(canonical.join("gone"))
    );
}

#[test]
fn archives_in_archives_and_servers_are_refused_as_sources_for_an_archive() {
    let root = tempfile::tempdir().unwrap();
    write(&root.path().join("from/a.txt"), 1);
    let archive = zip_in(root.path());
    let other = root.path().join("other.zip");
    std::fs::copy(&archive, &other).unwrap();

    assert_eq!(
        validate(TransferKind::Copy, &[archive.join("b.txt")], &other),
        Err(Refusal::ArchiveInArchive)
    );
    assert_eq!(
        validate(
            TransferKind::Copy,
            &[root.path().join("from/a.txt")],
            &archive.join("in/inner.zip/deeper")
        ),
        Err(Refusal::ArchiveInArchive),
        "a folder below an archive that is itself in an archive"
    );
    assert_eq!(
        validate(
            TransferKind::Copy,
            &[PathBuf::from("sftp://tester@test.invalid:2222/x")],
            &archive
        ),
        Err(Refusal::ServerToArchive)
    );
}

#[test]
fn an_archive_does_not_take_itself_or_the_folder_it_lies_in() {
    let root = tempfile::tempdir().unwrap();
    let archive = zip_in(root.path());

    assert_eq!(
        validate(TransferKind::Copy, std::slice::from_ref(&archive), &archive),
        Err(Refusal::InsideSource)
    );
    assert_eq!(
        validate(
            TransferKind::Copy,
            &[root.path().to_path_buf()],
            &archive.join("in")
        ),
        Err(Refusal::InsideSource)
    );
}

#[test]
fn conflicts_in_an_archive_folder_are_counted_from_the_archive() {
    let root = tempfile::tempdir().unwrap();
    write(&root.path().join("from/a.txt"), 1);
    write(&root.path().join("from/b.txt"), 1);
    write(&root.path().join("from/in"), 1);
    let archive = zip_in(root.path());
    let sources = vec![
        root.path().join("from/a.txt"),
        root.path().join("from/b.txt"),
        root.path().join("from/in"),
    ];

    assert_eq!(find_taken(&sources, &archive, &never()).0, 2);
    assert_eq!(find_taken(&sources, &archive.join("in"), &never()).0, 1);
}

#[test]
fn entries_of_an_archive_can_be_copied_but_not_moved() {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join("to")).unwrap();
    let archive = zip_in(root.path());
    let sources = [archive.join("in"), archive.join("b.txt")];

    assert_eq!(
        validate(TransferKind::Copy, &sources, &root.path().join("to")),
        Ok(std::fs::canonicalize(root.path().join("to")).unwrap())
    );
    assert_eq!(
        validate(TransferKind::Copy, &sources, root.path()),
        Ok(std::fs::canonicalize(root.path()).unwrap()),
        "the folder holding the archive is a fine place to copy out to"
    );
    assert_eq!(
        validate(TransferKind::Move, &sources, &root.path().join("to")),
        Err(Refusal::MoveFromArchive)
    );
}

#[test]
fn the_scan_counts_what_is_inside_an_archive_source() {
    let root = tempfile::tempdir().unwrap();
    let archive = zip_in(root.path());

    let found = scan(&[archive.join("in"), archive.join("b.txt")], &never());

    assert_eq!(
        found,
        Scan {
            files: 2,
            folders: 1,
            bytes: 5,
            largest: 0,
            unreadable: 0
        }
    );
    assert_eq!(scan(&[archive.join("gone")], &never()).unreadable, 1);
}

fn open_dialog() -> TransferDialog {
    let sources = vec![PathBuf::from("/a/b")];
    TransferDialog::new(Transfer::new(
        TransferKind::Copy,
        sources,
        PathBuf::from("/other"),
    ))
}

#[test]
fn a_relative_target_is_below_the_other_panel() {
    let mut dialog = open_dialog();
    dialog.type_target("sub".to_string());

    assert_eq!(dialog.target_path(), PathBuf::from("/other/sub"));
}

#[tokio::test]
async fn typing_forgets_the_count_and_the_refusal_and_drops_late_counts() {
    use iced::futures::StreamExt as _;
    let mut dialog = open_dialog();
    let late = dialog.checking.run(
        "count",
        |_| 9,
        |ops, count, _| {
            ops.transfer_dialog.as_mut().unwrap().taken = count;
            idle()
        },
    );
    dialog.taken = Some(4);
    dialog.refusal = Some(Refusal::Missing);

    dialog.type_target("/elsewhere".to_string());
    let mut ops = Ops {
        transfer_dialog: Some(dialog),
        ..Ops::default()
    };
    let arrived = iced_runtime::task::into_stream(late).unwrap().next().await;
    let Some(iced_runtime::Action::Output(OpsMessage::Then(then))) = arrived else {
        panic!("the count answers");
    };
    drop(crate::test_support::with_ctx(false, |ctx| {
        then.run(&mut ops, ctx)
    }));

    let open = ops.transfer_dialog.unwrap();
    assert_eq!(open.taken, None);
    assert_eq!(open.refusal, None);
}

#[test]
fn typing_stops_the_count_for_the_text_before_and_leaves_the_scan_running() {
    let mut dialog = open_dialog();
    let counting = Arc::clone(&dialog.checking.0);
    let scanning = Arc::clone(&dialog.scanning.0);

    dialog.type_target("/elsewhere".to_string());

    assert!(counting.load(Ordering::Relaxed));
    assert!(!scanning.load(Ordering::Relaxed));
    assert!(!dialog.checking.0.load(Ordering::Relaxed));
}

#[test]
fn dropping_the_dialog_stops_the_background_work() {
    let dialog = open_dialog();
    let flag = Arc::clone(&dialog.scanning.0);

    drop(dialog);

    assert!(flag.load(Ordering::Relaxed));
}

#[test]
fn only_the_source_that_keeps_its_name_is_counted_when_names_are_shared() {
    let root = tempfile::tempdir().unwrap();
    write(&root.path().join("from/one/x.txt"), 1);
    write(&root.path().join("from/two/x.txt"), 1);
    write(&root.path().join("to/x.txt"), 1);
    let sources = vec![
        root.path().join("from/one/x.txt"),
        root.path().join("from/two/x.txt"),
    ];

    let count = find_taken(&sources, &root.path().join("to"), &never()).0;

    assert_eq!(count, 1, "the numbered name is free, so it is no conflict");
}

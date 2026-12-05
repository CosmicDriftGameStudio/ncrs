use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;

use super::*;

fn set_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

fn plan_for(set: u32, clear: u32, files: ForFiles, folders: ForFolders) -> PermissionPlan {
    PermissionPlan {
        edit: PermissionEdit {
            set,
            clear,
            read_only: None,
        },
        recurse: Some((files, folders)),
    }
}

#[test]
fn the_count_separates_what_changes_from_what_already_fits() {
    let dir = tempfile::tempdir().unwrap();
    let top = dir.path().join("top");
    fs::create_dir_all(top.join("sub")).unwrap();
    fs::write(top.join("a"), "a").unwrap();
    fs::write(top.join("sub").join("b"), "b").unwrap();
    set_mode(&top, 0o755);
    set_mode(&top.join("sub"), 0o755);
    set_mode(&top.join("a"), 0o644);
    set_mode(&top.join("sub").join("b"), 0o600);

    let plan = plan_for(0o040, 0, ForFiles::AsAbove, ForFolders::AsAbove);
    let count = count_work(&[top], &plan, &|| false).unwrap();

    assert_eq!((count.below_folders, count.below_files), (1, 2));
    assert_eq!(count.entries, 4);
    // Group read is already on for the two folders and for a; only b changes.
    assert_eq!(count.already_fitting, 3);
    assert_eq!(count.to_change(), 1);
    assert_eq!(count.foreign, 0);
    assert_eq!(count.ticks, 4);
}

#[test]
fn files_left_unchanged_are_counted_below_but_not_as_entries() {
    let dir = tempfile::tempdir().unwrap();
    let top = dir.path().join("top");
    fs::create_dir_all(&top).unwrap();
    fs::write(top.join("a"), "a").unwrap();

    let plan = plan_for(0o040, 0, ForFiles::Unchanged, ForFolders::AsAbove);
    let count = count_work(&[top], &plan, &|| false).unwrap();

    assert_eq!(count.below_files, 1);
    assert_eq!(count.entries, 1);
}

#[test]
fn a_stopped_count_returns_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let plan = plan_for(0o040, 0, ForFiles::AsAbove, ForFolders::AsAbove);
    let chosen = [dir.path().to_path_buf()];
    assert_eq!(count_work(&chosen, &plan, &|| true), None);
}

#[test]
fn entries_of_someone_else_are_left_alone_and_not_reported() {
    // /etc/hosts belongs to root; the test user can read it but not chmod it.
    let hosts = Path::new("/etc/hosts");
    if !hosts.exists() || !count::is_foreign(&fs::symlink_metadata(hosts).unwrap()) {
        return;
    }
    let plan = PermissionPlan {
        edit: PermissionEdit {
            set: 0o001,
            clear: 0,
            read_only: None,
        },
        recurse: None,
    };
    let count = count_work(&[hosts.to_path_buf()], &plan, &|| false).unwrap();
    assert_eq!(count.foreign, 1);
    assert_eq!(count.to_change(), 0);
    assert_eq!(count.foreign_places, vec![("hosts".to_owned(), 1)]);

    let (sender, _receiver) = tokio::sync::mpsc::unbounded_channel();
    let outcome = change_permissions(&[hosts.to_path_buf()], &plan, &sender);
    assert!(outcome.failures.is_empty());
    assert_eq!(outcome.changed, 0);
}

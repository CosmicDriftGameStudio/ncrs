//! Whether the disk of the target has room for what a copy, move or pack
//! writes. Only plain local disks are asked: a server or an archive has no
//! volume of this computer to read.

use std::cell::LazyCell;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use ncrs_core::TransferKind;
use ncrs_fs::archive;
use ncrs_fs::remote::RemotePath;
use ncrs_fs::transfer::OnConflict;

use super::{scan, Refusal, Scan, Transfer};

/// What is asked about the disk: the free bytes of the volume `path` is on.
pub fn free_on_disk(path: &Path) -> io::Result<u64> {
    ncrs_os_probe::volume_space(path).map(|space| space.available)
}

pub fn is_plain_disk_path(path: &Path) -> bool {
    RemotePath::parse(path).is_none() && archive::locate_in_archive(path).is_none()
}

#[cfg(unix)]
fn same_volume(source: &Path, target: &Path) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    let device = |path: &Path| std::fs::metadata(path).map(|meta| meta.dev()).ok();
    match (device(source), device(target)) {
        (Some(from), Some(to)) => from == to,
        _ => false,
    }
}

#[cfg(not(unix))]
fn same_volume(source: &Path, target: &Path) -> bool {
    use std::path::Component;
    let prefix = |path: &Path| match path.components().next() {
        Some(Component::Prefix(prefix)) => Some(prefix.as_os_str().to_ascii_lowercase()),
        _ => None,
    };
    prefix(source).is_some() && prefix(source) == prefix(target)
}

/// What a copy of the job into `target` still has to find room for. `all_bytes`
/// is the size of all its sources, asked only when nothing is excluded as a
/// rename.
fn bytes_needed(
    job: &Transfer,
    target: &Path,
    all_bytes: impl Fn() -> u64,
    walk: &dyn Fn(&[PathBuf]) -> Scan,
) -> u64 {
    // A move on one volume renames; it writes nothing.
    let crossing: Vec<PathBuf> = job
        .sources
        .iter()
        .filter(|source| !(job.kind == TransferKind::Move && same_volume(source, target)))
        .cloned()
        .collect();
    if crossing.is_empty() {
        return 0;
    }
    let total = if crossing.len() == job.sources.len() {
        all_bytes()
    } else {
        walk(&crossing).bytes
    };
    if job.on_conflict != OnConflict::Overwrite {
        return total;
    }
    // Overwriting a file frees what it held. Only the plain case is counted:
    // a file onto a file.
    let size_of_file = |path: &Path| {
        let meta = std::fs::metadata(path)
            .ok()
            .filter(std::fs::Metadata::is_file);
        meta.map(|file| file.len())
    };
    let replaced = crossing.iter().filter_map(|source| {
        size_of_file(source)?;
        size_of_file(&target.join(source.file_name()?))
    });
    total.saturating_sub(replaced.sum())
}

/// Refuses a file larger than `limit` says the file system of `target` takes:
/// the copy would only fail at that point, after minutes on a slow stick. Then,
/// unless the job starts anyway, refuses with the numbers when `free` says the
/// disk is too small. A disk that cannot be read is not a reason to refuse.
///
/// The disk is always asked first, and the sources are walked once for both
/// checks, or not at all when the dialog counted them.
pub fn check_space(
    job: &Transfer,
    target: &Path,
    limit: &dyn Fn(&Path) -> Option<u64>,
    free: &dyn Fn(&Path) -> io::Result<u64>,
    walk: &dyn Fn(&[PathBuf]) -> Scan,
) -> Result<(), Refusal> {
    if !is_plain_disk_path(target) || !job.sources.iter().all(|source| is_plain_disk_path(source)) {
        return Ok(());
    }
    let all = LazyCell::new(|| job.scan.unwrap_or_else(|| walk(&job.sources)));
    if limit(target).is_some_and(|largest_allowed| all.largest > largest_allowed) {
        let largest = all.largest;
        return Err(Refusal::FileTooLarge { largest });
    }
    if job.skip_space {
        return Ok(());
    }
    let Ok(available) = free(target) else {
        return Ok(());
    };
    let needed = bytes_needed(job, target, || all.bytes, walk);
    if needed > available {
        return Err(Refusal::NoSpace {
            needed,
            free: available,
        });
    }
    Ok(())
}

/// [`super::validate`] for the target the job asks for, then what the disk
/// there allows.
pub fn validate_with_space(
    job: &Transfer,
    free: &dyn Fn(&Path) -> io::Result<u64>,
    cancel: &AtomicBool,
) -> Result<PathBuf, Refusal> {
    let resolved = super::validate(job.kind, &job.sources, &job.target)?;
    let walk = |sources: &[PathBuf]| scan(sources, cancel);
    check_space(job, &resolved, &ncrs_os_probe::largest_file, free, &walk)?;
    Ok(resolved)
}

#[cfg(test)]
mod tests {
    use super::*;

    static NEVER: AtomicBool = AtomicBool::new(false);

    fn folders_with_file(bytes: usize) -> (tempfile::TempDir, tempfile::TempDir, Transfer) {
        let from = tempfile::tempdir().unwrap();
        let to = tempfile::tempdir().unwrap();
        let file = from.path().join("big.bin");
        std::fs::write(&file, vec![0; bytes]).unwrap();
        let copy = Transfer::new(TransferKind::Copy, vec![file], to.path().to_owned());
        (from, to, copy)
    }

    #[test]
    fn too_little_room_is_refused_with_both_numbers() {
        let (_from, _to, copy) = folders_with_file(1000);
        assert_eq!(
            validate_with_space(&copy, &|_| Ok(10), &NEVER),
            Err(Refusal::NoSpace {
                needed: 1000,
                free: 10
            })
        );
    }

    #[test]
    fn enough_room_and_an_unreadable_disk_both_start() {
        let (_from, _to, copy) = folders_with_file(1000);
        validate_with_space(&copy, &|_| Ok(5000), &NEVER).unwrap();
        validate_with_space(&copy, &|_| Err(io::Error::other("no answer")), &NEVER).unwrap();
    }

    #[test]
    fn a_file_the_target_cannot_hold_is_refused_before_the_copy() {
        let (_from, to, copy) = folders_with_file(1000);
        let walk = |sources: &[PathBuf]| scan(sources, &NEVER);
        let check = |limit| check_space(&copy, to.path(), &|_| limit, &|_| Ok(5000), &walk);

        assert_eq!(
            check(Some(999)),
            Err(Refusal::FileTooLarge { largest: 1000 })
        );
        check(Some(1000)).unwrap();
        check(None).unwrap();
    }

    #[test]
    fn start_anyway_skips_the_check() {
        let (_from, _to, mut copy) = folders_with_file(1000);
        copy.skip_space = true;
        validate_with_space(&copy, &|_| Ok(10), &NEVER).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_move_on_the_same_volume_needs_no_room() {
        // Both temp folders sit on one volume.
        let (_from, _to, mut moved) = folders_with_file(1000);
        moved.kind = TransferKind::Move;
        validate_with_space(&moved, &|_| Ok(0), &NEVER).unwrap();
    }

    #[test]
    fn overwriting_a_file_gives_back_what_it_held() {
        let (_from, to, mut copy) = folders_with_file(1000);
        std::fs::write(to.path().join("big.bin"), vec![0; 900]).unwrap();
        validate_with_space(&copy, &|_| Ok(200), &NEVER).unwrap_err();
        copy.on_conflict = OnConflict::Overwrite;
        validate_with_space(&copy, &|_| Ok(200), &NEVER).unwrap();
    }

    #[test]
    fn both_checks_share_one_walk() {
        let (_from, to, copy) = folders_with_file(10);
        let walks = std::cell::Cell::new(0);
        let walk = |_: &[PathBuf]| {
            walks.set(walks.get() + 1);
            Scan {
                bytes: 7,
                largest: 5,
                ..Scan::default()
            }
        };
        let check =
            |limit, free| check_space(&copy, to.path(), &|_| Some(limit), &|_| Ok(free), &walk);
        assert_eq!(check(4, 9), Err(Refusal::FileTooLarge { largest: 5 }));
        walks.set(0);
        assert_eq!(check(5, 6), Err(Refusal::NoSpace { needed: 7, free: 6 }));
        assert_eq!(walks.get(), 1);
    }

    #[test]
    fn a_count_from_the_dialog_is_not_walked_again() {
        let (_from, to, mut copy) = folders_with_file(10);
        copy.scan = Some(Scan {
            bytes: 3,
            ..Scan::default()
        });
        let walk = |_: &[PathBuf]| panic!("walked although counted");
        assert_eq!(
            check_space(&copy, to.path(), &|_| Some(9), &|_| Ok(2), &walk),
            Err(Refusal::NoSpace { needed: 3, free: 2 })
        );
    }

    #[test]
    fn an_unreadable_disk_is_asked_before_any_walk() {
        let (_from, to, copy) = folders_with_file(10);
        let walk = |_: &[PathBuf]| panic!("walked before the free space was known");
        let unreadable = |_: &Path| Err(io::Error::other("no answer"));
        check_space(&copy, to.path(), &|_| None, &unreadable, &walk).unwrap();
    }

    #[test]
    fn a_stopped_check_walks_nothing() {
        let (_from, _to, copy) = folders_with_file(1000);
        let stopped = AtomicBool::new(true);
        assert_eq!(
            validate_with_space(&copy, &|_| Ok(10), &stopped).map(|_| ()),
            Ok(()),
            "nothing was counted, so nothing is too big"
        );
    }
}

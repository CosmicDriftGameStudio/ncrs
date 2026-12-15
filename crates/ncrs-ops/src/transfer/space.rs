//! Whether the disk of the target has room for what a copy, move or pack
//! writes. Only plain local disks are asked: a server or an archive has no
//! volume of this computer to read.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use ncrs_core::TransferKind;
use ncrs_fs::archive;
use ncrs_fs::remote::RemotePath;

use super::{scan, Policy, Refusal, Scan};

/// What is asked about the disk: the free bytes of the volume `path` is on.
pub fn free_on_disk(path: &Path) -> io::Result<u64> {
    ncrs_os_probe::volume_space(path).map(|space| space.available)
}

fn is_plain_disk_path(path: &Path) -> bool {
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

/// What a copy of `sources` into `target` still has to find room for.
fn bytes_needed(
    kind: TransferKind,
    sources: &[PathBuf],
    target: &Path,
    policy: Policy,
    scan_bytes: Option<u64>,
) -> u64 {
    // A move on one volume renames; it writes nothing.
    let crossing: Vec<PathBuf> = sources
        .iter()
        .filter(|source| !(kind == TransferKind::Move && same_volume(source, target)))
        .cloned()
        .collect();
    if crossing.is_empty() {
        return 0;
    }
    let total = match scan_bytes {
        Some(bytes) if crossing.len() == sources.len() => bytes,
        _ => scan(&crossing, &AtomicBool::new(false)).bytes,
    };
    // Overwriting a file frees what it held. Only the plain case is counted:
    // a file onto a file.
    let replaced: u64 = if policy == Policy::Overwrite {
        crossing
            .iter()
            .filter(|source| std::fs::metadata(source).is_ok_and(|meta| meta.is_file()))
            .filter_map(|source| {
                let existing = target.join(source.file_name()?);
                std::fs::metadata(existing)
                    .ok()
                    .filter(std::fs::Metadata::is_file)
                    .map(|meta| meta.len())
            })
            .sum()
    } else {
        0
    };
    total.saturating_sub(replaced)
}

/// Refuses a file larger than the file system of `target` takes, `limit`. The
/// copy would only fail at that point, after minutes on a slow stick.
fn check_largest_file(
    sources: &[PathBuf],
    target: &Path,
    counted: Option<u64>,
    limit: &dyn Fn(&Path) -> Option<u64>,
) -> Result<(), Refusal> {
    if !is_plain_disk_path(target) || !sources.iter().all(|source| is_plain_disk_path(source)) {
        return Ok(());
    }
    let Some(largest_allowed) = limit(target) else {
        return Ok(());
    };
    let largest = counted.unwrap_or_else(|| scan(sources, &AtomicBool::new(false)).largest);
    if largest > largest_allowed {
        return Err(Refusal::FileTooLarge { largest });
    }
    Ok(())
}

/// Refuses with the numbers when `free` says the disk of `target` is too
/// small. A disk that cannot be read is not a reason to refuse.
pub fn check_space(
    kind: TransferKind,
    sources: &[PathBuf],
    target: &Path,
    policy: Policy,
    scan_bytes: Option<u64>,
    free: &dyn Fn(&Path) -> io::Result<u64>,
) -> Result<(), Refusal> {
    if !is_plain_disk_path(target) || !sources.iter().all(|source| is_plain_disk_path(source)) {
        return Ok(());
    }
    let needed = bytes_needed(kind, sources, target, policy, scan_bytes);
    if needed == 0 {
        return Ok(());
    }
    match free(target) {
        Ok(available) if needed > available => Err(Refusal::NoSpace {
            needed,
            free: available,
        }),
        _ => Ok(()),
    }
}

/// [`super::validate`], then what the target's file system and, unless
/// `skip_space`, its free space allow.
pub fn validate_with_space(
    kind: TransferKind,
    sources: &[PathBuf],
    requested: &Path,
    policy: Policy,
    counted: Option<Scan>,
    skip_space: bool,
) -> Result<PathBuf, Refusal> {
    validate_with(
        kind,
        sources,
        requested,
        policy,
        counted,
        skip_space,
        &free_on_disk,
    )
}

pub fn validate_with(
    kind: TransferKind,
    sources: &[PathBuf],
    requested: &Path,
    policy: Policy,
    counted: Option<Scan>,
    skip_space: bool,
    free: &dyn Fn(&Path) -> io::Result<u64>,
) -> Result<PathBuf, Refusal> {
    let resolved = super::validate(kind, sources, requested)?;
    let largest = counted.map(|scan| scan.largest);
    check_largest_file(sources, &resolved, largest, &ncrs_os_probe::largest_file)?;
    if !skip_space {
        let bytes = counted.map(|scan| scan.bytes);
        check_space(kind, sources, &resolved, policy, bytes, free)?;
    }
    Ok(resolved)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folders_with_file(bytes: usize) -> (tempfile::TempDir, tempfile::TempDir, PathBuf) {
        let from = tempfile::tempdir().unwrap();
        let to = tempfile::tempdir().unwrap();
        let file = from.path().join("big.bin");
        std::fs::write(&file, vec![0; bytes]).unwrap();
        (from, to, file)
    }

    #[test]
    fn too_little_room_is_refused_with_both_numbers() {
        let (_from, to, file) = folders_with_file(1000);
        let result = validate_with(
            TransferKind::Copy,
            &[file],
            to.path(),
            Policy::Ask,
            None,
            false,
            &|_| Ok(10),
        );
        assert_eq!(
            result,
            Err(Refusal::NoSpace {
                needed: 1000,
                free: 10
            })
        );
    }

    #[test]
    fn enough_room_and_an_unreadable_disk_both_start() {
        let (_from, to, file) = folders_with_file(1000);
        let run = |free: &dyn Fn(&Path) -> io::Result<u64>| {
            validate_with(
                TransferKind::Copy,
                std::slice::from_ref(&file),
                to.path(),
                Policy::Ask,
                None,
                false,
                free,
            )
        };
        run(&|_| Ok(5000)).unwrap();
        run(&|_| Err(io::Error::other("no answer"))).unwrap();
    }

    #[test]
    fn a_file_the_target_cannot_hold_is_refused_before_the_copy() {
        let (_from, to, file) = folders_with_file(1000);
        let check =
            |limit| check_largest_file(std::slice::from_ref(&file), to.path(), None, &|_| limit);

        assert_eq!(
            check(Some(999)),
            Err(Refusal::FileTooLarge { largest: 1000 })
        );
        check(Some(1000)).unwrap();
        check(None).unwrap();
    }

    #[test]
    fn start_anyway_skips_the_check() {
        let (_from, to, file) = folders_with_file(1000);
        let result = validate_with(
            TransferKind::Copy,
            &[file],
            to.path(),
            Policy::Ask,
            None,
            true,
            &|_| Ok(10),
        );
        result.unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_move_on_the_same_volume_needs_no_room() {
        let from = tempfile::tempdir().unwrap();
        let to = tempfile::tempdir().unwrap();
        let file = from.path().join("big.bin");
        std::fs::write(&file, vec![0; 1000]).unwrap();
        // Both temp folders sit on one volume.
        let result = validate_with(
            TransferKind::Move,
            &[file],
            to.path(),
            Policy::Ask,
            None,
            false,
            &|_| Ok(0),
        );
        result.unwrap();
    }

    #[test]
    fn overwriting_a_file_gives_back_what_it_held() {
        let (_from, to, file) = folders_with_file(1000);
        std::fs::write(to.path().join("big.bin"), vec![0; 900]).unwrap();
        let ask = |policy| {
            validate_with(
                TransferKind::Copy,
                std::slice::from_ref(&file),
                to.path(),
                policy,
                None,
                false,
                &|_| Ok(200),
            )
        };
        ask(Policy::Overwrite).unwrap();
        ask(Policy::Ask).unwrap_err();
    }
}

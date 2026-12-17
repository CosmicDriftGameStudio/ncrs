//! Whether the disk of the target has room for what a copy, move or pack
//! writes. Only plain local disks are asked: a server or an archive has no
//! volume of this computer to read.

use std::cell::OnceCell;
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

/// One walk of the sources for both checks: the dialog's count when there is
/// one, otherwise the first check that needs it walks and the second reuses it.
struct SharedScan<'a> {
    found: OnceCell<Scan>,
    walk: &'a dyn Fn() -> Scan,
}

impl<'a> SharedScan<'a> {
    fn new(counted: Option<Scan>, walk: &'a dyn Fn() -> Scan) -> Self {
        let found = OnceCell::new();
        if let Some(scan) = counted {
            let _ = found.set(scan);
        }
        Self { found, walk }
    }

    fn get(&self) -> Scan {
        *self.found.get_or_init(|| (self.walk)())
    }
}

/// What the checks ask of the outside: the free space of a disk, and the flag
/// that ends their walks when nobody waits for the answer any more.
pub struct Probe<'a> {
    free: &'a dyn Fn(&Path) -> io::Result<u64>,
    cancel: &'a AtomicBool,
}

impl std::fmt::Debug for Probe<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Probe").finish_non_exhaustive()
    }
}

impl<'a> Probe<'a> {
    pub const fn new(free: &'a dyn Fn(&Path) -> io::Result<u64>, cancel: &'a AtomicBool) -> Self {
        Self { free, cancel }
    }
}

/// What a copy of `sources` into `target` still has to find room for.
/// `all_bytes` is the size of all `sources`, asked only when nothing is
/// excluded as a rename.
fn bytes_needed(
    kind: TransferKind,
    sources: &[PathBuf],
    target: &Path,
    policy: Policy,
    all_bytes: &dyn Fn() -> u64,
    cancel: &AtomicBool,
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
    let total = if crossing.len() == sources.len() {
        all_bytes()
    } else {
        scan(&crossing, cancel).bytes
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
    all: &SharedScan,
    limit: &dyn Fn(&Path) -> Option<u64>,
) -> Result<(), Refusal> {
    if !is_plain_disk_path(target) || !sources.iter().all(|source| is_plain_disk_path(source)) {
        return Ok(());
    }
    let Some(largest_allowed) = limit(target) else {
        return Ok(());
    };
    let largest = all.get().largest;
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
    let never = AtomicBool::new(false);
    let all_bytes = || scan_bytes.unwrap_or_else(|| scan(sources, &never).bytes);
    check_space_with(
        kind,
        sources,
        target,
        policy,
        &all_bytes,
        &Probe::new(free, &never),
    )
}

/// The disk is asked first: when it cannot be read there is nothing to
/// compare with, and the walk through the sources is skipped.
fn check_space_with(
    kind: TransferKind,
    sources: &[PathBuf],
    target: &Path,
    policy: Policy,
    all_bytes: &dyn Fn() -> u64,
    probe: &Probe<'_>,
) -> Result<(), Refusal> {
    if !is_plain_disk_path(target) || !sources.iter().all(|source| is_plain_disk_path(source)) {
        return Ok(());
    }
    let Ok(available) = (probe.free)(target) else {
        return Ok(());
    };
    let needed = bytes_needed(kind, sources, target, policy, all_bytes, probe.cancel);
    if needed > available {
        return Err(Refusal::NoSpace {
            needed,
            free: available,
        });
    }
    Ok(())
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
    cancel: &AtomicBool,
) -> Result<PathBuf, Refusal> {
    validate_with(
        kind,
        sources,
        requested,
        policy,
        counted,
        skip_space,
        &Probe::new(&free_on_disk, cancel),
    )
}

pub fn validate_with(
    kind: TransferKind,
    sources: &[PathBuf],
    requested: &Path,
    policy: Policy,
    counted: Option<Scan>,
    skip_space: bool,
    probe: &Probe<'_>,
) -> Result<PathBuf, Refusal> {
    let resolved = super::validate(kind, sources, requested)?;
    let walk = || scan(sources, probe.cancel);
    let shared = SharedScan::new(counted, &walk);
    check_largest_file(sources, &resolved, &shared, &ncrs_os_probe::largest_file)?;
    if !skip_space {
        let all_bytes = || shared.get().bytes;
        check_space_with(kind, sources, &resolved, policy, &all_bytes, probe)?;
    }
    Ok(resolved)
}

#[cfg(test)]
mod tests {
    use super::*;

    static NEVER: AtomicBool = AtomicBool::new(false);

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
            &Probe::new(&|_| Ok(10), &NEVER),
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
                &Probe::new(free, &NEVER),
            )
        };
        run(&|_| Ok(5000)).unwrap();
        run(&|_| Err(io::Error::other("no answer"))).unwrap();
    }

    #[test]
    fn a_file_the_target_cannot_hold_is_refused_before_the_copy() {
        let (_from, to, file) = folders_with_file(1000);
        let walk = || scan(std::slice::from_ref(&file), &NEVER);
        let shared = SharedScan::new(None, &walk);
        let check =
            |limit| check_largest_file(std::slice::from_ref(&file), to.path(), &shared, &|_| limit);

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
            &Probe::new(&|_| Ok(10), &NEVER),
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
            &Probe::new(&|_| Ok(0), &NEVER),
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
                &Probe::new(&|_| Ok(200), &NEVER),
            )
        };
        ask(Policy::Overwrite).unwrap();
        ask(Policy::Ask).unwrap_err();
    }

    #[test]
    fn both_checks_share_one_walk() {
        let walks = std::cell::Cell::new(0);
        let walk = || {
            walks.set(walks.get() + 1);
            Scan {
                bytes: 7,
                largest: 5,
                ..Scan::default()
            }
        };
        let shared = SharedScan::new(None, &walk);
        assert_eq!(shared.get().largest, 5);
        assert_eq!(shared.get().bytes, 7);
        assert_eq!(walks.get(), 1);
    }

    #[test]
    fn a_count_from_the_dialog_is_not_walked_again() {
        let counted = Scan {
            bytes: 3,
            ..Scan::default()
        };
        let shared = SharedScan::new(Some(counted), &|| panic!("walked although counted"));
        assert_eq!(shared.get().bytes, 3);
    }

    #[test]
    fn an_unreadable_disk_is_asked_before_any_walk() {
        let (_from, to, file) = folders_with_file(10);
        let result = check_space_with(
            TransferKind::Copy,
            &[file],
            to.path(),
            Policy::Ask,
            &|| panic!("walked before the free space was known"),
            &Probe::new(&|_| Err(io::Error::other("no answer")), &NEVER),
        );
        result.unwrap();
    }

    #[test]
    fn a_stopped_check_walks_nothing() {
        let (_from, to, file) = folders_with_file(1000);
        let stopped = AtomicBool::new(true);
        let result = validate_with(
            TransferKind::Copy,
            &[file],
            to.path(),
            Policy::Ask,
            None,
            false,
            &Probe::new(&|_| Ok(10), &stopped),
        );
        assert_eq!(
            result.map(|_| ()),
            Ok(()),
            "nothing was counted, so nothing is too big"
        );
    }
}

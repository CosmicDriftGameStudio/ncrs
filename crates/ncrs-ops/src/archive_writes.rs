//! Which archives a job of this app is writing or about to write.

use std::path::{Path, PathBuf};

use crate::state::{ArchiveWriteKind, Ops, Transfer};
use crate::waiting::Waiting;

impl Ops {
    /// Every path a running, checked or waiting job of this app may write. Reads no disk.
    pub fn paths_being_written(&self) -> Vec<PathBuf> {
        let mut writes = Vec::new();
        if let Some(write) = &self.archive_write {
            if !matches!(write.what, ArchiveWriteKind::ExtractHere { .. }) {
                writes.push(write.archive.clone());
            }
        }
        let asked = self.pending_conflict.as_ref().map(|held| &held.transfer);
        for transfer in self.transfer.iter().chain(asked) {
            writes.extend(running_landings(transfer));
        }
        for job in self.starting.iter().chain(&self.waiting) {
            match job {
                Waiting::Pack(request) => writes.push(request.archive.clone()),
                Waiting::Delete {
                    archive: Some(target),
                    ..
                } => writes.push(target.clone()),
                Waiting::Transfer(item) => {
                    // A transfer that has not started yet gets its numbered names only at its
                    // start, from the same function; a sync (own `targets`) keeps its own names.
                    let numbered = item
                        .targets
                        .is_empty()
                        .then(|| ncrs_fs::flat_names::flat_names(&item.sources));
                    writes.extend(landing_paths(&item.sources, |index| {
                        let folder = item.targets.get(index).unwrap_or(&item.target);
                        let name = numbered
                            .as_ref()
                            .and_then(|names| names.get(index).cloned().flatten());
                        (folder.clone(), name)
                    }));
                }
                Waiting::Delete { archive: None, .. } | Waiting::Extract { .. } => {}
            }
        }
        writes
    }
}

fn running_landings(transfer: &Transfer) -> Vec<PathBuf> {
    landing_paths(&transfer.sources, |index| {
        (
            transfer.target_of(index).to_path_buf(),
            transfer.name_in_target(index),
        )
    })
}

/// Where a copy of `sources` lands. `landing` gives the folder and the own name of a source.
fn landing_paths(
    sources: &[PathBuf],
    landing: impl Fn(usize) -> (PathBuf, Option<std::ffi::OsString>),
) -> Vec<PathBuf> {
    sources
        .iter()
        .enumerate()
        .map(|(index, source)| {
            let (folder, renamed) = landing(index);
            let name = renamed.or_else(|| source.file_name().map(std::ffi::OsString::from));
            name.map_or(folder.clone(), |own_name| folder.join(own_name))
        })
        .collect()
}

/// `writes` as they are given and with links resolved, for `is_written_by`. Reads the disk
/// once per path, so it can hang on a network mount.
pub fn with_real_paths(mut writes: Vec<PathBuf>) -> Vec<PathBuf> {
    let real: Vec<PathBuf> = writes.iter().map(|write| resolved(write)).collect();
    writes.extend(real);
    writes
}

/// Whether one of `writes` (from `with_real_paths`) is `archive`, holds it or lies inside it.
/// Resolves the links of `archive`, so it can hang on a network mount.
pub fn is_written_by(writes: &[PathBuf], archive: &Path) -> bool {
    let overlaps =
        |write: &Path, asked: &Path| asked.starts_with(write) || write.starts_with(asked);
    let real_archive = resolved(archive);
    writes
        .iter()
        .any(|write| overlaps(write, archive) || overlaps(write, &real_archive))
}

/// `path` with links resolved; of a path that does not exist yet, those of its folder.
fn resolved(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| match (path.parent(), path.file_name()) {
        (Some(folder), Some(name)) => std::fs::canonicalize(folder)
            .map_or_else(|_| path.to_path_buf(), |real| real.join(name)),
        _ => path.to_path_buf(),
    })
}

#[cfg(test)]
mod tests {
    use ncrs_core::{PanelSide, TransferKind};

    use super::*;
    use crate::archive_flow::start_extract_here;
    use crate::source_identity::QueuedIdentities;
    use crate::state::ArchiveWrite;
    use crate::test_support::with_ctx;
    use crate::transfer::Policy;
    use crate::transfer_flow::TransferFacts;
    use crate::waiting::QueuedTransfer;

    fn written(ops: &Ops, archive: &Path) -> bool {
        is_written_by(&with_real_paths(ops.paths_being_written()), archive)
    }

    fn waiting_copy(sources: &[&str], target: PathBuf) -> Ops {
        let mut ops = Ops::default();
        ops.waiting.push_back(Waiting::Transfer(QueuedTransfer {
            kind: TransferKind::Copy,
            sources: sources.iter().map(PathBuf::from).collect(),
            target,
            policy: Policy::Overwrite,
            targets: Vec::new(),
            facts: TransferFacts::default(),
            source_side: PanelSide::Left,
            staging: None,
        }));
        ops
    }

    fn running(archive: PathBuf, what: ArchiveWriteKind) -> Ops {
        Ops {
            archive_write: Some(ArchiveWrite {
                side: PanelSide::Left,
                archive,
                what,
            }),
            ..Ops::default()
        }
    }

    /// The identities of the unpack of `archive`, queued behind what `ops` holds.
    fn queued_unpack(ops: &mut Ops, archive: PathBuf) -> QueuedIdentities {
        drop(with_ctx(false, |ctx| {
            start_extract_here(ops, vec![archive], PanelSide::Left, ctx)
        }));
        let Some(Waiting::Extract { identities, .. }) = ops.waiting.pop_back() else {
            panic!("expected a queued unpack")
        };
        identities
    }

    #[test]
    fn an_archive_this_app_is_writing_is_not_checked_later() {
        let folder = tempfile::tempdir().unwrap();
        let archive = folder.path().join("a.zip");
        std::fs::write(&archive, "one").unwrap();
        let mut ops = running(archive.clone(), ArchiveWriteKind::CopyIn);
        assert!(written(&ops, &archive));
        assert_eq!(queued_unpack(&mut ops, archive).wait(), Some(vec![None]));
    }

    #[test]
    fn an_archive_a_copy_may_overwrite_is_not_checked_later() {
        let ops = waiting_copy(&["/src/a.zip"], PathBuf::from("/dest"));
        assert!(written(&ops, Path::new("/dest/a.zip")));
        assert!(!written(&ops, Path::new("/elsewhere/a.zip")));
        assert!(
            !written(&ops, Path::new("/dest/other.zip")),
            "a copy into the folder writes only what it copies"
        );
    }

    #[test]
    fn a_waiting_copy_is_found_under_the_numbered_name_it_will_get() {
        let ops = waiting_copy(&["/one/a.zip", "/two/a.zip"], PathBuf::from("/dest"));
        let numbered = ncrs_fs::flat_names::flat_names(&[
            PathBuf::from("/one/a.zip"),
            PathBuf::from("/two/a.zip"),
        ]);
        let second = numbered[1].clone().unwrap();
        assert_ne!(second, std::ffi::OsString::from("a.zip"));
        assert!(written(&ops, &PathBuf::from("/dest").join(second)));
    }

    /// A folder `real` holding `a.zip`, and `linked` pointing at it.
    #[cfg(unix)]
    fn linked_folder() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let folder = tempfile::tempdir().unwrap();
        let real = folder.path().join("real");
        std::fs::create_dir(&real).unwrap();
        let linked = folder.path().join("linked");
        std::os::unix::fs::symlink(&real, &linked).unwrap();
        std::fs::write(real.join("a.zip"), "one").unwrap();
        (folder, real, linked)
    }

    #[cfg(unix)]
    #[test]
    fn an_archive_reached_through_a_link_is_found_by_its_real_path() {
        let (_folder, real, linked) = linked_folder();
        let ops = waiting_copy(&["/src/a.zip"], real.canonicalize().unwrap());
        assert!(written(&ops, &linked.join("a.zip")));
    }

    #[cfg(unix)]
    #[test]
    fn a_delete_in_a_linked_archive_leaves_the_real_one_unchecked() {
        let (_folder, real, linked) = linked_folder();
        let mut ops = Ops::default();
        ops.waiting.push_back(Waiting::Delete {
            deletion: crate::state::Deletion {
                sources: vec![linked.join("a.zip").join("entry.txt")],
                permanent: true,
                side: PanelSide::Left,
            },
            archive: Some(linked.join("a.zip")),
            identities: QueuedIdentities::known(Vec::new()),
        });
        let identities = queued_unpack(&mut ops, real.join("a.zip"));
        assert_eq!(identities.wait(), Some(vec![None]));
    }

    #[cfg(unix)]
    #[test]
    fn a_sync_into_a_linked_folder_leaves_the_real_archive_unchecked() {
        use crate::transfer_flow::start_rows_transfer;
        let (folder, real, linked) = linked_folder();
        let mut ops = running(folder.path().join("busy.zip"), ArchiveWriteKind::CopyIn);
        let rows = vec![
            (PathBuf::from("/src/a.zip"), linked),
            (PathBuf::from("/src/b.txt"), folder.path().join("other")),
        ];
        drop(with_ctx(false, |ctx| {
            start_rows_transfer(&mut ops, rows, Policy::Overwrite, ctx)
        }));
        assert_eq!(ops.waiting.len(), 1);
        let identities = queued_unpack(&mut ops, real.join("a.zip"));
        assert_eq!(identities.wait(), Some(vec![None]));
    }

    #[test]
    fn a_running_unpack_does_not_write_its_archive() {
        let archive = PathBuf::from("/x/a.zip");
        let ops = running(
            archive.clone(),
            ArchiveWriteKind::ExtractHere { archives: 1 },
        );
        assert!(!written(&ops, &archive));
    }
}

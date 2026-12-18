//! Which archives a job of this app is writing or about to write.

use std::path::PathBuf;

use crate::state::Ops;
use crate::waiting::Waiting;

impl Ops {
    /// Whether a running, checked or waiting job of this app writes to `archive`: its identity then
    /// changes by our own doing, which is no reason to leave a queued unpack out.
    pub fn archive_is_being_written(&self, archive: &std::path::Path) -> bool {
        // Targets are resolved paths, the archive is as the panel shows it, possibly through a link.
        self.writes_archive(archive)
            || std::fs::canonicalize(archive).is_ok_and(|resolved| self.writes_archive(&resolved))
    }

    fn writes_archive(&self, archive: &std::path::Path) -> bool {
        let touches = |job: &Waiting| match job {
            Waiting::Pack(request) => request.archive == archive,
            Waiting::Delete {
                archive: Some(target),
                ..
            } => target == archive,
            Waiting::Transfer(item) => {
                // A transfer that has not started yet gets its numbered names only at its start,
                // from the same function; a sync (own `targets`) keeps its own names.
                let numbered = item
                    .targets
                    .is_empty()
                    .then(|| ncrs_fs::flat_names::flat_names(&item.sources));
                lands_around(
                    &item.sources,
                    |index| {
                        let folder = item.targets.get(index).unwrap_or(&item.target);
                        let name = numbered
                            .as_ref()
                            .and_then(|names| names.get(index).cloned().flatten());
                        (folder.clone(), name)
                    },
                    archive,
                )
            }
            Waiting::Delete { archive: None, .. } | Waiting::Extract { .. } => false,
        };
        let transfers = |transfer: &crate::state::Transfer| {
            lands_around(
                &transfer.sources,
                |index| {
                    (
                        transfer.target_of(index).to_path_buf(),
                        transfer.name_in_target(index),
                    )
                },
                archive,
            )
        };
        self.archive_write.as_ref().is_some_and(|write| {
            write.archive == archive
                && !matches!(
                    write.what,
                    crate::state::ArchiveWriteKind::ExtractHere { .. }
                )
        }) || self.transfer.as_ref().is_some_and(transfers)
            || self
                .pending_conflict
                .as_ref()
                .is_some_and(|pending| transfers(&pending.transfer))
            || self.starting.iter().any(touches)
            || self.waiting.iter().any(touches)
    }
}

/// Whether a copy of `sources` may write `archive` or something it lies in: a landing path is the
/// archive, holds it, or lies inside it. `landing` gives the folder and the own name of a source.
fn lands_around(
    sources: &[PathBuf],
    landing: impl Fn(usize) -> (PathBuf, Option<std::ffi::OsString>),
    archive: &std::path::Path,
) -> bool {
    sources.iter().enumerate().any(|(index, source)| {
        let (folder, renamed) = landing(index);
        let name = renamed.or_else(|| source.file_name().map(std::ffi::OsString::from));
        let landed = name.map_or(folder.clone(), |own_name| folder.join(own_name));
        archive.starts_with(&landed) || landed.starts_with(archive)
    })
}

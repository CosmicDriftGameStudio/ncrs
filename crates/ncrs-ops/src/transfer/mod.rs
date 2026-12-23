//! What the copy and move dialog knows: the selection, what a background scan
//! found in it, how many names the target already has, and whether the target
//! may be written to at all.
//!
//! Everything that touches the disk is a free function taking plain paths, so
//! the app runs it on the blocking pool and the tests run it on a tempdir.

use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use iced::Task;
use ncrs_core::{PanelSide, TransferKind};
use ncrs_fs::archive;
use ncrs_fs::remote::{self, RemotePath};
use ncrs_fs::transfer::{OnConflict, Skipped};

pub mod pace;
pub mod same_names;
pub mod same_view;
pub mod space;
pub mod view;

pub use crate::message::TransferDialogMessage;

use crate::background::background;
use crate::ctx::FlowCtx;
use crate::decisions::Decisions;
use crate::delete_flow::{idle, Outcome};
use crate::message::OpsMessage;
use crate::state::Ops;
use crate::transfer_flow::child_path;
use same_names::{Facts, SameName};

/// Up to this many entries the dialog names them all; above it, numbers.
pub const NAMES_DIRECTLY: usize = 20;

/// How many names stand in front of "and N more" in the summary.
pub const FIRST_NAMES: usize = 3;

/// The expanded list shows this many names at most: a text widget per name
/// makes a list of ten thousand unusable, and the scrollable would not help.
pub const LISTED_NAMES: usize = 300;

/// What a walk through the selection counted. Links are never followed: one
/// counts as a file of the size of the link itself.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Scan {
    pub files: usize,
    pub folders: usize,
    pub bytes: u64,
    /// The size of the largest single file.
    pub largest: u64,
    /// Entries that could not be read or listed; they are left out of the
    /// other numbers.
    pub unreadable: usize,
}

impl Scan {
    /// An entry that is on no disk: counted from the archive's index, or
    /// unreadable when it is not in one either.
    fn count_archive_entry(&mut self, path: &Path) {
        match archive::measure(path) {
            Some(inside) => {
                self.files += inside.files;
                self.folders += inside.folders;
                self.bytes += inside.bytes;
            }
            None => self.unreadable += 1,
        }
    }
}

/// Walks `sources` without following links, until done or `cancel` is set.
/// Blocking: the app calls it on the blocking pool.
pub fn scan(sources: &[PathBuf], cancel: &AtomicBool) -> Scan {
    let mut found = Scan::default();
    let mut pending: Vec<PathBuf> = sources.to_vec();
    while let Some(path) = pending.pop() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            found.count_archive_entry(&path);
            continue;
        };
        if !meta.is_dir() {
            found.files += 1;
            found.bytes += meta.len();
            found.largest = found.largest.max(meta.len());
            continue;
        }
        found.folders += 1;
        match std::fs::read_dir(&path) {
            Ok(children) => {
                for listed in children {
                    match listed {
                        Ok(child) => pending.push(child.path()),
                        Err(_) => found.unreadable += 1,
                    }
                }
            }
            Err(_) => found.unreadable += 1,
        }
    }
    found
}

/// How many top-level names of `sources` the folder at `location` inside an
/// archive already has, from the archive's index.
fn count_in_archive(sources: &[PathBuf], location: &archive::ArchiveLocation) -> usize {
    let listed = archive::list(location).map_or_else(|_| Vec::new(), |listing| listing.entries);
    let taken: HashSet<&OsStr> = listed.iter().map(|entry| entry.name.as_os_str()).collect();
    ncrs_fs::flat_names::flat_names(sources)
        .iter()
        .flatten()
        .filter(|name| taken.contains(name.as_os_str()))
        .count()
}

/// How many top-level names of `sources` the folder `target` already has, and,
/// for a folder on disk, which ones with what each side holds.
pub fn find_taken(
    sources: &[PathBuf],
    target: &Path,
    cancel: &AtomicBool,
) -> (usize, Vec<SameName>) {
    if let Some(location) = archive::locate_in_archive(target) {
        return (count_in_archive(sources, &location), Vec::new());
    }
    let found = same_names::find_same_names(sources, target, cancel);
    (found.len(), found)
}

/// Why a target is refused before anything is queued.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Missing,
    NotAFolder,
    /// The target is the folder a selected entry is in.
    SameFolder,
    /// The target is a selected folder or lies below one.
    InsideSource,
    /// The system would not say (permission, a mount that does not answer).
    Unreadable,
    /// The folder of a selected entry is gone or cannot be read any more; the
    /// target is not to blame.
    SourceGone,
    /// A move was asked into an archive or a folder inside one; only copying
    /// goes in.
    IntoArchive,
    /// Entries of an archive were asked into an archive, or the target lies
    /// inside an archive that is itself inside an archive.
    ArchiveInArchive,
    /// Entries on a server were asked into an archive.
    ServerToArchive,
    /// A move was asked for entries that lie inside an archive.
    MoveFromArchive,
    /// A move was asked to a folder on a server.
    MoveToServer,
    /// A move was asked for entries on a server.
    MoveFromServer,
    /// The entries and the target are on servers.
    ServerToServer,
    /// The target starts like an address (`sftp://`) but is none: it is not a
    /// path of this computer either, so the disk is never asked about it.
    BadAddress,
    /// The file system of the target takes no file as large as this one, the
    /// largest of the selection.
    FileTooLarge {
        largest: u64,
    },
    /// The target's disk has less room than the copy needs.
    NoSpace {
        needed: u64,
        free: u64,
    },
}

fn refusal_of(error: &io::Error) -> Refusal {
    if error.kind() == io::ErrorKind::NotFound {
        Refusal::Missing
    } else {
        Refusal::Unreadable
    }
}

/// Checks `target` against the selection and returns the resolved folder to
/// transfer into.
///
/// Both sides are resolved through links first (`canonicalize`), so a link
/// into the source or a `..` in the typed text cannot get past the check the
/// way it would past a comparison of the text. The last component of a source
/// is not resolved: copying a link copies the link, so the source *is* the
/// link, not what it points to.
pub fn validate(
    kind: TransferKind,
    sources: &[PathBuf],
    target: &Path,
) -> Result<PathBuf, Refusal> {
    // Before the disk is asked anything: an address is no path of this
    // computer, and text that starts like one but is none is not either. A
    // server is only copied to and from.
    if looks_like_address(&target.to_string_lossy()) && RemotePath::parse(target).is_none() {
        return Err(Refusal::BadAddress);
    }
    let target_on_server = RemotePath::parse(target).is_some();
    let source_on_server = sources
        .iter()
        .any(|source| RemotePath::parse(source).is_some());
    if kind == TransferKind::Move && (target_on_server || source_on_server) {
        return Err(if source_on_server {
            Refusal::MoveFromServer
        } else {
            Refusal::MoveToServer
        });
    }
    if target_on_server && source_on_server {
        return Err(Refusal::ServerToServer);
    }
    if target_on_server {
        return Ok(target.to_path_buf());
    }
    // `into` is the way through the archive when the target is one, or a
    // place in one.
    let (resolved, into) = match std::fs::canonicalize(target) {
        Ok(resolved) if archive::is_archive_file(&resolved) => (resolved, Some(Vec::new())),
        Ok(resolved) => (resolved, None),
        Err(error) => match archive::locate_in_archive(target) {
            Some(location) => {
                let archive = std::fs::canonicalize(&location.archive)
                    .map_err(|canonical| refusal_of(&canonical))?;
                (archive, Some(location.inner))
            }
            None => return Err(refusal_of(&error)),
        },
    };
    if let Some(inner) = &into {
        if kind == TransferKind::Move {
            return Err(Refusal::IntoArchive);
        }
        if inner
            .iter()
            .any(|part| archive::is_archive_name(OsStr::new(part)))
        {
            return Err(Refusal::ArchiveInArchive);
        }
    } else if !resolved.is_dir() {
        return Err(Refusal::NotAFolder);
    }
    for source in sources {
        if RemotePath::parse(source).is_some() {
            if into.is_some() {
                return Err(Refusal::ServerToArchive);
            }
            // An entry on a server is on no disk of this computer either: its
            // folder cannot be this target's, and the target is no part of it.
            continue;
        }
        // An entry of an archive is on no disk: it has no folder to be the same
        // as and nothing the target could lie inside.
        if lies_in_archive(source) {
            if kind == TransferKind::Move {
                return Err(Refusal::MoveFromArchive);
            }
            if into.is_some() {
                return Err(Refusal::ArchiveInArchive);
            }
            continue;
        }
        let (Some(parent), Some(name)) = (source.parent(), source.file_name()) else {
            continue;
        };
        let resolved_parent =
            std::fs::canonicalize(parent).map_err(|_unreachable_parent| Refusal::SourceGone)?;
        if into.is_none() && resolved_parent == resolved {
            return Err(Refusal::SameFolder);
        }
        // For an archive this also catches the archive being a selected
        // entry, or lying below a selected folder.
        if resolved.starts_with(resolved_parent.join(name)) {
            return Err(Refusal::InsideSource);
        }
    }
    Ok(match into {
        Some(inner) => inner.iter().fold(resolved, |path, part| path.join(part)),
        None => resolved,
    })
}

/// Whether `text` starts like a server address, whatever follows.
fn looks_like_address(text: &str) -> bool {
    text.trim()
        .get(..7)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("sftp://"))
}

fn lies_in_archive(source: &Path) -> bool {
    std::fs::symlink_metadata(source).is_err() && archive::locate_in_archive(source).is_some()
}

/// A copy or move, from the dialog that asks for it over the queue to its last
/// row. The selection is resolved once, when the key is pressed: by the time
/// the user confirms or answers a question, the cursor may have moved.
#[derive(Debug, Clone, Default)]
pub struct Transfer {
    pub kind: TransferKind,
    pub sources: Vec<PathBuf>,
    pub target: PathBuf,
    /// The name each source gets in the target, by position. Differs from its
    /// own only where sources from several folders share a name.
    pub names: Vec<Option<OsString>>,
    /// The folder each source goes into, by position; empty when all go into
    /// `target`. Set by a sync, whose files belong in different folders.
    pub targets: Vec<PathBuf>,
    /// What happens to a name the target has. `Fail` stops there, which is what
    /// opens the question; an answer "for all" takes its place.
    pub on_conflict: OnConflict,
    /// How many names the target had of the selection when it was confirmed.
    pub same_names: usize,
    /// What the dialog counted for the whole selection, if it did.
    pub scan: Option<Scan>,
    /// "Start anyway" was chosen after "not enough space".
    pub skip_space: bool,
    /// The panel the sources came from.
    pub side: PanelSide,
    /// The folder a pasted file was written to; it lives as long as the copy.
    pub staging: Option<Arc<tempfile::TempDir>>,
    /// How many rows (top-level entries) are done, which is also the place of
    /// the one that runs or asks.
    pub rows_done: usize,
    /// What the rows left out, for the report at the end.
    pub skipped: Vec<Skipped>,
    pub decisions: Decisions,
}

impl Transfer {
    pub fn new(kind: TransferKind, sources: Vec<PathBuf>, target: PathBuf) -> Self {
        Self {
            kind,
            names: ncrs_fs::flat_names::flat_names(&sources),
            sources,
            target,
            ..Self::default()
        }
    }

    /// The folder the source at `index` is put into.
    pub fn target_of(&self, index: usize) -> &Path {
        self.targets.get(index).unwrap_or(&self.target)
    }

    /// The name the source at `index` gets in the target, when it is not its own.
    pub fn name_in_target(&self, index: usize) -> Option<&OsStr> {
        let own = self.sources.get(index)?.file_name();
        let name = self.names.get(index)?.as_deref();
        name.filter(|_| name != own)
    }

    /// Where the source at `index` lands.
    pub fn landing(&self, index: usize) -> PathBuf {
        let own = || self.sources.get(index)?.file_name();
        let name = self.name_in_target(index).or_else(own);
        child_path(self.target_of(index), name.unwrap_or_default())
    }
}

/// Stops the background work it was handed to when it is dropped or replaced;
/// an answer that is still on its way is ignored then.
#[derive(Debug, Default)]
pub struct StopOnDrop(Arc<AtomicBool>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

impl StopOnDrop {
    /// Runs `work` off the UI thread and goes on with `then`.
    pub fn run<T: Send + 'static>(
        &self,
        label: &'static str,
        work: impl FnOnce(&AtomicBool) -> T + Send + 'static,
        then: impl FnOnce(&mut Ops, Option<T>, &FlowCtx<'_>) -> Outcome + Send + 'static,
    ) -> Task<OpsMessage> {
        let (polled, stopped) = (Arc::clone(&self.0), Arc::clone(&self.0));
        background(
            label,
            move || work(&polled),
            move |ops, done, ctx| {
                if stopped.load(Ordering::Relaxed) {
                    return idle();
                }
                then(ops, done.ok(), ctx)
            },
        )
    }
}

/// The open confirmation.
#[derive(Debug, Default)]
pub struct TransferDialog {
    /// What Enter starts; its `target` is what a relative path is relative to,
    /// the other panel's folder.
    pub job: Transfer,
    pub typed: String,
    /// The home folder on the server of the target, for a `~` typed there.
    pub remote_home: Option<String>,
    /// The folder of the hit list the sources come from, if they do.
    pub hit_scope: Option<PathBuf>,
    /// How many names the target has, and which, once they are known.
    pub taken: Option<usize>,
    pub same_names: Vec<SameName>,
    /// What the sources of the listed names are, read when the list opens.
    pub source_facts: Vec<Option<Facts>>,
    pub list_open: bool,
    pub refusal: Option<Refusal>,
    /// Sources that share a name, with the name each gets in the target.
    pub numbered: Vec<(PathBuf, OsString)>,
    pub scanning: StopOnDrop,
    /// What was asked about the target as it is typed.
    pub checking: StopOnDrop,
}

impl TransferDialog {
    pub fn new(job: Transfer) -> Self {
        Self {
            numbered: ncrs_fs::flat_names::members_of_shared_names(&job.sources),
            typed: job.target.display().to_string(),
            job,
            ..Self::default()
        }
    }

    /// Some of what is to be copied is on a server, so nothing was counted.
    pub fn counts_unknown(&self) -> bool {
        let is_remote = |source: &PathBuf| RemotePath::parse(source).is_some();
        self.job.sources.iter().any(is_remote)
    }

    /// Some of what is to be copied is on a server, or the target is.
    pub fn involves_server(&self) -> bool {
        self.counts_unknown()
            || looks_like_address(&self.typed)
            || RemotePath::parse(&self.target_path()).is_some()
    }

    /// The typed target as a path: a relative one means "below the other
    /// panel's folder".
    pub fn target_path(&self) -> PathBuf {
        let typed = self.typed.trim();
        // An address typed in full is the target, whatever the other panel shows.
        if looks_like_address(typed) {
            return remote::parse_url(typed)
                .ok()
                .and_then(|url| url.remote_path())
                .map_or_else(|| PathBuf::from(typed), |place| place.to_path_buf());
        }
        // Over a server's folder the text is read on the server, as text.
        if let Some(place) = RemotePath::parse(&self.job.target) {
            let home = self.remote_home.as_deref().unwrap_or("/");
            return place.resolve_typed(typed, home).to_path_buf();
        }
        self.job.target.join(typed)
    }

    pub const fn lacks_space(&self) -> bool {
        matches!(self.refusal, Some(Refusal::NoSpace { .. }))
    }

    /// The overwrite credit depends on the policy, and a move on one drive needs
    /// no space at all, so a "not enough space" found before is asked again.
    pub fn change(&mut self, kind: TransferKind, on_conflict: OnConflict) {
        (self.job.kind, self.job.on_conflict) = (kind, on_conflict);
        self.refusal = self.refusal.filter(|_| !self.lacks_space());
    }

    pub fn toggle_list(&mut self) {
        self.list_open = !self.list_open;
        if self.list_open && self.source_facts.is_empty() {
            let listed = self.job.sources.iter().take(LISTED_NAMES);
            self.source_facts = listed.map(|source| Facts::of(source)).collect();
        }
    }

    /// Typing changes the target: what was counted for the old text and the
    /// refusal of the old text no longer hold.
    pub fn type_target(&mut self, text: String) {
        self.typed = text;
        self.checking = StopOnDrop::default();
        self.taken = None;
        self.same_names.clear();
        self.refusal = None;
    }

    /// The top-level names, as they are shown.
    pub fn names(&self) -> impl Iterator<Item = String> + '_ {
        let names = self
            .job
            .sources
            .iter()
            .filter_map(|source| source.file_name());
        names.map(|name| name.to_string_lossy().into_owned())
    }
}

#[cfg(test)]
mod tests;

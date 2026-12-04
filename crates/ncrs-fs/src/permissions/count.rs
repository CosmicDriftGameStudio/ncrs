//! Counting what a permissions change will do, before it runs: how many
//! entries it covers, how many already have the wanted rights and how many
//! belong to someone else and are skipped.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, Metadata};
use std::path::{Path, PathBuf};

use super::{edited, edits_below, Edits, PermissionEdit, PermissionPlan};

/// How many places the list of skipped entries names.
const PLACES_SHOWN: usize = 6;
/// How many owners of skipped entries are looked up by name.
const OWNERS_NAMED: usize = 3;
/// After how many entries the count reports how far it is.
const PROGRESS_EVERY: usize = 256;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkCount {
    /// Folders and regular files below the chosen folders, whatever the plan
    /// does with them. Links and special files are not counted.
    pub below_folders: usize,
    pub below_files: usize,
    /// The chosen entries and what the plan reaches below them.
    pub entries: usize,
    /// Of `entries`, those that already have the wanted rights.
    pub already_fitting: usize,
    /// Of `entries`, those the user does not own; they are skipped.
    pub foreign: usize,
    /// Where the skipped entries lie, relative to the chosen folder, most
    /// first.
    pub foreign_places: Vec<(String, usize)>,
    /// Who owns them: names, or the number where the system has none.
    pub foreign_owners: Vec<String>,
    /// What the run reports progress against.
    pub ticks: usize,
}

impl WorkCount {
    /// The entries a run will write.
    pub fn to_change(&self) -> usize {
        self.entries
            .saturating_sub(self.already_fitting)
            .saturating_sub(self.foreign)
    }
}

/// Entries of someone else cannot be changed, except by root.
#[cfg(unix)]
pub(in crate::permissions) fn is_foreign_uid(uid: u32) -> bool {
    let me = nix::unistd::geteuid().as_raw();
    me != 0 && uid != me
}

#[cfg(unix)]
pub(in crate::permissions) fn is_foreign(metadata: &Metadata) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    is_foreign_uid(metadata.uid())
}

#[cfg(not(unix))]
pub(in crate::permissions) fn is_foreign(_metadata: &Metadata) -> bool {
    false
}

#[cfg(unix)]
fn owner_of(metadata: &Metadata) -> Option<u32> {
    use std::os::unix::fs::MetadataExt as _;
    Some(metadata.uid())
}

#[cfg(not(unix))]
fn owner_of(_metadata: &Metadata) -> Option<u32> {
    None
}

#[cfg(unix)]
fn owner_name(uid: u32) -> String {
    nix::unistd::User::from_uid(nix::unistd::Uid::from_raw(uid))
        .ok()
        .flatten()
        .map_or_else(|| uid.to_string(), |user| user.name)
}

#[cfg(not(unix))]
fn owner_name(uid: u32) -> String {
    uid.to_string()
}

fn would_change(metadata: &Metadata, edit: &PermissionEdit) -> bool {
    edited(&mut metadata.permissions(), edit)
}

struct Counter<'a> {
    count: WorkCount,
    places: BTreeMap<String, usize>,
    owners: BTreeSet<u32>,
    stopped: &'a dyn Fn() -> bool,
    progress: &'a dyn Fn(usize),
}

impl Counter<'_> {
    /// One entry the plan reaches; `true` when it is skipped as someone
    /// else's. `place` is where it lies, for the list of skipped ones.
    fn visit(&mut self, found: Option<&Metadata>, edit: &PermissionEdit, place: String) -> bool {
        self.count.entries += 1;
        let Some(metadata) = found else {
            self.count.ticks += 1;
            return false;
        };
        if is_foreign(metadata) {
            self.count.foreign += 1;
            *self.places.entry(place).or_default() += 1;
            self.owners.extend(owner_of(metadata));
            return true;
        }
        self.count.ticks += 1;
        if !would_change(metadata, edit) {
            self.count.already_fitting += 1;
        }
        false
    }

    fn below(&mut self, folder: &Path, root: &Path, edits: &Edits) -> Option<()> {
        if (self.stopped)() {
            return None;
        }
        let Ok(children) = fs::read_dir(folder) else {
            return Some(());
        };
        for child in children.filter_map(Result::ok) {
            let Ok(found) = child.metadata() else {
                continue;
            };
            let is_folder = found.is_dir();
            if !is_folder && !found.is_file() {
                continue;
            }
            if is_folder {
                self.count.below_folders += 1;
            } else {
                self.count.below_files += 1;
            }
            let seen = self.count.below_folders + self.count.below_files;
            if seen.is_multiple_of(PROGRESS_EVERY) {
                (self.progress)(seen);
            }
            let wanted = if is_folder {
                edits.folders
            } else {
                edits.files
            };
            if let Some(edit) = wanted {
                self.visit(Some(&found), &edit, place_in(folder, root));
            }
            if is_folder {
                self.below(&child.path(), root, edits)?;
            }
        }
        Some(())
    }

    fn finish(mut self) -> WorkCount {
        let mut places: Vec<(String, usize)> = self.places.into_iter().collect();
        places.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.cmp(&right.0)));
        places.truncate(PLACES_SHOWN);
        self.count.foreign_places = places;
        self.count.foreign_owners = self
            .owners
            .iter()
            .take(OWNERS_NAMED)
            .map(|uid| owner_name(*uid))
            .collect();
        self.count
    }
}

fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// `folder` relative to the chosen folder `root`, or the name of `root` itself.
fn place_in(folder: &Path, root: &Path) -> String {
    match folder.strip_prefix(root) {
        Ok(relative) if !relative.as_os_str().is_empty() => relative.display().to_string(),
        _ => name_of(root),
    }
}

/// Walks what [`super::change_permissions`] would walk and only counts. `None`
/// once `stopped` says so, so that a count nobody waits for ends early.
pub fn count_work(
    chosen: &[PathBuf],
    plan: &PermissionPlan,
    stopped: &dyn Fn() -> bool,
) -> Option<WorkCount> {
    count_work_reporting(chosen, plan, stopped, &|_| {})
}

/// [`count_work`] that also tells how many entries below the chosen folders
/// it has seen, every [`PROGRESS_EVERY`] entries.
pub fn count_work_reporting(
    chosen: &[PathBuf],
    plan: &PermissionPlan,
    stopped: &dyn Fn() -> bool,
    progress: &dyn Fn(usize),
) -> Option<WorkCount> {
    let below = edits_below(plan);
    let mut counter = Counter {
        count: WorkCount::default(),
        places: BTreeMap::new(),
        owners: BTreeSet::new(),
        stopped,
        progress,
    };
    for path in chosen {
        let metadata = fs::symlink_metadata(path).ok();
        let touchable = metadata
            .as_ref()
            .is_none_or(|found| found.is_dir() || found.is_file());
        if touchable {
            let skipped = counter.visit(metadata.as_ref(), &plan.edit, name_of(path));
            // The run reports the entry itself even when it leaves it alone.
            counter.count.ticks += usize::from(skipped);
        } else {
            counter.count.entries += 1;
            counter.count.ticks += 1;
            counter.count.already_fitting += 1;
        }
        let is_real_folder = metadata.is_some_and(|found| found.is_dir());
        if let Some(edits) = below.filter(|_| is_real_folder) {
            counter.below(path, path, &edits)?;
        }
    }
    Some(counter.finish())
}

/// Whether the entry belongs to the user the app runs as. Always `false`
/// where owners are not users of the system.
#[cfg(unix)]
pub fn is_owned_by_me(path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    fs::symlink_metadata(path)
        .is_ok_and(|metadata| metadata.uid() == nix::unistd::geteuid().as_raw())
}

#[cfg(not(unix))]
pub fn is_owned_by_me(_path: &Path) -> bool {
    false
}

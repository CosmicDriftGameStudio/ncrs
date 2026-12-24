//! The rows the overview lists: one per entry of the scan, except the Downloads
//! folder, whose items are one row that opens the decide pane.

use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use ncrs_space::decide::DecideKind;
use ncrs_space::{CatalogId, Entry, EntryKind, Group, Holder, Scan};

/// A row under this many bytes is one of the small ones a group folds into a single line.
pub const SMALL_ROW_BYTES: u64 = 100_000_000;

/// A group folds its small rows only when there are at least this many.
pub const MIN_SMALL_ROWS: usize = 3;

/// The groups in the order the overview shows them.
pub const GROUP_ORDER: [Group; 4] = [Group::Safe, Group::Worktrees, Group::Decide, Group::InUse];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowKind {
    Catalog(CatalogId),
    /// The branch of a merged worktree.
    Worktree(String),
    /// All the items of the Downloads folder.
    Downloads,
    BigFolder,
    /// A folder of a known kind that needs its own words: logs, simulators, backups, models.
    Place(DecideKind),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayRow {
    pub path: PathBuf,
    pub group: Group,
    pub kind: RowKind,
    pub bytes: u64,
    /// The places in `Scan::entries` the row stands for.
    pub entries: Vec<usize>,
    /// The folders of those entries: what a run logs for the row, one line each.
    pub members: Vec<PathBuf>,
    pub modified: Option<SystemTime>,
    pub held_by: Vec<Holder>,
    pub partial: bool,
}

impl DisplayRow {
    /// What a delete of the tab may remove: safe folders and merged worktrees, and what a
    /// running program holds, once the user answered the question about it.
    pub const fn is_deletable(&self) -> bool {
        matches!(self.group, Group::Safe | Group::Worktrees | Group::InUse)
    }

    /// Own files and folders: they go to the trash, after a result, with a question first.
    pub fn is_trashable(&self) -> bool {
        self.group == Group::Decide && self.can_trash()
    }

    /// Whether the folder may be opened to choose what goes to the trash.
    pub fn can_trash(&self) -> bool {
        !matches!(&self.kind, RowKind::Place(kind) if !kind.can_trash())
    }

    /// The row as a stop of the keyboard.
    pub fn stop(&self) -> SpaceStop {
        if self.kind == RowKind::Catalog(CatalogId::CargoTargetHome) {
            SpaceStop::Builds
        } else {
            SpaceStop::Row(self.path.clone())
        }
    }

    pub fn name(&self) -> String {
        match &self.kind {
            RowKind::Worktree(branch) => branch.clone(),
            RowKind::Catalog(_) | RowKind::Downloads | RowKind::BigFolder | RowKind::Place(_) => {
                folder_name(&self.path)
            }
        }
    }
}

/// The last part of the path, or the whole path when it has none.
pub fn folder_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// One stop of the keyboard in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpaceStop {
    Head(Group),
    /// The line that stands for the small rows of the group.
    Small(Group),
    /// The line that stands for the rows after the first ones.
    More(Group),
    /// The row of the folder at this path.
    Row(PathBuf),
    /// The one row of the old Rust builds: the folder its path names changes with every measure.
    Builds,
}

impl SpaceStop {
    fn place(&self) -> (usize, u8, Option<&Path>) {
        match self {
            Self::Head(group) => (rank(*group), 0, None),
            Self::Small(group) => (rank(*group), 1, None),
            Self::More(group) => (rank(*group), 2, None),
            Self::Row(path) => (GROUP_ORDER.len(), 3, Some(path)),
            Self::Builds => (GROUP_ORDER.len(), 4, None),
        }
    }
}

impl Ord for SpaceStop {
    fn cmp(&self, other: &Self) -> Ordering {
        self.place().cmp(&other.place())
    }
}

impl PartialOrd for SpaceStop {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn rank(group: Group) -> usize {
    GROUP_ORDER
        .iter()
        .position(|g| *g == group)
        .unwrap_or(GROUP_ORDER.len())
}

/// The rows of a scan, by group and then by size. In the Store build the worktrees and the
/// simulators are left out: ncrs cannot remove them there.
pub fn rows_of(scan: &Scan, home: &Path, store_build: bool) -> Vec<DisplayRow> {
    let downloads = home.join("Downloads");
    let mut rows: Vec<DisplayRow> = Vec::new();
    for (place, entry) in scan.entries.iter().enumerate() {
        if store_build && is_removed_in_store_build(entry) {
            continue;
        }
        if matches!(entry.kind, EntryKind::Decide(_)) && entry.path.starts_with(&downloads) {
            match rows.iter_mut().find(|row| row.kind == RowKind::Downloads) {
                Some(row) => {
                    row.bytes = row.bytes.saturating_add(entry.size.bytes);
                    row.modified = row.modified.max(entry.modified);
                    row.partial |= entry.size.partial;
                    row.entries.push(place);
                    row.members.push(entry.path.clone());
                }
                None => rows.push(row_of(downloads.clone(), RowKind::Downloads, entry, place)),
            }
            continue;
        }
        let kind = match &entry.kind {
            EntryKind::Catalog(id) => RowKind::Catalog(*id),
            EntryKind::Worktree(worktree) => RowKind::Worktree(worktree.branch.clone()),
            EntryKind::Decide(
                kind @ (DecideKind::SessionLogs
                | DecideKind::Simulators
                | DecideKind::Backups
                | DecideKind::ModelCache),
            ) => RowKind::Place(kind.clone()),
            EntryKind::Decide(_) => RowKind::BigFolder,
        };
        rows.push(row_of(entry.path.clone(), kind, entry, place));
    }
    let (homes, mut others): (Vec<DisplayRow>, Vec<DisplayRow>) = rows
        .into_iter()
        .partition(|row| row.kind == RowKind::Catalog(CatalogId::CargoTargetHome));
    others.extend(merge_old_builds(homes));
    others.sort_by(|left, right| {
        rank(left.group)
            .cmp(&rank(right.group))
            .then(right.bytes.cmp(&left.bytes))
    });
    others
}

fn is_removed_in_store_build(entry: &Entry) -> bool {
    matches!(
        entry.kind,
        EntryKind::Worktree(_) | EntryKind::Catalog(CatalogId::UnavailableSimulators)
    )
}

fn row_of(path: PathBuf, kind: RowKind, entry: &Entry, place: usize) -> DisplayRow {
    DisplayRow {
        path,
        group: entry.group,
        kind,
        bytes: entry.size.bytes,
        entries: vec![place],
        members: vec![entry.path.clone()],
        modified: entry.modified,
        held_by: entry.held_by.clone(),
        partial: entry.size.partial,
    }
}

/// The Rust builds of old worktrees are one row, with the sum of their sizes; its path is the
/// first folder, so no other row has it too; a run still deletes and logs every folder of it.
fn merge_old_builds(homes: Vec<DisplayRow>) -> Option<DisplayRow> {
    let mut parts = homes.into_iter();
    let mut merged = parts.next()?;
    for part in parts {
        merged.bytes = merged.bytes.saturating_add(part.bytes);
        merged.modified = merged.modified.max(part.modified);
        merged.held_by.extend(part.held_by);
        merged.partial |= part.partial;
        merged.entries.extend(part.entries);
        merged.members.extend(part.members);
    }
    Some(merged)
}

/// The filter is a part of the name or of the path, in any case.
pub fn matches_filter(row: &DisplayRow, filter: &str) -> bool {
    let wanted = filter.trim().to_lowercase();
    wanted.is_empty()
        || row.name().to_lowercase().contains(&wanted)
        || row.path.to_string_lossy().to_lowercase().contains(&wanted)
}

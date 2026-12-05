//! The names a copy has in common with its target, and what each side holds:
//! the facts the confirmation and the conflict dialog compare.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use ncrs_fs::remote::RemotePath;

/// How long the walk through two folders may take before the dialog says
/// "possible" instead of counting.
pub const OVERLAP_BUDGET: Duration = Duration::from_secs(2);

/// How many files of an overlap are kept for the list "Which?".
pub const OVERLAP_ROWS: usize = 300;

/// What is known of one side of a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Facts {
    pub is_dir: bool,
    pub size: Option<u64>,
    pub modified: Option<SystemTime>,
}

impl Facts {
    /// Read without following a link.
    pub fn of(path: &Path) -> Option<Self> {
        let meta = std::fs::symlink_metadata(path).ok()?;
        Some(Self {
            is_dir: meta.is_dir(),
            size: meta.is_file().then_some(meta.len()),
            modified: meta.modified().ok(),
        })
    }
}

/// Which side of a name is newer, by whole seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    TargetNewer,
    TargetOlder,
    Same,
}

fn whole_seconds(time: SystemTime) -> Option<u64> {
    time.duration_since(SystemTime::UNIX_EPOCH)
        .ok()
        .map(|since| since.as_secs())
}

/// How the entry in the target compares with the one coming. `None` where a
/// date is missing: nothing is claimed then.
pub fn mark(source: Option<SystemTime>, target: Option<SystemTime>) -> Option<Mark> {
    let (new, old) = (whole_seconds(source?)?, whole_seconds(target?)?);
    Some(match old.cmp(&new) {
        std::cmp::Ordering::Greater => Mark::TargetNewer,
        std::cmp::Ordering::Less => Mark::TargetOlder,
        std::cmp::Ordering::Equal => Mark::Same,
    })
}

/// One file that a folder and the folder it merges into both have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverlapRow {
    pub name: String,
    pub source: Option<SystemTime>,
    pub target: Option<SystemTime>,
    pub mark: Mark,
}

/// What two folders that meet have in common.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Overlap {
    pub both: usize,
    pub target_newer: usize,
    pub target_older: usize,
    pub same: usize,
    pub only_target: usize,
    pub source_files: usize,
    pub source_bytes: u64,
    pub target_files: usize,
    pub target_bytes: u64,
    /// The files in both, the newer in the target first, at most [`OVERLAP_ROWS`].
    pub rows: Vec<OverlapRow>,
}

/// A file of a walk: its path below the folder, its size and date.
struct Walked {
    below: PathBuf,
    size: u64,
    modified: Option<SystemTime>,
}

/// The files below `root` (links count as files, not followed), or `None`
/// when the time or the cancel flag ran out.
fn walk(root: &Path, until: Instant, cancel: &AtomicBool) -> Option<Vec<Walked>> {
    let mut found = Vec::new();
    let mut pending = vec![PathBuf::new()];
    while let Some(below) = pending.pop() {
        let Ok(listing) = std::fs::read_dir(root.join(&below)) else {
            continue;
        };
        for entry in listing.flatten() {
            if cancel.load(Ordering::Relaxed) || Instant::now() >= until {
                return None;
            }
            let Ok(meta) = entry.metadata() else { continue };
            let path = below.join(entry.file_name());
            if meta.is_dir() {
                pending.push(path);
            } else {
                found.push(Walked {
                    below: path,
                    size: if meta.is_file() { meta.len() } else { 0 },
                    modified: meta.modified().ok(),
                });
            }
        }
    }
    Some(found)
}

/// Walks the folder `source` and the folder `target` it merges into, within
/// `budget`. `None` when that is not enough or a side is not a folder here.
pub fn overlap(
    source: &Path,
    target: &Path,
    budget: Duration,
    cancel: &AtomicBool,
) -> Option<Overlap> {
    if RemotePath::parse(source).is_some() || RemotePath::parse(target).is_some() {
        return None;
    }
    let until = Instant::now() + budget;
    let coming = walk(source, until, cancel)?;
    let there = walk(target, until, cancel)?;
    let mut found = Overlap {
        source_files: coming.len(),
        source_bytes: coming.iter().map(|file| file.size).sum(),
        target_files: there.len(),
        target_bytes: there.iter().map(|file| file.size).sum(),
        ..Overlap::default()
    };
    let target_dates: std::collections::HashMap<&Path, Option<SystemTime>> = there
        .iter()
        .map(|file| (file.below.as_path(), file.modified))
        .collect();
    for file in &coming {
        let Some(target_date) = target_dates.get(file.below.as_path()) else {
            continue;
        };
        found.both += 1;
        let Some(how) = mark(file.modified, *target_date) else {
            continue;
        };
        match how {
            Mark::TargetNewer => found.target_newer += 1,
            Mark::TargetOlder => found.target_older += 1,
            Mark::Same => found.same += 1,
        }
        found.rows.push(OverlapRow {
            name: file.below.display().to_string(),
            source: file.modified,
            target: *target_date,
            mark: how,
        });
    }
    found.only_target = found.target_files.saturating_sub(found.both);
    found.rows.sort_by_key(|row| match row.mark {
        Mark::TargetNewer => 0,
        Mark::TargetOlder => 1,
        Mark::Same => 2,
    });
    found.rows.truncate(OVERLAP_ROWS);
    Some(found)
}

/// One top-level name of the selection that the target has already.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SameName {
    /// The name in the target, which is the one that collides.
    pub name: String,
    pub source: Option<Facts>,
    pub target: Option<Facts>,
    /// A folder onto a folder: what the two have in common. `None` when it
    /// could not be counted in time or at all.
    pub overlap: Option<Overlap>,
}

impl SameName {
    pub fn mark(&self) -> Option<Mark> {
        mark(self.source?.modified, self.target?.modified)
    }

    pub fn is_folder_pair(&self) -> bool {
        self.source.is_some_and(|side| side.is_dir) && self.target.is_some_and(|side| side.is_dir)
    }
}

/// The names `sources` take in `target` that are taken there. Folders that
/// meet are walked within one shared budget.
pub fn find_same_names(sources: &[PathBuf], target: &Path, cancel: &AtomicBool) -> Vec<SameName> {
    let names: Vec<Option<OsString>> = ncrs_fs::flat_names::flat_names(sources);
    let until = Instant::now() + OVERLAP_BUDGET;
    let mut found = Vec::new();
    for (source, flat) in sources.iter().zip(names) {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let Some(name) = flat else { continue };
        let landing = target.join(&name);
        let Some(there) = Facts::of(&landing) else {
            continue;
        };
        let coming = Facts::of(source);
        let both_folders = there.is_dir && coming.is_some_and(|side| side.is_dir);
        let overlap = both_folders
            .then(|| {
                let left = until.saturating_duration_since(Instant::now());
                overlap(source, &landing, left, cancel)
            })
            .flatten();
        found.push(SameName {
            name: name.to_string_lossy().into_owned(),
            source: coming,
            target: Some(there),
            overlap,
        });
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn dated(path: &Path, content: &str, seconds: u64) {
        fs::write(path, content).unwrap();
        fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds))
            .unwrap();
    }

    #[test]
    fn the_mark_says_which_side_is_newer_and_claims_nothing_without_dates() {
        let at = |seconds| Some(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds));
        assert_eq!(mark(at(1), at(2)), Some(Mark::TargetNewer));
        assert_eq!(mark(at(2), at(1)), Some(Mark::TargetOlder));
        assert_eq!(mark(at(2), at(2)), Some(Mark::Same));
        assert_eq!(mark(None, at(2)), None);
    }

    #[test]
    fn two_folders_that_meet_are_compared_file_by_file() {
        let root = tempfile::tempdir().unwrap();
        let (from, to) = (root.path().join("from/d"), root.path().join("to/d"));
        fs::create_dir_all(from.join("sub")).unwrap();
        fs::create_dir_all(&to).unwrap();
        dated(&from.join("a.txt"), "a", 100);
        dated(&to.join("a.txt"), "a", 200);
        dated(&from.join("b.txt"), "b", 200);
        dated(&to.join("b.txt"), "b", 100);
        dated(&from.join("sub/c.txt"), "c", 100);
        dated(&to.join("c.txt"), "c", 100);
        dated(&to.join("only.txt"), "only", 100);

        let found = overlap(&from, &to, OVERLAP_BUDGET, &AtomicBool::new(false)).unwrap();

        assert_eq!(
            (
                found.both,
                found.target_newer,
                found.target_older,
                found.same
            ),
            (2, 1, 1, 0)
        );
        assert_eq!(found.only_target, 2);
        assert_eq!((found.source_files, found.target_files), (3, 4));
        assert_eq!(
            found.rows.first().map(|row| row.name.as_str()),
            Some("a.txt")
        );
    }

    #[test]
    fn a_walk_that_is_cancelled_counts_nothing() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("a")).unwrap();
        fs::write(root.path().join("a/x"), "x").unwrap();
        assert_eq!(
            overlap(
                &root.path().join("a"),
                &root.path().join("a"),
                OVERLAP_BUDGET,
                &AtomicBool::new(true)
            ),
            None
        );
    }

    #[test]
    fn the_same_names_carry_both_sides_and_the_overlap_of_a_folder() {
        let root = tempfile::tempdir().unwrap();
        let (from, to) = (root.path().join("from"), root.path().join("to"));
        fs::create_dir_all(from.join("Strand")).unwrap();
        fs::create_dir_all(to.join("Strand")).unwrap();
        dated(&from.join("img.jpg"), "new", 100);
        dated(&to.join("img.jpg"), "old!", 200);
        dated(&from.join("free.jpg"), "free", 100);
        dated(&from.join("Strand/x"), "x", 100);
        dated(&to.join("Strand/x"), "x", 100);

        let found = find_same_names(
            &[
                from.join("img.jpg"),
                from.join("free.jpg"),
                from.join("Strand"),
            ],
            &to,
            &AtomicBool::new(false),
        );

        let names: Vec<&str> = found.iter().map(|same| same.name.as_str()).collect();
        assert_eq!(names, ["img.jpg", "Strand"]);
        assert_eq!(found[0].mark(), Some(Mark::TargetNewer));
        assert_eq!(found[0].target.and_then(|side| side.size), Some(4));
        assert!(found[1].is_folder_pair());
        assert_eq!(found[1].overlap.as_ref().map(|o| o.both), Some(1));
    }
}

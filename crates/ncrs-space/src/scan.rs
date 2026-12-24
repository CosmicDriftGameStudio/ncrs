use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use ncrs_config::space::SpaceSettings;
use ncrs_core::FolderSize;
use ncrs_fs::{WalkRules, RUNNING_REPORT_INTERVAL};
use ncrs_os_probe::{FolderUse, Holder, VolumeSpace};

use crate::catalog::{catalog_for, touches_protected, CatalogId, Os};
use crate::checks::{device_of, runs_tool, ProcessSource, FOLDER_USE_LIMIT};
use crate::decide::{home_walk_folders, DecideKind, DecideProgress, DECIDE_FIXED_STEPS};
use crate::drives::drive_name_of;
use crate::facts::{EntryFacts, UseCheck};
use crate::limited::{measure_within, PLACE_LIMIT};
use crate::parallel::run_parallel;
use crate::simulators::{device_bytes, Availability};
use crate::worktrees::{
    judge_worktrees, worktree_roots, KeptWorktree, MeasuredWorktree, WorktreeRoot, WorktreeSpace,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Group {
    Safe,
    Worktrees,
    Decide,
    InUse,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryKind {
    Catalog(CatalogId),
    Worktree(WorktreeSpace),
    Decide(DecideKind),
}

/// One measured folder. `size`, `modified` and `device` are what the check before the delete compares against.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: PathBuf,
    pub group: Group,
    pub kind: EntryKind,
    pub size: FolderSize,
    pub modified: Option<SystemTime>,
    pub device: Option<u64>,
    pub held_by: Vec<Holder>,
    pub facts: EntryFacts,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scan {
    pub volume: VolumeSpace,
    /// The label of the measured drive; empty when it is not known.
    pub volume_name: String,
    /// The worktree folders with how many worktrees go and how many stay; empty when worktrees are off.
    pub worktree_roots: Vec<WorktreeRoot>,
    pub entries: Vec<Entry>,
    pub partial: bool,
    /// `false` when the running processes cannot be listed (App Store build): nothing
    /// is held back as in use, and the delete asks the user to confirm that.
    pub processes_known: bool,
    pub measured_at: SystemTime,
    pub took: Duration,
}

#[derive(Debug, Clone)]
pub struct ScanRequest {
    pub os: Os,
    pub home: PathBuf,
    pub repos: Vec<PathBuf>,
    pub settings: SpaceSettings,
}

/// How far a measure has come: the bytes counted so far (they only grow), the steps finished of
/// the `total` that is known before the first folder is measured, and the folder most recently
/// started that is still being measured.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MeasureProgress {
    pub bytes: u64,
    pub done: usize,
    pub total: usize,
    pub current: Option<PathBuf>,
    /// The drive as the disk reported it when this measure began; the figure of the head reads it
    /// instead of the one of an earlier measure.
    pub volume: Option<VolumeSpace>,
}

/// Blocking; run on a worker thread. `None` when `stop` was set.
///
/// An entry whose use cannot be known (a folder that could not be checked) is listed as
/// in use without a holder. Without a process list no catalog entry is moved to in use;
/// the delete then needs the user's confirm (`UnknownUse::AllowAfterConfirm`).
pub fn scan(
    request: &ScanRequest,
    probes: &dyn ProcessSource,
    stop: &Arc<AtomicBool>,
    on_running: impl FnMut(MeasureProgress),
) -> Option<Scan> {
    scan_reporting(request, probes, stop, on_running, |_| {})
}

/// One worktree of the scan, judged by git and measured: the entry for the result, or the
/// worktree that stays.
enum WorktreeOutcome {
    Merged(Box<(WorktreeSpace, Option<Entry>)>),
    Kept(KeptWorktree),
}

/// [`scan`] that also hands each entry over as soon as its folder is measured: the catalog places
/// first, then the worktrees, then what the user decides on. The entries are those of the result,
/// without the ones the result leaves out.
///
/// The places and the worktrees are measured at once on several threads; `on_running` and
/// `on_found` are called on the calling thread only. The result does not depend on the order
/// the folders finish in.
pub fn scan_reporting(
    request: &ScanRequest,
    probes: &dyn ProcessSource,
    stop: &Arc<AtomicBool>,
    mut on_running: impl FnMut(MeasureProgress),
    mut on_found: impl FnMut(&Entry),
) -> Option<Scan> {
    let started = Instant::now();
    let settings = &request.settings;
    let volume = ncrs_os_probe::volume_space(&request.home).ok();
    let mut partial = volume.is_none();
    let home_device = std::fs::symlink_metadata(&request.home)
        .ok()
        .and_then(|metadata| device_of(&request.home, &metadata));
    let processes = probes.processes();
    let processes_known = processes.is_some();
    let env = |name: &str| std::env::var_os(name);
    // The App Store build may not let git write, so removing a worktree would always fail: offer none.
    let judged = if settings.show_worktrees && !cfg!(feature = "sandbox") {
        judge_worktrees(&request.repos, stop)
    } else {
        Vec::new()
    };
    if stop.load(Ordering::Relaxed) {
        return None;
    }
    let merged_paths: Vec<PathBuf> = judged
        .iter()
        .filter(|worktree| worktree.can_go())
        .map(|worktree| worktree.path.clone())
        .collect();
    let places = catalog_for(
        request.os,
        &request.home,
        &env,
        &request.repos,
        settings,
        &merged_paths,
    );
    let admitted = |entry: &Entry| {
        !touches_protected(&entry.path, &settings.never_touch)
            && (settings.other_drives
                || home_device.is_none()
                || entry.device.is_none()
                || entry.device == home_device)
    };

    let walk_steps = home_walk_folders(&request.home, settings).len();
    let total = places.len() + judged.len() + DECIDE_FIXED_STEPS + walk_steps;
    let mut last_bytes: u64 = 0;
    let mut report = |bytes: u64, done: usize, current: Option<&Path>| {
        last_bytes = last_bytes.max(bytes);
        on_running(MeasureProgress {
            bytes: last_bytes,
            done,
            total,
            current: current.map(Path::to_path_buf),
            volume,
        });
    };

    report(0, 0, None);

    let mut entries: Vec<Entry> = Vec::new();
    let mut found_places: Vec<Option<Entry>> = places.iter().map(|_| None).collect();
    let mut known: HashMap<PathBuf, FolderSize> = HashMap::new();
    let mut counted = run_parallel(
        &places,
        stop,
        |place| place.path.as_path(),
        |place, publish| measure(&place.path, place.id, stop, publish),
        |measured| measured.as_ref().map_or(0, |found| found.size.bytes),
        &mut |bytes, done, current| report(bytes, done, current),
        |index, measured| {
            let (Some(found), Some(place)) = (measured, places.get(index)) else {
                return;
            };
            known.insert(place.path.clone(), found.size);
            if found.size.bytes == 0 {
                return;
            }
            let (group, held_by, use_check) = if processes.is_some() {
                use_of(
                    &place.path,
                    place.tools,
                    processes.as_deref(),
                    probes,
                    Group::Safe,
                )
            } else {
                (Group::Safe, Vec::new(), UseCheck::NotChecked)
            };
            let entry = Entry {
                path: place.path.clone(),
                group,
                kind: EntryKind::Catalog(place.id),
                size: found.size,
                modified: found.modified,
                device: found.device,
                held_by,
                facts: EntryFacts {
                    use_check,
                    last_used: found.modified,
                    ..EntryFacts::default()
                },
            };
            if admitted(&entry) {
                on_found(&entry);
                if let Some(slot) = found_places.get_mut(index) {
                    *slot = Some(entry);
                }
            }
        },
    )?;
    entries.extend(found_places.into_iter().flatten());

    let mut worktrees_in_use: HashSet<PathBuf> = HashSet::new();
    let mut outcomes: Vec<Option<WorktreeOutcome>> = judged.iter().map(|_| None).collect();
    let places_done = places.len();
    let mut worktree_sizes: HashMap<PathBuf, FolderSize> = HashMap::new();
    let measured_places = |path: &Path| known.get(path).copied();
    let worktrees_counted = run_parallel(
        &judged,
        stop,
        |worktree| worktree.path.as_path(),
        |worktree, publish| {
            worktree.clone().measure(
                stop,
                RUNNING_REPORT_INTERVAL,
                0,
                &measured_places,
                &mut |bytes| {
                    publish(bytes);
                },
            )
        },
        MeasuredWorktree::bytes,
        &mut |bytes, done, current| {
            report(counted.saturating_add(bytes), places_done + done, current);
        },
        |index, measured| {
            match &measured {
                MeasuredWorktree::Merged(worktree) => {
                    worktree_sizes.insert(worktree.path.clone(), worktree.size);
                }
                MeasuredWorktree::Kept(stays) => {
                    worktree_sizes.insert(stays.path.clone(), stays.size);
                }
            }
            let outcome = match measured {
                MeasuredWorktree::Merged(worktree) => {
                    let device = std::fs::symlink_metadata(&worktree.path)
                        .ok()
                        .and_then(|metadata| device_of(&worktree.path, &metadata));
                    let (group, held_by, use_check) = use_of(
                        &worktree.path,
                        &[],
                        processes.as_deref(),
                        probes,
                        Group::Worktrees,
                    );
                    if group == Group::InUse {
                        worktrees_in_use.insert(worktree.path.clone());
                    }
                    let entry = Entry {
                        path: worktree.path.clone(),
                        group,
                        size: worktree.size,
                        modified: worktree.modified,
                        device,
                        held_by,
                        facts: EntryFacts {
                            use_check,
                            last_used: worktree.modified,
                            ..EntryFacts::default()
                        },
                        kind: EntryKind::Worktree(worktree.clone()),
                    };
                    let shown = admitted(&entry).then(|| {
                        on_found(&entry);
                        entry
                    });
                    WorktreeOutcome::Merged(Box::new((worktree, shown)))
                }
                MeasuredWorktree::Kept(stays) => WorktreeOutcome::Kept(stays),
            };
            if let Some(slot) = outcomes.get_mut(index) {
                *slot = Some(outcome);
            }
        },
    )?;
    counted = counted.saturating_add(worktrees_counted);
    let mut merged: Vec<WorktreeSpace> = Vec::new();
    let mut kept: Vec<KeptWorktree> = Vec::new();
    for outcome in outcomes.into_iter().flatten() {
        match outcome {
            WorktreeOutcome::Merged(merged_one) => {
                let (worktree, shown) = *merged_one;
                merged.push(worktree);
                entries.extend(shown);
            }
            WorktreeOutcome::Kept(stays) => kept.push(stays),
        }
    }
    let worktree_roots = worktree_roots(&merged, &worktrees_in_use, &kept);

    known.extend(worktree_sizes);
    let steps_before = places.len() + judged.len();
    let mut step: (usize, Option<PathBuf>) = (steps_before, None);
    let decide = crate::decide::decide_entries_reporting(
        &request.home,
        settings,
        &known,
        stop,
        &mut |progress| {
            let bytes = match progress {
                DecideProgress::Step { index, path } => {
                    step = (steps_before + index, path.map(Path::to_path_buf));
                    counted
                }
                DecideProgress::Bytes(bytes) => counted.saturating_add(bytes),
            };
            report(bytes, step.0, step.1.as_deref());
        },
    );
    if stop.load(Ordering::Relaxed) {
        return None;
    }
    report(counted, total, None);
    for entry in decide.into_iter().filter(|entry| admitted(entry)) {
        on_found(&entry);
        entries.push(entry);
    }
    partial |= entries.iter().any(|entry| entry.size.partial);
    entries.sort_by_key(|left| std::cmp::Reverse(left.size.bytes));

    Some(Scan {
        volume: volume.unwrap_or(VolumeSpace {
            total: 0,
            available: 0,
        }),
        volume_name: drive_name_of(&request.home, &request.home).unwrap_or_default(),
        worktree_roots,
        entries,
        partial,
        processes_known,
        measured_at: SystemTime::now(),
        took: started.elapsed(),
    })
}

struct Measured {
    size: FolderSize,
    modified: Option<SystemTime>,
    device: Option<u64>,
}

/// `None` when stopped; `Some(None)` when the path is gone or is a symlink. `publish` takes the
/// bytes counted so far.
fn measure(
    path: &Path,
    id: CatalogId,
    stop: &AtomicBool,
    publish: &dyn Fn(u64),
) -> Option<Option<Measured>> {
    let Ok(metadata) = std::fs::symlink_metadata(path) else {
        return Some(None);
    };
    if metadata.file_type().is_symlink() {
        return Some(None);
    }
    let size = if id == CatalogId::UnavailableSimulators {
        FolderSize {
            bytes: device_bytes(path, Availability::Unavailable, stop)?,
            partial: false,
        }
    } else if metadata.is_dir() {
        let tree = measure_within(
            path,
            stop,
            0,
            PLACE_LIMIT,
            RUNNING_REPORT_INTERVAL,
            &WalkRules::NONE,
            |bytes, _| publish(bytes),
        )?;
        tree.total
    } else {
        FolderSize {
            bytes: metadata.len(),
            partial: false,
        }
    };
    Some(Some(Measured {
        size,
        modified: metadata.modified().ok(),
        device: device_of(path, &metadata),
    }))
}

/// The group the entry is in, who holds it, and the answer of the check. A running tool or an
/// open file moves it to `InUse`; an answer that cannot be had does too, with no holder.
fn use_of(
    path: &Path,
    tools: &[&str],
    processes: Option<&[Holder]>,
    probes: &dyn ProcessSource,
    group: Group,
) -> (Group, Vec<Holder>, UseCheck) {
    let Some(running) = processes else {
        return (Group::InUse, Vec::new(), UseCheck::NotChecked);
    };
    let tool_holders: Vec<Holder> = running
        .iter()
        .filter(|holder| runs_tool(holder, tools))
        .cloned()
        .collect();
    if !tool_holders.is_empty() {
        return (
            Group::InUse,
            tool_holders.clone(),
            UseCheck::Held(tool_holders),
        );
    }
    match probes.folder_use(path, FOLDER_USE_LIMIT) {
        FolderUse::Free => (group, Vec::new(), UseCheck::Free),
        FolderUse::Held(holders) => (Group::InUse, holders.clone(), UseCheck::Held(holders)),
        FolderUse::Unknown(why) => (Group::InUse, Vec::new(), UseCheck::Unknown(why)),
    }
}

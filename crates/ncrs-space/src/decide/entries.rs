use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Instant, SystemTime};

use ncrs_config::space::{Depth, SpaceSettings};
use ncrs_core::FolderSize;
use ncrs_fs::{MeasuredTree, WalkRules};

use crate::limited::{measure_within, HOME_FOLDER_LIMIT, HOME_WALK_LIMIT};

use super::named::named_entries;
use super::{
    sort_downloads_with, DecideKind, DownloadGroups, DownloadItem, InstalledApps, Matched,
    SystemInstalledApps,
};
use crate::catalog::touches_protected;
use crate::facts::{DecideReason, EntryFacts};
use crate::scan::{Entry, EntryKind, Group};

/// A folder of your own counts as big from here on.
const BIG_FOLDER_BYTES: u64 = 500 * 1024 * 1024;
const AUTO_DEPTH: usize = 3;

/// The entries for the Decide group: sorted downloads, the known folders of your own
/// (session logs, backups, models, simulators) and big folders below home. Facts only;
/// nothing is judged beyond size, date and the group rules.
pub fn decide_entries(home: &Path, settings: &SpaceSettings, stop: &AtomicBool) -> Vec<Entry> {
    decide_entries_reporting(home, settings, &HashMap::new(), stop, &mut |_| {})
}

/// The steps [`decide_entries_reporting`] reports before the walk over home: the downloads and
/// the known folders. The walk adds one step per folder of [`home_walk_folders`].
pub const DECIDE_FIXED_STEPS: usize = 2;

/// What [`decide_entries_reporting`] tells while it works.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecideProgress<'a> {
    /// Step `index` begins (the walk over home has one step per folder, from
    /// [`DECIDE_FIXED_STEPS`] on); `path` is the folder it measures, if one.
    Step {
        index: usize,
        path: Option<&'a Path>,
    },
    /// Bytes counted so far in the walk over home.
    Bytes(u64),
}

/// [`decide_entries`] that reports its steps and the progress of the walk over home. Folders in
/// `measured_before` (measured before, with their size) are not read again by that walk.
pub fn decide_entries_reporting(
    home: &Path,
    settings: &SpaceSettings,
    measured_before: &HashMap<PathBuf, FolderSize>,
    stop: &AtomicBool,
    on_progress: &mut dyn FnMut(DecideProgress<'_>),
) -> Vec<Entry> {
    let downloads = home.join("Downloads");
    on_progress(DecideProgress::Step {
        index: 0,
        path: Some(&downloads),
    });
    let mut entries = downloads_entries(
        &downloads,
        &SystemInstalledApps::new(home),
        &[home.join("Documents")],
        stop,
    );
    on_progress(DecideProgress::Step {
        index: 1,
        path: None,
    });
    let named = named_entries(home, settings, stop);
    let named_paths: Vec<PathBuf> = named.iter().map(|entry| entry.path.clone()).collect();
    entries.extend(named);
    entries.extend(big_folder_entries(
        home,
        &downloads,
        &named_paths,
        settings,
        measured_before,
        stop,
        on_progress,
    ));
    entries.sort_by_key(|first| std::cmp::Reverse(first.size.bytes));
    entries
}

fn downloads_entries(
    folder: &Path,
    apps: &dyn InstalledApps,
    also_look_in: &[PathBuf],
    stop: &AtomicBool,
) -> Vec<Entry> {
    entries_of_groups(sort_downloads_with(
        folder,
        apps,
        stop,
        SystemTime::now(),
        also_look_in,
    ))
}

/// One entry per item of the groups, in the order of the groups.
pub fn entries_of_groups(groups: DownloadGroups) -> Vec<Entry> {
    let mut entries = Vec::new();
    let mut add = |item: &DownloadItem, kind: DecideKind, reason: DecideReason| {
        entries.push(entry_of(item, kind, reason));
    };
    for matched in &groups.installed {
        let reason = match &matched.installed {
            Some(app) => DecideReason::Installed(app.clone()),
            None => DecideReason::Other,
        };
        add(&matched.item, DecideKind::InstalledApp, reason);
    }
    for matched in &groups.unpacked {
        add(
            &matched.item,
            DecideKind::Unpacked,
            DecideReason::Unpacked {
                folder: matched.with.clone(),
            },
        );
    }
    for set in &groups.duplicates {
        for item in &set.extra {
            add(
                item,
                DecideKind::Duplicate,
                DecideReason::Duplicate {
                    copy: set.keep.path.clone(),
                    in_downloads: true,
                },
            );
        }
    }
    for Matched { item, with, .. } in &groups.elsewhere {
        add(
            item,
            DecideKind::Duplicate,
            DecideReason::Duplicate {
                copy: with.clone(),
                in_downloads: false,
            },
        );
    }
    for item in &groups.untouched_year {
        add(item, DecideKind::UntouchedYear, DecideReason::UntouchedYear);
    }
    for item in &groups.rest {
        add(item, DecideKind::Other, DecideReason::Other);
    }
    entries
}

fn entry_of(item: &DownloadItem, kind: DecideKind, reason: DecideReason) -> Entry {
    Entry {
        path: item.path.clone(),
        group: Group::Decide,
        kind: EntryKind::Decide(kind),
        size: FolderSize {
            bytes: item.size,
            partial: false,
        },
        modified: item.modified,
        device: device_of_path(&item.path),
        held_by: Vec::new(),
        facts: EntryFacts {
            last_used: item.last_opened.or(item.touched),
            last_opened: item.last_opened,
            open_count: item.open_count,
            reason: Some(reason),
            ..EntryFacts::default()
        },
    }
}

fn big_folder_entries(
    home: &Path,
    downloads: &Path,
    named: &[PathBuf],
    settings: &SpaceSettings,
    measured_before: &HashMap<PathBuf, FolderSize>,
    stop: &AtomicBool,
    on_progress: &mut dyn FnMut(DecideProgress<'_>),
) -> Vec<Entry> {
    let depth = match settings.depth {
        Depth::Auto => AUTO_DEPTH,
        Depth::Levels(levels) => usize::from(levels).max(1),
    };
    // Only folders whose whole content `wanted` rejects, and whose parents are rejected too, are
    // not entered: the parent of such a folder is home or a folder that holds a rejected one.
    let never_entered = |path: &Path| {
        let hidden_at_top = path.parent() == Some(home) && is_left_alone(home, path);
        hidden_at_top
            || path.starts_with(downloads)
            || named.iter().any(|known| path.starts_with(known))
            || settings
                .never_touch
                .iter()
                .any(|protected| path.starts_with(protected))
    };
    let known_size = |path: &Path| measured_before.get(path).copied();
    let rules = WalkRules {
        skip: &never_entered,
        known: &known_size,
    };
    let home_device = device_of_path(home);
    let mut below: Vec<(PathBuf, FolderSize)> = Vec::new();
    let mut walked: u64 = 0;
    let walk_started = Instant::now();
    for (offset, folder) in home_walk_folders(home, settings).iter().enumerate() {
        on_progress(DecideProgress::Step {
            index: DECIDE_FIXED_STEPS + offset,
            path: Some(folder),
        });
        if never_entered(folder) || device_of_path(folder) != home_device {
            continue;
        }
        if let Some(size) = known_size(folder) {
            below.push((folder.clone(), size));
            continue;
        }
        let mut last_running: u64 = 0;
        let limit = HOME_FOLDER_LIMIT.min(HOME_WALK_LIMIT.saturating_sub(walk_started.elapsed()));
        let step_index = DECIDE_FIXED_STEPS + offset;
        let Some(MeasuredTree {
            total,
            below: deeper,
        }) = measure_within(
            folder,
            stop,
            depth - 1,
            limit,
            ncrs_fs::RUNNING_REPORT_INTERVAL,
            &rules,
            |bytes, inside| {
                last_running = bytes;
                on_progress(DecideProgress::Step {
                    index: step_index,
                    path: Some(inside.unwrap_or(folder)),
                });
                on_progress(DecideProgress::Bytes(walked.saturating_add(bytes)));
            },
        )
        else {
            return Vec::new();
        };
        walked = walked.saturating_add(last_running);
        below.push((folder.clone(), total));
        below.extend(deeper);
    }
    let wanted = |path: &Path, bytes: u64| {
        bytes >= BIG_FOLDER_BYTES
            && !path.starts_with(downloads)
            && !downloads.starts_with(path)
            && !named
                .iter()
                .any(|known| path.starts_with(known) || known.starts_with(path))
            && !is_left_alone(home, path)
            && !touches_protected(path, &settings.never_touch)
    };
    let big: Vec<_> = below
        .iter()
        .filter(|(path, size)| wanted(path, size.bytes))
        .collect();
    // The deepest big folders: a parent that holds a big folder is its sum, not a choice of its own.
    big.iter()
        .filter(|(path, _)| {
            !big.iter()
                .any(|(other, _)| other != path && other.starts_with(path))
        })
        .filter(|(path, _)| !measured_before.contains_key(path))
        .map(|(path, size)| {
            let modified = fs::metadata(path).and_then(|meta| meta.modified()).ok();
            Entry {
                path: path.clone(),
                group: Group::Decide,
                kind: EntryKind::Decide(DecideKind::BigFolder),
                size: *size,
                modified,
                device: device_of_path(path),
                held_by: Vec::new(),
                facts: EntryFacts {
                    last_used: modified,
                    ..EntryFacts::default()
                },
            }
        })
        .collect()
}

/// The folders of the first level below home the walk for big folders goes through, by name:
/// not the ones left alone (hidden, library), the downloads and the protected ones.
pub fn home_walk_folders(home: &Path, settings: &SpaceSettings) -> Vec<PathBuf> {
    let downloads = home.join("Downloads");
    let Ok(listed) = fs::read_dir(home) else {
        return Vec::new();
    };
    let mut folders: Vec<PathBuf> = listed
        .filter_map(Result::ok)
        .filter(|child| child.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|child| child.path())
        .filter(|path| {
            !is_left_alone(home, path)
                && !path.starts_with(&downloads)
                && !touches_protected(path, &settings.never_touch)
        })
        .collect();
    folders.sort();
    folders
}

/// Hidden folders, the macOS library and the Windows `AppData` hold app data, not files of
/// the user's own.
fn is_left_alone(home: &Path, path: &Path) -> bool {
    path.strip_prefix(home).is_ok_and(|relative| {
        let mut parts = relative.components();
        let first_is_app_data = parts
            .next()
            .is_some_and(|part| part.as_os_str().to_str() == Some("AppData"));
        first_is_app_data
            || relative.components().any(|part| {
                part.as_os_str()
                    .to_str()
                    .is_some_and(|name| name.starts_with('.') || name == "Library")
            })
    })
}

#[cfg(unix)]
pub fn device_of_path(path: &Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt as _;
    fs::symlink_metadata(path).ok().map(|meta| meta.dev())
}

#[cfg(windows)]
pub fn device_of_path(path: &Path) -> Option<u64> {
    ncrs_os_probe::volume_serial_of(path)
}

#[cfg(not(any(unix, windows)))]
pub fn device_of_path(_path: &Path) -> Option<u64> {
    None
}

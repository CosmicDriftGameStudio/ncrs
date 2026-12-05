//! A walk over a folder with a time limit: a folder that is slow cannot stall the whole measure.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use ncrs_core::FolderSize;
use ncrs_fs::{measure_folder_depth_with, MeasuredTree, WalkRules};

/// How long one catalog place or one worktree may be walked.
pub const PLACE_LIMIT: Duration = Duration::from_secs(60);
/// How long one folder below home may be walked.
pub const HOME_FOLDER_LIMIT: Duration = Duration::from_secs(45);
/// How long all folders below home may be walked together.
pub const HOME_WALK_LIMIT: Duration = Duration::from_secs(180);

/// [`measure_folder_depth_with`] that stops going into further subfolders once `limit` is
/// over. What was counted until then is the result, with `partial` set (a size of "at least").
/// `on_running` gets the bytes counted so far and the folder entered last.
///
/// `skip` and `known` are those of [`WalkRules`]; after the limit even known folders are left out.
pub fn measure_within(
    root: &Path,
    stop: &AtomicBool,
    max_depth: usize,
    limit: Duration,
    report_every: Duration,
    rules: &WalkRules<'_>,
    mut on_running: impl FnMut(u64, Option<&Path>),
) -> Option<MeasuredTree> {
    let started = Instant::now();
    let timed_out = Cell::new(false);
    let latest: RefCell<Option<PathBuf>> = RefCell::new(None);
    let skip = |path: &Path| {
        if (rules.skip)(path) {
            return true;
        }
        if started.elapsed() >= limit {
            timed_out.set(true);
            return true;
        }
        *latest.borrow_mut() = Some(path.to_path_buf());
        false
    };
    let limited = WalkRules {
        skip: &skip,
        known: rules.known,
    };
    let mut tree =
        measure_folder_depth_with(root, stop, max_depth, report_every, &limited, |bytes| {
            on_running(bytes, latest.borrow().as_deref())
        })?;
    if timed_out.get() {
        tree.total = FolderSize {
            partial: true,
            ..tree.total
        };
        for (_, size) in &mut tree.below {
            size.partial = true;
        }
    }
    Some(tree)
}

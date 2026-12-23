//! The blocking work of the clean-up, started on the blocking pool.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use std::time::Duration;

use iced::Task;
use ncrs_git::{
    cleanup_list, refs, remote_state, remote_tips, CleanupPlan, CleanupReport, Git, RemoteState,
    UndoRecord,
};

use crate::bulk::error_line;
use crate::cleanup::{CleanupDone, Scan};
use crate::message::{Done, Message};

/// The fetch of one repository in a clean-up scan must not hold the whole scan
/// longer than this.
const CLEANUP_FETCH_TIMEOUT: Duration = Duration::from_secs(180);

/// What a listed repository has that can be cleaned up, from the refs as they
/// are (no fetch). Remote branches that were pruned count only once the pane
/// has proven them merged.
pub fn cleanable(path: PathBuf, stop: Arc<AtomicBool>) -> Task<Message> {
    Task::perform(
        async move {
            let to_read = path.clone();
            let count = tokio::task::spawn_blocking(move || {
                let overview = refs(&to_read, &stop).ok()?;
                Some(
                    cleanup_list(&overview, &BTreeMap::new(), &RemoteState::default())
                        .cleanable_count(),
                )
            })
            .await
            .ok()
            .flatten();
            (path, count)
        },
        |(root, count)| Message::Done(Done::CleanableRead(root, count)),
    )
}

fn scan_blocking(path: &Path, stop: &Arc<AtomicBool>) -> Result<Scan, String> {
    let git = Git::open_unattended(path)
        .map_err(|error| error_line(&error))?
        .with_timeout(CLEANUP_FETCH_TIMEOUT);
    let tips_before = remote_tips(path, stop).unwrap_or_default();
    let fetch_error = git.fetch(None).err().map(|error| error_line(&error));
    let overview = refs(path, stop).map_err(|error| error.to_string())?;
    let remote =
        remote_state(path, fetch_error.is_none(), stop).map_err(|error| error.to_string())?;
    Ok(Scan {
        list: cleanup_list(&overview, &tips_before, &remote),
        default_branch: overview.main_branch,
        fetch_error,
    })
}

pub fn scan(generation: u64, path: PathBuf, stop: Arc<AtomicBool>) -> Task<Message> {
    Task::perform(
        async move {
            let to_scan = path.clone();
            let result = tokio::task::spawn_blocking(move || scan_blocking(&to_scan, &stop))
                .await
                .unwrap_or_else(|error| Err(error.to_string()));
            (path, result)
        },
        move |(root, result)| {
            Message::Done(Done::Cleanup(CleanupDone::Scanned(
                generation,
                root,
                Box::new(result),
            )))
        },
    )
}

/// Local deletes run with the repository's filters, which `worktree remove`
/// needs to see a clean folder; only the calls to a remote are unattended, so
/// one that hangs or asks for a login ends.
fn delete_blocking(path: &Path, plan: &CleanupPlan) -> Result<CleanupReport, String> {
    let local = CleanupPlan {
        delete_remote: false,
        ..plan.clone()
    };
    let mut report = Git::open(path)
        .and_then(|git| git.clean_up(&local))
        .map_err(|error| error_line(&error))?;
    if plan.delete_remote {
        let unattended = Git::open_unattended(path);
        plan.delete_remote_branches(&mut report, |branch| {
            let git = unattended.clone()?;
            git.delete_remote_branch(branch.remote, branch.name, Some(branch.tip))
        });
    }
    Ok(report)
}

pub fn delete(generation: u64, path: PathBuf, plan: CleanupPlan) -> Task<Message> {
    Task::perform(
        async move {
            let to_clean = path.clone();
            let result = tokio::task::spawn_blocking(move || delete_blocking(&to_clean, &plan))
                .await
                .unwrap_or_else(|error| Err(error.to_string()));
            (path, result)
        },
        move |(root, result)| {
            Message::Done(Done::Cleanup(CleanupDone::Deleted(
                generation,
                root,
                Box::new(result),
            )))
        },
    )
}

pub fn undo(generation: u64, records: Vec<(PathBuf, UndoRecord)>) -> Task<Message> {
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || {
                records
                    .into_iter()
                    .map(|(path, record)| {
                        let result = Git::open(&path)
                            .and_then(|git| git.undo(&record))
                            .map_err(|error| error_line(&error));
                        (path, result)
                    })
                    .collect::<Vec<_>>()
            })
            .await
            .unwrap_or_default()
        },
        move |results| Message::Done(Done::Cleanup(CleanupDone::Undone(generation, results))),
    )
}

//! The blocking work of the tab, started on the blocking pool.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use iced::futures::SinkExt as _;
use iced::Task;
use ncrs_core::FolderSize;
use ncrs_space::decide::{session_log_items, DownloadGroups, DownloadItem, SystemInstalledApps};
use ncrs_space::{touches_protected, Os, ScanRequest, SystemProbes};

use crate::confirm::RunPlan;
use crate::message::{Done, Finished, Message};

/// How many reports wait for the UI before further ones are dropped.
const REPORTS_KEPT: usize = 4;
/// Room for every folder a measure finds, so none is dropped before the list takes it.
const FOUND_KEPT: usize = 256;
/// How many run log files the log view reads: the newest.
const LOG_FILES_READ: usize = 3;

/// The measure of the drive: progress as bytes counted, then the scan; `None` when stopped.
pub fn measure(run: u64, request: ScanRequest, stop: Arc<AtomicBool>) -> Task<Message> {
    Task::run(
        iced::stream::channel(FOUND_KEPT, async move |mut output| {
            let mut progress = output.clone();
            let mut found = output.clone();
            let done = tokio::task::spawn_blocking(move || {
                ncrs_space::scan_reporting(
                    &request,
                    &SystemProbes,
                    &stop,
                    |update| {
                        // A full channel drops a report: the next one is larger anyway.
                        drop(progress.try_send(Message::Done(Done::ScanProgress {
                            run,
                            progress: update,
                        })));
                    },
                    |entry| {
                        // A dropped folder shows with the result at the end.
                        drop(found.try_send(Message::Done(Done::ScanFound {
                            run,
                            entry: Box::new(entry.clone()),
                        })));
                    },
                )
            })
            .await;
            let scan = done.ok().flatten().map(Arc::new);
            drop(
                output
                    .send(Message::Done(Done::Scanned { run, scan }))
                    .await,
            );
        }),
        std::convert::identity,
    )
}

pub fn request_of(ctx: &crate::ctx::Ctx) -> ScanRequest {
    ScanRequest {
        os: Os::current(),
        home: ctx.home.clone(),
        repos: ctx.repos.clone(),
        settings: ctx.settings.clone(),
    }
}

/// One measure without progress, for the app when the chat asks for the numbers; `None` when it failed.
pub fn scan_once(ctx: &crate::ctx::Ctx) -> Task<Option<Arc<ncrs_space::Scan>>> {
    let request = request_of(ctx);
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || {
                let stop = Arc::new(AtomicBool::new(false));
                ncrs_space::scan(&request, &SystemProbes, &stop, |_| {})
            })
            .await
            .ok()
            .flatten()
            .map(Arc::new)
        },
        std::convert::identity,
    )
}

/// The delete run: the rows one after the other, then the worktrees; the log file at the end.
/// Every folder is reported the moment it is done, so the list can show what became of it.
pub fn delete(
    run: u64,
    plan: RunPlan,
    home: PathBuf,
    never_touch: Vec<PathBuf>,
    log_dir: Option<PathBuf>,
    stop: Arc<AtomicBool>,
) -> Task<Message> {
    // Room for every folder of the run: a report that is dropped would leave a row waiting.
    let room = plan.run_total() + REPORTS_KEPT;
    Task::run(
        iced::stream::channel(room, async move |mut output| {
            let mut progress = output.clone();
            let done = tokio::task::spawn_blocking(move || {
                let mut report = |row: &ncrs_space::LogRow| {
                    drop(progress.try_send(Message::Done(Done::RunRow {
                        run,
                        row: Box::new(row.clone()),
                    })));
                };
                let mut log = ncrs_space::delete_chosen(
                    &plan.safe,
                    &SystemProbes,
                    plan.unknown,
                    plan.in_use,
                    &never_touch,
                    &stop,
                    &mut report,
                );
                for (worktrees, in_use) in [
                    (&plan.worktrees, ncrs_space::InUsePolicy::Respect),
                    (&plan.in_use_worktrees, ncrs_space::InUsePolicy::Override),
                ] {
                    if worktrees.is_empty() || stop.load(std::sync::atomic::Ordering::Relaxed) {
                        continue;
                    }
                    let removed = ncrs_space::remove_worktrees_reporting(
                        worktrees,
                        &SystemProbes,
                        plan.unknown,
                        in_use,
                        &stop,
                        &mut report,
                    );
                    log.finished = removed.finished;
                    log.rows.extend(removed.rows);
                    log.branch_kept.extend(removed.branch_kept);
                }
                let log_error = log_dir
                    .as_deref()
                    .and_then(|dir| ncrs_space::append_log(dir, &log).err())
                    .map(|error| error.to_string());
                let free_after = ncrs_os_probe::volume_space(&home)
                    .ok()
                    .map(|space| space.available);
                Finished {
                    run,
                    log: Arc::new(log),
                    free_after,
                    log_error,
                }
            })
            .await;
            if let Ok(finished) = done {
                drop(
                    output
                        .send(Message::Done(Done::RunFinished(finished)))
                        .await,
                );
            }
        }),
        std::convert::identity,
    )
}

/// The Downloads folder sorted by reason, or the items of a big folder with their sizes.
pub fn load_decide(
    folder: PathBuf,
    is_downloads: bool,
    home: PathBuf,
    never_touch: Vec<PathBuf>,
) -> Task<Message> {
    Task::perform(
        async move {
            let read = folder.clone();
            let groups = tokio::task::spawn_blocking(move || {
                let never = AtomicBool::new(false);
                if is_downloads {
                    ncrs_space::decide::sort_downloads_with(
                        &read,
                        &SystemInstalledApps::new(&home),
                        &never,
                        std::time::SystemTime::now(),
                        &[home.join("Documents")],
                    )
                    .without_protected(&never_touch)
                } else {
                    children_of(&read, &never, &never_touch)
                }
            })
            .await
            .unwrap_or_default();
            (folder, groups)
        },
        |(loaded_folder, groups)| {
            Message::Done(Done::DecideLoaded {
                folder: loaded_folder,
                groups: Box::new(groups),
            })
        },
    )
}

/// What lies directly in a folder, biggest first, as one group; links, unreadable items,
/// protected folders are left out. In the Claude `projects` folder the items are the logs inside
/// each project folder, never its `memory`.
fn children_of(folder: &Path, stop: &AtomicBool, never_touch: &[PathBuf]) -> DownloadGroups {
    let paths: Vec<PathBuf> = match session_log_items(folder) {
        Some(logs) => logs,
        None => match std::fs::read_dir(folder) {
            Ok(listing) => listing.flatten().map(|entry| entry.path()).collect(),
            Err(_unreadable) => return DownloadGroups::default(),
        },
    };
    let mut items: Vec<DownloadItem> = paths
        .into_iter()
        .filter_map(|path| {
            if touches_protected(&path, never_touch) {
                return None;
            }
            let metadata = std::fs::symlink_metadata(&path).ok()?;
            if metadata.file_type().is_symlink() {
                return None;
            }
            let size = if metadata.is_dir() {
                ncrs_fs::measure_folder(&path, stop).map_or(0, |size: FolderSize| size.bytes)
            } else {
                metadata.len()
            };
            let modified = metadata.modified().ok();
            Some(DownloadItem {
                path,
                size,
                modified,
                touched: modified,
                last_opened: None,
                open_count: None,
                is_folder: metadata.is_dir(),
            })
        })
        .collect();
    items.sort_by_key(|left| std::cmp::Reverse(left.size));
    DownloadGroups {
        rest: items,
        ..DownloadGroups::default()
    }
}

/// The rows of the newest run log files, oldest first; the header lines of a run are left out.
pub fn read_log(dir: Option<PathBuf>) -> Task<Message> {
    Task::perform(
        async move {
            let Some(log_dir) = dir else {
                return Vec::new();
            };
            tokio::task::spawn_blocking(move || log_rows(&log_dir))
                .await
                .unwrap_or_default()
        },
        |lines| Message::Done(Done::LogRead(lines)),
    )
}

fn log_rows(dir: &Path) -> Vec<String> {
    let Ok(listing) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = listing
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("space-") && name.ends_with(".log"))
        })
        .collect();
    files.sort();
    let newest = files.len().saturating_sub(LOG_FILES_READ);
    files
        .iter()
        .skip(newest)
        .filter_map(|file| std::fs::read_to_string(file).ok())
        .flat_map(|text| {
            text.lines()
                .filter(|line| !line.is_empty())
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "test code")]
    use super::*;

    #[test]
    fn the_log_read_keeps_the_run_header_so_the_span_has_its_own_start_and_end() {
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::write(
            dir.path().join("space-2026-12-04.log"),
            "# run\tstarted=100\tfinished=145\tfreed=5\n110\t/a\t5\tfreed\t5\n# detail\t/a\tuse-checked\t-\n",
        )
        .unwrap();
        let run = ncrs_space::parse_log(&log_rows(dir.path()).join("\n"))
            .pop()
            .unwrap();
        assert_eq!(
            run.finished.duration_since(run.started).unwrap().as_secs(),
            45
        );
        assert_eq!(run.rows.len(), 1);
    }
}

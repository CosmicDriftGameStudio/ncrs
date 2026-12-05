//! Measuring many folders at once, with the callbacks kept on the calling thread.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc;

use ncrs_fs::RUNNING_REPORT_INTERVAL;

/// More workers than this only make the disk thrash.
const MAX_WORKERS: usize = 6;

enum Event<R> {
    Started(usize),
    Done(usize, Option<R>),
}

/// Runs `work` for every job on up to [`MAX_WORKERS`] threads. `work` gets a function to publish
/// the bytes the job has counted so far and returns `None` when it was stopped.
///
/// The calling thread alone calls `report` (bytes counted so far, jobs finished, the job started
/// last that is still running) and `on_done` (job index, result, in the order the jobs finish);
/// `report` runs at every start and end of a job and at least every `RUNNING_REPORT_INTERVAL`.
/// Returns the bytes of the finished jobs, or `None` when `stop` was set.
pub fn run_parallel<J: Sync, R: Send>(
    jobs: &[J],
    stop: &AtomicBool,
    path_of: impl Fn(&J) -> &Path,
    work: impl Fn(&J, &dyn Fn(u64)) -> Option<R> + Sync,
    bytes_of: impl Fn(&R) -> u64,
    report: &mut dyn FnMut(u64, usize, Option<&Path>),
    mut on_done: impl FnMut(usize, R),
) -> Option<u64> {
    if jobs.is_empty() {
        return Some(0);
    }
    let workers = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(MAX_WORKERS)
        .min(jobs.len());
    let slots: Vec<AtomicU64> = jobs.iter().map(|_| AtomicU64::new(0)).collect();
    let next = AtomicUsize::new(0);
    let (sender, receiver) = mpsc::channel::<Event<R>>();
    let mut finished_bytes: u64 = 0;
    let mut finished: usize = 0;
    let mut stopped = false;
    std::thread::scope(|scope| {
        for _ in 0..workers {
            let worker_sender = sender.clone();
            let (shared_slots, shared_next, shared_work) = (&slots, &next, &work);
            scope.spawn(move || loop {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                let index = shared_next.fetch_add(1, Ordering::Relaxed);
                let Some(job) = jobs.get(index) else {
                    break;
                };
                if worker_sender.send(Event::Started(index)).is_err() {
                    break;
                }
                let result = shared_work(job, &|bytes| {
                    if let Some(slot) = shared_slots.get(index) {
                        slot.store(bytes, Ordering::Relaxed);
                    }
                });
                if worker_sender.send(Event::Done(index, result)).is_err() {
                    break;
                }
            });
        }
        drop(sender);
        let mut running: Vec<usize> = Vec::new();
        loop {
            let event = receiver.recv_timeout(RUNNING_REPORT_INTERVAL);
            match event {
                Ok(Event::Started(index)) => running.push(index),
                Ok(Event::Done(index, result)) => {
                    running.retain(|other| *other != index);
                    match result {
                        Some(done) => {
                            finished_bytes = finished_bytes.saturating_add(bytes_of(&done));
                            finished += 1;
                            on_done(index, done);
                        }
                        None => stopped = true,
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
            let in_flight: u64 = running
                .iter()
                .filter_map(|index| slots.get(*index))
                .map(|slot| slot.load(Ordering::Relaxed))
                .sum();
            let current = running
                .last()
                .and_then(|index| jobs.get(*index))
                .map(&path_of);
            report(finished_bytes.saturating_add(in_flight), finished, current);
        }
    });
    if stopped || stop.load(Ordering::Relaxed) {
        None
    } else {
        Some(finished_bytes)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::time::Duration;

    use super::run_parallel;

    fn jobs(count: usize) -> Vec<PathBuf> {
        (0..count)
            .map(|index| PathBuf::from(format!("/job/{index}")))
            .collect()
    }

    #[test]
    fn a_stop_during_a_job_ends_the_run_without_starting_the_rest() {
        let stop = AtomicBool::new(false);
        let started = AtomicUsize::new(0);
        let mut done_calls = 0;
        let result = run_parallel(
            &jobs(50),
            &stop,
            |job| job.as_path(),
            |_, _| {
                started.fetch_add(1, Ordering::Relaxed);
                stop.store(true, Ordering::Relaxed);
                None::<u64>
            },
            |bytes| *bytes,
            &mut |_, _, _| {},
            |_, _| done_calls += 1,
        );
        assert_eq!(result, None);
        assert_eq!(done_calls, 0);
        assert!(started.load(Ordering::Relaxed) <= super::MAX_WORKERS);
    }

    #[test]
    fn results_are_handed_over_whatever_order_the_jobs_finish_in() {
        let stop = AtomicBool::new(false);
        let all = jobs(4);
        let mut seen: Vec<(usize, u64)> = Vec::new();
        let result = run_parallel(
            &all,
            &stop,
            |job| job.as_path(),
            |job, _| {
                let index: u64 = job
                    .file_name()
                    .and_then(|name| name.to_str())
                    .and_then(|name| name.parse().ok())
                    .unwrap_or(0);
                std::thread::sleep(Duration::from_millis(40 * (4 - index)));
                Some(index * 10)
            },
            |bytes| *bytes,
            &mut |_, _, _| {},
            |index, bytes| seen.push((index, bytes)),
        );
        assert_eq!(result, Some(60));
        seen.sort_unstable();
        assert_eq!(seen, vec![(0, 0), (1, 10), (2, 20), (3, 30)]);
    }
}

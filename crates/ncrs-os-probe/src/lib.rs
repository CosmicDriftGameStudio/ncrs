//! Questions to the operating system that the "Platz schaffen" checks need:
//! which processes run, whether one holds a folder open, and how much space a
//! volume has, and how long a drive has been at work. Unknown answers stay unknown; the caller decides what they mean.

#[cfg(any(target_os = "linux", windows))]
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
use std::time::Duration;

#[cfg(all(target_os = "macos", not(feature = "sandbox")))]
#[path = "macos.rs"]
mod platform;
#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod platform;
#[cfg(windows)]
#[path = "windows.rs"]
mod platform;
#[cfg(not(any(
    all(target_os = "macos", not(feature = "sandbox")),
    target_os = "linux",
    windows
)))]
#[path = "other.rs"]
mod platform;

mod drive_time;
mod machine;
mod processes;
mod usage;
mod volume;

pub use drive_time::{drive_time, DriveTime};
pub use machine::{core_kinds, memory_pressure, CoreKinds, Pressure};
#[cfg(windows)]
pub use platform::volume_serial_of;
#[cfg(all(target_os = "macos", not(feature = "sandbox")))]
pub use platform::{parent_pid, process_figures, program_path, unreaped};
pub use processes::running_processes;
pub use usage::{file_usage, FileUsage};
pub use volume::{largest_file, volume_space};

/// Only macOS keeps the parent of another account's process from the list of
/// processes, and the App Store build may not ask.
#[cfg(not(all(target_os = "macos", not(feature = "sandbox"))))]
pub fn parent_pid(_pid: u32) -> Option<u32> {
    None
}

/// Only on macOS can the path sysinfo tells be rewritten by the process, and
/// the App Store build lists no processes.
#[cfg(not(all(target_os = "macos", not(feature = "sandbox"))))]
pub fn program_path(_pid: u32) -> Option<std::path::PathBuf> {
    None
}

/// Only macOS leaves ended processes out of the list it can be asked for, and
/// the App Store build may not ask.
#[cfg(not(all(target_os = "macos", not(feature = "sandbox"))))]
pub fn unreaped(_known: &std::collections::HashSet<u32>) -> Vec<Unreaped> {
    Vec::new()
}

/// Only on macOS does sysinfo read every command line again at each look, which
/// costs more than all the rest together. Elsewhere it is asked for everything.
#[cfg(not(all(target_os = "macos", not(feature = "sandbox"))))]
pub fn process_figures() -> Option<std::collections::HashMap<u32, ProcessFigures>> {
    None
}

/// What a process has used since it started. All zero where the system does not say.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ProcessFigures {
    /// In seconds since 1970; with the id it tells a process from a later one.
    pub start_time: u64,
    /// The start of the program's file name; changes when the process turns into another one.
    pub short_name: [u8; 16],
    pub parent: Option<u32>,
    pub cpu_millis: u64,
    pub resident: u64,
    pub read: u64,
    pub written: u64,
}

/// An ended process its parent has not collected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unreaped {
    pub pid: u32,
    pub parent: u32,
    pub name: String,
}

/// A process, by id and executable name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Holder {
    pub pid: u32,
    pub name: String,
}

/// Whether any process has a file open or its working directory under a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderUse {
    Free,
    Held(Vec<Holder>),
    Unknown(UnknownWhy),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnknownWhy {
    /// The platform or the sandbox does not let ncrs look.
    NotAllowed,
    TimedOut,
    /// More files under the folder than one check looks at; no platform reports it now.
    TooManyFiles,
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VolumeSpace {
    pub total: u64,
    pub available: u64,
}

/// Probes that ran into their limit and still walk the processes. Past `MAX_ABANDONED_PROBES`
/// no new one starts: a delete over many folders would otherwise pile up one full process scan
/// per folder, while a few stay allowed so one slow scan does not blind every other check.
static ABANDONED_PROBES: AtomicUsize = AtomicUsize::new(0);

const MAX_ABANDONED_PROBES: usize = 4;

const PROBE_RUNNING: u8 = 0;
const PROBE_ABANDONED: u8 = 1;
const PROBE_DONE: u8 = 2;

/// Blocking; gives up after `limit`. The check then runs on in the background until it ends
/// by itself; while too many do, further checks answer `TimedOut` without starting another one.
pub fn folder_in_use(folder: &Path, limit: Duration) -> FolderUse {
    folder_in_use_with(folder, limit, &ABANDONED_PROBES, platform::folder_use)
}

fn folder_in_use_with(
    folder: &Path,
    limit: Duration,
    abandoned_probes: &'static AtomicUsize,
    probe: fn(&Path) -> FolderUse,
) -> FolderUse {
    if abandoned_probes.load(Ordering::Acquire) >= MAX_ABANDONED_PROBES {
        return FolderUse::Unknown(UnknownWhy::TimedOut);
    }
    let owned_folder = folder.to_path_buf();
    let state = Arc::new(AtomicU8::new(PROBE_RUNNING));
    let thread_state = Arc::clone(&state);
    let (sender, receiver) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("folder-in-use".to_owned())
        .spawn(move || {
            // The receiver is gone after a timeout; nobody waits for the answer then.
            drop(sender.send(probe(&owned_folder)));
            if thread_state.swap(PROBE_DONE, Ordering::AcqRel) == PROBE_ABANDONED {
                abandoned_probes.fetch_sub(1, Ordering::AcqRel);
            }
        });
    if let Err(err) = spawned {
        return FolderUse::Unknown(UnknownWhy::Failed(err.to_string()));
    }
    match receiver.recv_timeout(limit) {
        Ok(answer) => answer,
        Err(RecvTimeoutError::Timeout) => {
            // Counted before the hand-over, so the thread's decrement never runs first.
            abandoned_probes.fetch_add(1, Ordering::AcqRel);
            if state
                .compare_exchange(
                    PROBE_RUNNING,
                    PROBE_ABANDONED,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                )
                .is_err()
            {
                abandoned_probes.fetch_sub(1, Ordering::AcqRel);
            }
            FolderUse::Unknown(UnknownWhy::TimedOut)
        }
        Err(RecvTimeoutError::Disconnected) => FolderUse::Unknown(UnknownWhy::Failed(
            "the check stopped without an answer".to_owned(),
        )),
    }
}

#[cfg(any(target_os = "linux", windows))]
fn failed(err: &io::Error) -> FolderUse {
    FolderUse::Unknown(UnknownWhy::Failed(err.to_string()))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;
    use std::time::Instant;

    use super::*;

    static SLOW_PROBE_RELEASED: AtomicBool = AtomicBool::new(false);
    static SLOW_PROBE_RUNS: AtomicUsize = AtomicUsize::new(0);
    static ABANDONED_IN_TEST: AtomicUsize = AtomicUsize::new(0);

    fn slow_probe(_: &Path) -> FolderUse {
        SLOW_PROBE_RUNS.fetch_add(1, Ordering::SeqCst);
        while !SLOW_PROBE_RELEASED.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(5));
        }
        FolderUse::Free
    }

    #[cfg(all(target_os = "macos", not(feature = "sandbox")))]
    #[test]
    fn the_own_parent_is_the_one_the_standard_library_tells() {
        assert_eq!(
            parent_pid(std::process::id()),
            Some(std::os::unix::process::parent_id())
        );
    }

    #[cfg(all(target_os = "macos", not(feature = "sandbox")))]
    #[test]
    fn the_own_program_is_the_one_the_standard_library_tells() {
        let own = std::env::current_exe().unwrap().canonicalize().unwrap();
        assert_eq!(program_path(std::process::id()), Some(own));
    }

    #[cfg(all(target_os = "macos", not(feature = "sandbox")))]
    #[test]
    fn an_ended_child_is_listed_until_it_is_collected() {
        let mut child = std::process::Command::new("/usr/bin/true").spawn().unwrap();
        let listed = || {
            unreaped(&std::collections::HashSet::new())
                .into_iter()
                .find(|left| left.pid == child.id())
        };
        let deadline = Instant::now() + Duration::from_secs(30);
        let left = loop {
            if let Some(left) = listed() {
                break left;
            }
            assert!(Instant::now() < deadline, "the ended child never showed up");
            std::thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(left.parent, std::process::id());
        assert_eq!(left.name, "true");
        child.wait().unwrap();
        assert!(unreaped(&std::collections::HashSet::new())
            .iter()
            .all(|other| other.pid != child.id()));
    }

    #[test]
    fn timed_out_probes_do_not_pile_up() {
        let folder = Path::new("/folder");
        let limit = Duration::from_millis(20);
        for _ in 0..MAX_ABANDONED_PROBES {
            let answer = folder_in_use_with(folder, limit, &ABANDONED_IN_TEST, slow_probe);
            assert_eq!(answer, FolderUse::Unknown(UnknownWhy::TimedOut));
        }
        let refused = folder_in_use_with(folder, limit, &ABANDONED_IN_TEST, slow_probe);
        assert_eq!(refused, FolderUse::Unknown(UnknownWhy::TimedOut));
        assert_eq!(SLOW_PROBE_RUNS.load(Ordering::SeqCst), MAX_ABANDONED_PROBES);

        SLOW_PROBE_RELEASED.store(true, Ordering::SeqCst);
        let deadline = Instant::now() + Duration::from_secs(30);
        while ABANDONED_IN_TEST.load(Ordering::SeqCst) > 0 {
            assert!(
                Instant::now() < deadline,
                "the abandoned probes never ended"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        let after = folder_in_use_with(
            folder,
            Duration::from_secs(30),
            &ABANDONED_IN_TEST,
            slow_probe,
        );
        assert_eq!(after, FolderUse::Free);
    }
}

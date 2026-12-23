//! Ending a program: which of its processes get which signal, and whether they
//! are gone afterwards. A pid alone is not enough, it is handed out again once
//! its process is gone, so every step compares the start time too.

use std::path::PathBuf;
use std::thread::sleep;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sysinfo::{
    Pid, ProcessRefreshKind, ProcessStatus, ProcessesToUpdate, Signal, System, UpdateKind,
};

/// Whether this system has a way to ask a process to stop. Windows has none.
pub const ASK_OFFERED: bool = cfg!(unix);

/// How long the leading process has to stop its own children before they are asked.
const LEADER_HEAD_START: Duration = Duration::from_millis(300);
const CHECK_STEP: Duration = Duration::from_millis(100);
const CHECKS: u32 = 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndTarget {
    pub pid: u32,
    pub start_time: u64,
    /// A part of the system; it is never ended.
    pub is_system: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndRequest {
    pub name: String,
    pub since: u64,
    /// Where the processes work, the leading one's folder first.
    pub folders: Vec<PathBuf>,
    /// One of the targets started ncrs, so ncrs may go with it.
    pub takes_ncrs_along: bool,
    /// Processes of the program that are not among the targets, so they go on.
    pub left_running: usize,
    /// The leading process first. Only what [`plan`] takes: the question names their number.
    pub targets: Vec<EndTarget>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndForce {
    /// TERM.
    Ask,
    /// KILL.
    Force,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    Gone,
    /// Asked to stop and still running, for instance while it saves.
    Asked,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EndFailure {
    OwnProcess,
    /// The processes are gone, or their pids belong to others now.
    Changed,
    System,
    OtherUser,
    StillRunning(usize),
}

/// What the system says about one pid right now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveTask {
    pub pid: u32,
    pub start_time: u64,
    pub user: Option<String>,
    pub system: bool,
}

/// The pids to signal, in the order to signal them.
pub fn plan(
    request: &EndRequest,
    force: EndForce,
    live: &[LiveTask],
    own_pid: u32,
    own_user: Option<&str>,
) -> Result<Vec<u32>, EndFailure> {
    // A signal to pid 0 goes to the sender's own process group, pid 1 is the system.
    if request
        .targets
        .iter()
        .any(|target| target.pid <= 1 || target.pid == own_pid)
    {
        return Err(EndFailure::OwnProcess);
    }
    let find = |target: &EndTarget| {
        live.iter()
            .find(|task| task.pid == target.pid && task.start_time == target.start_time)
    };
    let own = |task: &LiveTask| own_user.is_some() && task.user.as_deref() == own_user;
    let Some((leader, others)) = request.targets.split_first() else {
        return Err(EndFailure::Changed);
    };
    let leading = find(leader);
    if let Some(task) = leading {
        if task.system {
            return Err(EndFailure::System);
        }
        if !own(task) {
            return Err(EndFailure::OtherUser);
        }
    }
    let followers: Vec<&LiveTask> = others.iter().filter_map(find).collect();
    let mut pids: Vec<u32> = followers
        .iter()
        .filter(|task| !task.system && own(task))
        .map(|task| task.pid)
        .collect();
    if let Some(task) = leading {
        match force {
            EndForce::Ask => pids.insert(0, task.pid),
            EndForce::Force => pids.push(task.pid),
        }
    }
    if pids.is_empty() {
        return Err(if followers.iter().any(|task| task.system) {
            EndFailure::System
        } else if followers.is_empty() {
            EndFailure::Changed
        } else {
            EndFailure::OtherUser
        });
    }
    Ok(pids)
}

/// Ends the program of `request`. Blocks for up to about 2.3 seconds.
pub fn end(request: &EndRequest, force: EndForce) -> Result<Ended, EndFailure> {
    if cfg!(feature = "sandbox") {
        return Err(EndFailure::System);
    }
    let own_pid = std::process::id();
    let mut pids: Vec<u32> = request.targets.iter().map(|target| target.pid).collect();
    pids.push(own_pid);
    let system = probe(&pids)?;
    let user_of = |pid: u32| {
        system
            .process(Pid::from_u32(pid))
            .and_then(sysinfo::Process::user_id)
            .map(|user| format!("{user:?}"))
    };
    let live: Vec<LiveTask> = request
        .targets
        .iter()
        .filter_map(|target| {
            let process = running(&system, target)?;
            Some(LiveTask {
                pid: target.pid,
                start_time: process.start_time(),
                user: user_of(target.pid),
                system: target.is_system,
            })
        })
        .collect();
    let own_user = user_of(own_pid);
    let planned = plan(request, force, &live, own_pid, own_user.as_deref())?;
    let targets: Vec<EndTarget> = planned
        .iter()
        .filter_map(|pid| request.targets.iter().find(|target| target.pid == *pid))
        .cloned()
        .collect();
    let delivered = match force {
        EndForce::Force => send(&system, &targets, Signal::Kill),
        EndForce::Ask => match targets.split_first() {
            Some((first, rest)) => {
                let mut delivered = send(&system, std::slice::from_ref(first), Signal::Term);
                if !rest.is_empty() {
                    sleep(LEADER_HEAD_START);
                    delivered |= send(&probe(&planned)?, rest, Signal::Term);
                }
                delivered
            }
            None => false,
        },
    };
    let mut left = still_running(&planned, &targets)?;
    for _check in 0..CHECKS {
        if left == 0 {
            break;
        }
        sleep(CHECK_STEP);
        left = still_running(&planned, &targets)?;
    }
    match (left, force) {
        (0, _) => Ok(Ended::Gone),
        (_, EndForce::Ask) if delivered => Ok(Ended::Asked),
        _ => Err(EndFailure::StillRunning(left)),
    }
}

/// A fresh reading of these pids only.
fn probe(pids: &[u32]) -> Result<System, EndFailure> {
    let mut system = System::new().map_err(|_unreadable| EndFailure::Changed)?;
    let wanted: Vec<Pid> = pids.iter().copied().map(Pid::from_u32).collect();
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&wanted),
        true,
        ProcessRefreshKind::nothing()
            .with_user(UpdateKind::Always)
            .without_tasks(),
    );
    Ok(system)
}

/// The process of `target`, unless it is gone, a zombie or another one by now.
fn running<'system>(
    system: &'system System,
    target: &EndTarget,
) -> Option<&'system sysinfo::Process> {
    system.process(Pid::from_u32(target.pid)).filter(|process| {
        process.start_time() == target.start_time && process.status() != ProcessStatus::Zombie
    })
}

/// Whether the system took the signal for at least one of them.
fn send(system: &System, targets: &[EndTarget], signal: Signal) -> bool {
    let mut delivered = false;
    for target in targets {
        let sent = running(system, target).and_then(|process| process.kill_with(signal));
        delivered |= sent == Some(true);
    }
    delivered
}

fn still_running(pids: &[u32], targets: &[EndTarget]) -> Result<usize, EndFailure> {
    let system = probe(pids)?;
    Ok(targets
        .iter()
        .filter(|target| running(&system, target).is_some())
        .count())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EndFocus {
    #[default]
    Cancel,
    Force,
    Ask,
}

impl EndFocus {
    const fn step(self, forwards: bool, ask_offered: bool) -> Self {
        match (self, forwards) {
            (Self::Cancel, true) => Self::Force,
            (Self::Cancel, false) if ask_offered => Self::Ask,
            (Self::Cancel, false) => Self::Force,
            (Self::Force, true) if ask_offered => Self::Ask,
            (Self::Force, _) | (Self::Ask, true) => Self::Cancel,
            (Self::Ask, false) => Self::Force,
        }
    }
}

/// The question before a program is ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndDialog {
    pub request: EndRequest,
    pub focus: EndFocus,
    /// When it was asked; "since" is written as seen from then.
    pub asked_at: u64,
}

impl EndDialog {
    pub fn new(request: EndRequest) -> Self {
        Self {
            request,
            focus: EndFocus::Cancel,
            asked_at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |since_epoch| since_epoch.as_secs()),
        }
    }

    pub fn next(&mut self, forwards: bool) {
        self.focus = self.focus.step(forwards, ASK_OFFERED);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWN_PID: u32 = 7;
    const ME: &str = "me";

    fn request(pids: &[u32]) -> EndRequest {
        EndRequest {
            name: "cargo build".into(),
            since: 1000,
            folders: Vec::new(),
            takes_ncrs_along: false,
            left_running: 0,
            targets: pids
                .iter()
                .map(|&pid| EndTarget {
                    pid,
                    start_time: 1000,
                    is_system: false,
                })
                .collect(),
        }
    }

    fn mine(pid: u32) -> LiveTask {
        LiveTask {
            pid,
            start_time: 1000,
            user: Some(ME.into()),
            system: false,
        }
    }

    fn planned(pids: &[u32], force: EndForce, live: &[LiveTask]) -> Result<Vec<u32>, EndFailure> {
        plan(&request(pids), force, live, OWN_PID, Some(ME))
    }

    #[test]
    fn the_own_process_pid_zero_and_pid_one_are_never_ended() {
        for pid in [0, 1, OWN_PID] {
            assert_eq!(
                planned(&[pid], EndForce::Force, &[mine(pid)]),
                Err(EndFailure::OwnProcess)
            );
            assert_eq!(
                planned(&[20, pid], EndForce::Ask, &[mine(20), mine(pid)]),
                Err(EndFailure::OwnProcess)
            );
        }
    }

    #[test]
    fn a_reused_pid_is_left_alone() {
        let later = LiveTask {
            start_time: 2000,
            ..mine(20)
        };
        assert_eq!(
            planned(&[20], EndForce::Force, std::slice::from_ref(&later)),
            Err(EndFailure::Changed)
        );
        assert_eq!(
            planned(&[20, 21], EndForce::Force, &[later, mine(21)]),
            Ok(vec![21])
        );
    }

    #[test]
    fn a_vanished_member_of_a_group_is_skipped() {
        assert_eq!(
            planned(&[20, 21, 22], EndForce::Ask, &[mine(20), mine(22)]),
            Ok(vec![20, 22])
        );
        assert_eq!(
            planned(&[20, 21], EndForce::Ask, &[]),
            Err(EndFailure::Changed)
        );
    }

    #[test]
    fn parts_of_the_system_are_never_ended() {
        let system = |pid| LiveTask {
            system: true,
            ..mine(pid)
        };
        assert_eq!(
            planned(&[20, 21], EndForce::Force, &[system(20), mine(21)]),
            Err(EndFailure::System)
        );
        assert_eq!(
            planned(&[20, 21], EndForce::Force, &[mine(20), system(21)]),
            Ok(vec![20])
        );
        assert_eq!(
            planned(&[20, 21], EndForce::Force, &[system(21)]),
            Err(EndFailure::System)
        );
    }

    #[test]
    fn processes_of_another_user_are_never_ended() {
        let theirs = |pid| LiveTask {
            user: Some("them".into()),
            ..mine(pid)
        };
        assert_eq!(
            planned(&[20], EndForce::Ask, &[theirs(20)]),
            Err(EndFailure::OtherUser)
        );
        assert_eq!(
            planned(&[20, 21], EndForce::Ask, &[mine(20), theirs(21)]),
            Ok(vec![20])
        );
        assert_eq!(
            plan(&request(&[20]), EndForce::Ask, &[mine(20)], OWN_PID, None),
            Err(EndFailure::OtherUser)
        );
    }

    #[test]
    fn asking_starts_at_the_leader_and_forcing_ends_it_last() {
        let live = [mine(20), mine(21), mine(22)];
        assert_eq!(
            planned(&[20, 21, 22], EndForce::Ask, &live),
            Ok(vec![20, 21, 22])
        );
        assert_eq!(
            planned(&[20, 21, 22], EndForce::Force, &live),
            Ok(vec![21, 22, 20])
        );
    }

    #[test]
    fn the_dialog_opens_on_cancel_and_walks_all_buttons() {
        let mut dialog = EndDialog::new(request(&[20]));
        assert_eq!(dialog.focus, EndFocus::Cancel);
        dialog.next(true);
        assert_eq!(dialog.focus, EndFocus::Force);
        assert_eq!(EndFocus::Force.step(true, true), EndFocus::Ask);
        assert_eq!(EndFocus::Ask.step(true, true), EndFocus::Cancel);
        assert_eq!(EndFocus::Cancel.step(false, true), EndFocus::Ask);
        assert_eq!(EndFocus::Force.step(true, false), EndFocus::Cancel);
        assert_eq!(EndFocus::Cancel.step(false, false), EndFocus::Force);
    }

    #[cfg(all(unix, not(feature = "sandbox")))]
    #[test]
    fn a_real_process_asked_to_stop_is_gone() {
        struct Sleeper(std::process::Child);
        impl Drop for Sleeper {
            fn drop(&mut self) {
                let _already_gone = self.0.kill();
                let _reaped = self.0.wait();
            }
        }

        let child = Sleeper(
            std::process::Command::new("sleep")
                .arg("30")
                .spawn()
                .unwrap(),
        );
        let pid = child.0.id();
        let start_time = probe(&[pid])
            .unwrap()
            .process(Pid::from_u32(pid))
            .unwrap()
            .start_time();
        let asked = EndRequest {
            name: "sleep".into(),
            since: start_time,
            folders: Vec::new(),
            takes_ncrs_along: false,
            left_running: 0,
            targets: vec![EndTarget {
                pid,
                start_time,
                is_system: false,
            }],
        };

        assert_eq!(end(&asked, EndForce::Ask), Ok(Ended::Gone));
    }
}

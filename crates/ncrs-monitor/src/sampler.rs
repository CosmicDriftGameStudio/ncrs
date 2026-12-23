//! The only file that knows sysinfo. The objects live as long as something is
//! measured: made new for every measurement, CPU use and rates would always
//! read zero.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ncrs_os_probe::{
    core_kinds, drive_time, memory_pressure, CoreKinds, DriveTime, Pressure, ProcessFigures,
};
use sysinfo::{
    Components, CpuRefreshKind, DiskRefreshKind, Disks, Gpus, MemoryRefreshKind, Networks, Pid,
    ProcessRefreshKind, ProcessStatus, ProcessesToUpdate, System, UpdateKind, Users,
};

use crate::drives::{disk_of, is_system_volume, DriveDepth, DriveProbe};
use crate::snapshot::{
    CpuInfo, DriveBusy, DriveRow, HostInfo, LoadInfo, NetworkRow, SensorRow, TaskRow, Usage,
};
use crate::units::rate_per_second;

/// Readings outside of this are a broken sensor: an M4 Pro reports -9200.
const PLAUSIBLE_CELSIUS: std::ops::Range<f32> = f32::MIN_POSITIVE..130.0;

/// Every so many looks the folder and the command line of every process are read again.
const THOROUGH_EVERY: u32 = 15;

/// The values every step reads.
#[derive(Debug)]
pub struct Basics {
    pub host: HostInfo,
    pub cpu: CpuInfo,
    pub memory: Usage,
    pub swap: Usage,
    pub pressure: Option<Pressure>,
    pub load: Option<LoadInfo>,
    pub networks: Vec<NetworkRow>,
    pub gpu_percent: Option<f32>,
}

/// What a process had used in total when it was last looked at.
#[derive(Debug, Clone, Copy, Default)]
struct Counters {
    cpu_millis: u64,
    read: u64,
    written: u64,
}

/// By id, start time and the path the process claims.
type ClaimedPrograms = HashMap<(u32, u64, PathBuf), Option<PathBuf>>;

#[derive(Debug, Clone, Copy)]
struct LastLook {
    at: Instant,
    unix_seconds: u64,
}

pub struct Sampler {
    system: System,
    // Apart from `system`: on Linux a look at the processes also reads the
    // CPU times, which would shorten the stretch the CPU use is measured over.
    processes: System,
    counters: HashMap<(u32, u64), Counters>,
    figures: HashMap<u32, ProcessFigures>,
    /// The kernel's answer for programs that claim to lie in a system folder.
    claimed_programs: ClaimedPrograms,
    looks: u32,
    processes_looked_at: Option<LastLook>,
    /// The boot time `processes` counts start times from.
    booted: Option<u64>,
    networks: Networks,
    networks_read_at: Instant,
    // sysinfo's App Store build may offer none of these, and no tasks either.
    components: Option<Components>,
    users: Option<Users>,
    gpus: Option<Gpus>,
    host: HostInfo,
    core_kinds: Option<CoreKinds>,
    cpu_refreshes: u32,
}

ncrs_ui_kit::opaque_debug!(Sampler);

impl Sampler {
    pub fn open() -> Result<Self, String> {
        let system = System::new().map_err(|err| err.to_string())?;
        let processes = System::new().map_err(|err| err.to_string())?;
        let networks = Networks::new_with_refreshed_list().map_err(|err| err.to_string())?;
        Ok(Self {
            system,
            processes,
            counters: HashMap::new(),
            figures: HashMap::new(),
            claimed_programs: HashMap::new(),
            looks: 0,
            processes_looked_at: None,
            booted: System::boot_time().ok(),
            networks,
            networks_read_at: Instant::now(),
            components: Components::new().ok(),
            users: Users::new_with_refreshed_list().ok(),
            gpus: Gpus::new().ok(),
            host: HostInfo {
                name: System::host_name().unwrap_or_default(),
                os: System::long_os_version().unwrap_or_default(),
                kernel: System::kernel_version().unwrap_or_default(),
                arch: System::cpu_arch(),
                uptime_seconds: None,
            },
            core_kinds: core_kinds(),
            cpu_refreshes: 0,
        })
    }

    pub fn basics(&mut self) -> Basics {
        self.system
            .refresh_memory_specifics(MemoryRefreshKind::everything());
        let mut host = self.host.clone();
        host.uptime_seconds = System::uptime().ok();
        let total = self.system.total_memory();
        let used = self.system.used_memory();
        Basics {
            host,
            cpu: self.read_cpu(),
            memory: Usage {
                total,
                used,
                // Not the untouched rest: caches are free for the taking.
                free: total.saturating_sub(used),
            },
            swap: Usage {
                total: self.system.total_swap(),
                used: self.system.used_swap(),
                free: self.system.free_swap(),
            },
            pressure: (total > 0).then(|| memory_pressure(total, self.system.available_memory())),
            load: load_average(),
            networks: self.read_networks(),
            gpu_percent: self.read_gpu(),
        }
    }

    pub fn sensors(&mut self) -> Vec<SensorRow> {
        let Some(components) = &mut self.components else {
            return Vec::new();
        };
        components.refresh(true);
        components
            .iter()
            .filter_map(|component| {
                let celsius = component
                    .temperature()
                    .filter(|celsius| PLAUSIBLE_CELSIUS.contains(celsius))?;
                Some(SensorRow {
                    label: component.label().to_owned(),
                    celsius,
                })
            })
            .collect()
    }

    fn read_cpu(&mut self) -> CpuInfo {
        self.system
            .refresh_cpu_specifics(CpuRefreshKind::nothing().with_usage());
        self.cpu_refreshes = self.cpu_refreshes.saturating_add(1);
        let measured_twice = self.cpu_refreshes >= 2;
        CpuInfo {
            brand: self
                .system
                .cpus()
                .first()
                .map(|cpu| cpu.brand().to_owned())
                .unwrap_or_default(),
            cores: self.system.cpus().len(),
            percent: measured_twice.then(|| self.system.global_cpu_usage()),
            per_core: if measured_twice {
                self.system.cpus().iter().map(sysinfo::Cpu::usage).collect()
            } else {
                Vec::new()
            },
            kinds: self.core_kinds,
        }
    }

    fn read_gpu(&mut self) -> Option<f32> {
        let gpus = self.gpus.as_mut()?;
        gpus.refresh(true);
        gpus.iter()
            .filter_map(sysinfo::Gpu::usage)
            .max_by(f32::total_cmp)
    }

    fn read_networks(&mut self) -> Vec<NetworkRow> {
        self.networks.refresh(true);
        let elapsed = self.networks_read_at.elapsed();
        self.networks_read_at = Instant::now();
        let mut rows: Vec<NetworkRow> = self
            .networks
            .iter()
            .map(|(name, data)| NetworkRow {
                name: name.to_string_lossy().into_owned(),
                received_per_second: rate_per_second(data.received(), elapsed),
                transmitted_per_second: rate_per_second(data.transmitted(), elapsed),
                has_traffic: data.total_received() + data.total_transmitted() > 0,
            })
            .collect();
        rows.sort_by(|a, b| a.name.cmp(&b.name));
        rows
    }

    pub fn tasks(&mut self) -> Vec<TaskRow> {
        let look = LastLook {
            at: Instant::now(),
            unix_seconds: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |since| since.as_secs()),
        };
        let mut previous = self.processes_looked_at.replace(look);
        // Linux counts start times from a boot time read once per `System`.
        // After the clock was set they no longer match what `ending` reads afresh.
        let booted = System::boot_time().ok();
        if cfg!(target_os = "linux") && booted != self.booted {
            if let Ok(fresh) = System::new() {
                self.processes = fresh;
                self.booted = booted;
                self.counters.clear();
                previous = None;
            }
        }
        let figures = ncrs_os_probe::process_figures();
        // A process can change its folder at any time and, off macOS, its program unnoticed.
        self.looks = self.looks.wrapping_add(1);
        let thorough = self.looks.is_multiple_of(THOROUGH_EVERY);
        let changed = figures
            .as_ref()
            .filter(|_| !thorough)
            .map(|now| self.changed_processes(now));
        // Asked by id only for a program that is new under its id: nothing read before holds.
        let once = if thorough || changed.is_some() {
            UpdateKind::Always
        } else {
            UpdateKind::OnlyIfNotSet
        };
        self.processes.refresh_processes_specifics(
            changed
                .as_deref()
                .map_or(ProcessesToUpdate::All, ProcessesToUpdate::Some),
            true,
            ProcessRefreshKind::nothing()
                .without_tasks()
                .with_cpu()
                .with_memory()
                .with_disk_usage()
                .with_cwd(once)
                .with_user(UpdateKind::OnlyIfNotSet)
                .with_cmd(once)
                .with_exe(once),
        );
        let elapsed: Duration = previous.map_or(Duration::ZERO, |last| {
            look.at.saturating_duration_since(last.at)
        });
        let mut counters = HashMap::with_capacity(self.processes.processes().len());
        let mut claimed_programs = ClaimedPrograms::new();
        let mut tasks: Vec<TaskRow> = self
            .processes
            .processes()
            .values()
            .map(|process| {
                // sysinfo keeps the first name of a process that turns into another program.
                let name = process
                    .exe()
                    .filter(|_| figures.is_some())
                    .and_then(Path::file_name)
                    .unwrap_or_else(|| process.name())
                    .to_string_lossy()
                    .into_owned();
                let command = process
                    .cmd()
                    .iter()
                    .map(|part| part.to_string_lossy())
                    .collect::<Vec<_>>()
                    .join(" ");
                let used_so_far = figures
                    .as_ref()
                    .and_then(|all| all.get(&process.pid().as_u32()))
                    .copied()
                    .unwrap_or_else(|| told_figures(process));
                let now = Counters {
                    cpu_millis: used_so_far.cpu_millis,
                    read: used_so_far.read,
                    written: used_so_far.written,
                };
                let key = (process.pid().as_u32(), process.start_time());
                counters.insert(key, now);
                // A process that started since the last look did all of its
                // work since then.
                let used = previous.map(|last| match self.counters.get(&key) {
                    Some(before) => Counters {
                        cpu_millis: now.cpu_millis.saturating_sub(before.cpu_millis),
                        read: now.read.saturating_sub(before.read),
                        written: now.written.saturating_sub(before.written),
                    },
                    None if process.start_time() >= last.unix_seconds => now,
                    None => Counters::default(),
                });
                TaskRow {
                    pid: key.0,
                    start_time: key.1,
                    user: process
                        .user_id()
                        .map(|id| {
                            self.users
                                .as_ref()
                                .and_then(|users| users.get_user_by_id(id))
                                .map_or_else(|| id.to_string(), |user| user.name().to_owned())
                        })
                        .unwrap_or_default(),
                    cpu: used.map(|since| {
                        (since.cpu_millis as f64 * 100.0 / elapsed.as_millis().max(1) as f64) as f32
                    }),
                    resident: used_so_far.resident,
                    cpu_seconds: now.cpu_millis.div_euclid(1000),
                    zombie: process.status() == ProcessStatus::Zombie,
                    command: if command.is_empty() {
                        name.clone()
                    } else {
                        command
                    },
                    program: process.exe().and_then(|claimed| {
                        if !(cfg!(target_os = "macos") && claims_a_system_folder(claimed)) {
                            return Some(claimed.to_path_buf());
                        }
                        let asked = (key.0, key.1, claimed.to_path_buf());
                        let told = self
                            .claimed_programs
                            .get(&asked)
                            .cloned()
                            .unwrap_or_else(|| ncrs_os_probe::program_path(key.0));
                        claimed_programs.insert(asked, told.clone());
                        told
                    }),
                    parent: used_so_far
                        .parent
                        .or_else(|| process.parent().map(Pid::as_u32)),
                    folder: process.cwd().map(std::path::Path::to_path_buf),
                    read_per_second: used.and_then(|since| rate_per_second(since.read, elapsed)),
                    written_per_second: used
                        .and_then(|since| rate_per_second(since.written, elapsed)),
                    name,
                }
            })
            .collect();
        let listed: HashSet<u32> = tasks.iter().map(|task| task.pid).collect();
        // No CPU use before the second measurement, as for every other row.
        let idle = tasks.iter().any(|task| task.cpu.is_some()).then_some(0.0);
        tasks.extend(
            ncrs_os_probe::unreaped(&listed)
                .into_iter()
                .map(|left| ended_task(left, idle)),
        );
        self.counters = counters;
        self.claimed_programs = claimed_programs;
        self.figures = figures.unwrap_or_default();
        tasks
    }

    /// The processes that started, ended or became another program (`exec`) since the last look.
    fn changed_processes(&self, now: &HashMap<u32, ProcessFigures>) -> Vec<Pid> {
        let known = self.processes.processes();
        let started = now.iter().filter_map(|(id, figures)| {
            let pid = Pid::from_u32(*id);
            let is_same = known.contains_key(&pid)
                && self.figures.get(id).is_some_and(|before| {
                    (before.start_time, before.short_name)
                        == (figures.start_time, figures.short_name)
                });
            (!is_same).then_some(pid)
        });
        let ended = known
            .keys()
            .copied()
            .filter(|pid| !now.contains_key(&pid.as_u32()));
        started.chain(ended).collect()
    }
}

fn claims_a_system_folder(path: &Path) -> bool {
    let text = path.to_string_lossy().to_ascii_lowercase();
    ["/system/", "/usr/", "/sbin/", "/library/apple/"]
        .iter()
        .any(|folder| text.starts_with(folder))
}

fn told_figures(process: &sysinfo::Process) -> ProcessFigures {
    let disk = process.disk_usage();
    ProcessFigures {
        start_time: process.start_time(),
        short_name: [0; 16],
        parent: process.parent().map(Pid::as_u32),
        cpu_millis: process.accumulated_cpu_time(),
        resident: process.memory(),
        read: disk.total_read_bytes,
        written: disk.total_written_bytes,
    }
}

fn load_average() -> Option<LoadInfo> {
    if cfg!(windows) {
        return None;
    }
    let load = System::load_average().ok()?;
    Some(LoadInfo {
        one: load.one,
        five: load.five,
        fifteen: load.fifteen,
    })
}

/// The drives as the system lists them. The lock is this measurement's own.
#[derive(Debug, Default)]
pub struct SystemDrives {
    state: Mutex<Option<DriveState>>,
}

#[derive(Debug)]
struct DriveState {
    disks: Disks,
    read_at: Instant,
    /// The first counters of a drive are its whole life, not a rate.
    counted: HashSet<PathBuf>,
    /// What each drive had been at work by the last measurement.
    times: HashMap<PathBuf, DriveTime>,
    #[cfg(target_os = "macos")]
    nodes: HashMap<u64, String>,
}

impl DriveState {
    /// macOS names a disk after its volume; which disk it lies on only the
    /// device node tells.
    #[cfg(target_os = "macos")]
    fn device(nodes: &mut HashMap<u64, String>, disk: &sysinfo::Disk) -> String {
        let Some(id) = disk.id() else {
            return disk.name().to_string_lossy().into_owned();
        };
        nodes
            .entry(id)
            .or_insert_with(|| {
                device_node(id).unwrap_or_else(|| disk.name().to_string_lossy().into_owned())
            })
            .clone()
    }
}

#[cfg(target_os = "macos")]
fn device_node(id: u64) -> Option<String> {
    use std::os::unix::fs::MetadataExt as _;

    std::fs::read_dir("/dev")
        .ok()?
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("disk"))
        .find(|entry| entry.metadata().is_ok_and(|node| node.rdev() == id))
        .map(|entry| entry.path().display().to_string())
}

/// A drive mounted again starts its counters anew.
fn forget_unmounted<'a>(counted: &mut HashSet<PathBuf>, mounted: impl Iterator<Item = &'a Path>) {
    let present: HashSet<&Path> = mounted.collect();
    counted.retain(|mount| present.contains(mount.as_path()));
}

impl DriveProbe for SystemDrives {
    fn measure(&self, depth: DriveDepth) -> Vec<DriveRow> {
        let mut slot = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if slot.is_none() {
            let Ok(disks) = Disks::new() else {
                return Vec::new();
            };
            *slot = Some(DriveState {
                disks,
                read_at: Instant::now(),
                counted: HashSet::new(),
                times: HashMap::new(),
                #[cfg(target_os = "macos")]
                nodes: HashMap::new(),
            });
        }
        let Some(state) = slot.as_mut() else {
            return Vec::new();
        };
        let kind = DiskRefreshKind::nothing().with_io_usage();
        state.disks.refresh_specifics(
            true,
            match depth {
                DriveDepth::Io => kind,
                DriveDepth::Full => kind.with_storage(),
            },
        );
        forget_unmounted(
            &mut state.counted,
            state.disks.iter().map(sysinfo::Disk::mount_point),
        );
        state.times.retain(|mount, _| state.counted.contains(mount));
        // macOS hands the number of an ejected drive to the next one.
        #[cfg(target_os = "macos")]
        state
            .nodes
            .retain(|id, _| state.disks.iter().any(|disk| disk.id() == Some(*id)));
        // Volumes of one disk share its figures; it is asked once.
        let mut asked: HashMap<String, Option<DriveTime>> = HashMap::new();
        let elapsed = state.read_at.elapsed();
        state.read_at = Instant::now();
        let mut rows = Vec::new();
        for disk in &state.disks {
            if depth == DriveDepth::Full && disk.total_space() == 0 {
                continue;
            }
            let usage = disk.usage();
            let file_system = disk.file_system().to_string_lossy().into_owned();
            let counted_before = !state.counted.insert(disk.mount_point().to_path_buf());
            #[cfg(target_os = "macos")]
            let device = DriveState::device(&mut state.nodes, disk);
            #[cfg(not(target_os = "macos"))]
            let device = disk.name().to_string_lossy().into_owned();
            let now = disk_of(&device).and_then(|key| {
                *asked
                    .entry(key.to_owned())
                    .or_insert_with(|| drive_time(&device))
            });
            let mount = disk.mount_point().to_path_buf();
            let before = match now {
                Some(times) => state.times.insert(mount, times),
                None => state.times.remove(&mount),
            };
            let busy = before
                .zip(now)
                .and_then(|(earlier, later)| busy_between(earlier, later, elapsed));
            rows.push(DriveRow {
                busy,
                name: volume_name(disk),
                read_only: disk.is_read_only(),
                removable: disk.is_removable(),
                mount: disk.mount_point().to_path_buf(),
                is_system_volume: is_system_volume(disk.mount_point(), &file_system),
                file_system,
                total: disk.total_space(),
                available: disk.available_space(),
                read_per_second: rate_per_second(usage.read_bytes, elapsed)
                    .filter(|_| counted_before),
                written_per_second: rate_per_second(usage.written_bytes, elapsed)
                    .filter(|_| counted_before),
                device,
            });
        }
        rows
    }
}

/// `None` when a counter went back: the drive was mounted anew.
fn busy_between(earlier: DriveTime, later: DriveTime, elapsed: Duration) -> Option<DriveBusy> {
    let share = |spent: Duration| spent.as_secs_f32() / elapsed.as_secs_f32();
    (!elapsed.is_zero()).then_some(())?;
    Some(DriveBusy {
        reading: share(later.reading.checked_sub(earlier.reading)?),
        writing: share(later.writing.checked_sub(earlier.writing)?),
    })
}

/// The name the Finder gives the volume.
#[cfg(target_os = "macos")]
fn volume_name(disk: &sysinfo::Disk) -> String {
    let name = disk.name().to_string_lossy();
    if name.is_empty() {
        disk.mount_point().display().to_string()
    } else {
        name.into_owned()
    }
}

/// Elsewhere the system names the device, so the folder it is mounted on has
/// to do.
#[cfg(not(target_os = "macos"))]
fn volume_name(disk: &sysinfo::Disk) -> String {
    let mount = disk.mount_point();
    match mount.file_name() {
        Some(name) => name.to_string_lossy().into_owned(),
        None => mount.display().to_string(),
    }
}

/// Nothing is left of an ended process but whose it is.
fn ended_task(left: ncrs_os_probe::Unreaped, cpu: Option<f32>) -> TaskRow {
    TaskRow {
        pid: left.pid,
        start_time: 0,
        user: String::new(),
        cpu,
        resident: 0,
        cpu_seconds: 0,
        zombie: true,
        command: left.name.clone(),
        program: None,
        parent: Some(left.parent),
        folder: None,
        read_per_second: None,
        written_per_second: None,
        name: left.name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drive_mounted_again_has_no_counters_yet() {
        let mut counted = HashSet::from([PathBuf::from("/"), PathBuf::from("/Volumes/Backup")]);
        forget_unmounted(&mut counted, [Path::new("/")].into_iter());
        assert_eq!(counted, HashSet::from([PathBuf::from("/")]));
    }

    #[test]
    fn the_second_measurement_has_cpu_use_and_the_first_has_none() {
        let mut sampler = Sampler::open().unwrap();
        assert_eq!(sampler.basics().cpu.percent, None);
        assert!(sampler.tasks().iter().all(|task| task.cpu.is_none()));
        std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
        let basics = sampler.basics();
        let tasks = sampler.tasks();
        assert!(basics.cpu.percent.is_some());
        assert_eq!(basics.cpu.per_core.len(), basics.cpu.cores);
        let without: Vec<_> = tasks.iter().filter(|task| task.cpu.is_none()).collect();
        assert!(without.is_empty(), "{without:?}");
        assert!(basics.memory.total > 0);
        assert_eq!(basics.memory.free, basics.memory.total - basics.memory.used);
        // The App Store sandbox lists no processes, not even the own one.
        if cfg!(feature = "sandbox") {
            assert!(tasks.is_empty(), "{tasks:?}");
        } else {
            assert!(tasks.iter().any(|task| task.pid == std::process::id()));
        }
    }

    #[cfg(all(target_os = "macos", not(feature = "sandbox")))]
    #[test]
    fn a_started_and_an_ended_process_are_noticed_between_two_looks() {
        let mut sampler = Sampler::open().unwrap();
        sampler.tasks();
        let mut child = std::process::Command::new("/bin/sleep")
            .arg("60")
            .spawn()
            .unwrap();
        let named = |tasks: &[TaskRow]| {
            tasks
                .iter()
                .find(|task| task.pid == child.id())
                .map(|task| (task.command.clone(), task.parent))
        };
        let own = Some(std::process::id());
        let expected = Some(("/bin/sleep 60".to_owned(), own));
        assert_eq!(named(&sampler.tasks()), expected);
        assert_eq!(named(&sampler.tasks()), expected);
        let id = child.id();
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(sampler.tasks().iter().all(|task| task.pid != id));
    }

    #[cfg(all(target_os = "macos", not(feature = "sandbox")))]
    #[test]
    fn a_program_started_through_a_path_below_system_is_no_part_of_the_system() {
        let folder = tempfile::tempdir().unwrap();
        let copy = folder.path().canonicalize().unwrap().join("nap");
        std::fs::copy("/bin/sleep", &copy).unwrap();
        // A copy of a system program is killed at once under its old signature.
        let signed = std::process::Command::new("/usr/bin/codesign")
            .args(["--force", "--sign", "-"])
            .arg(&copy)
            .output()
            .unwrap();
        assert!(signed.status.success(), "{signed:?}");
        let through_system =
            Path::new("/System/Volumes/Data").join(copy.strip_prefix("/").unwrap());
        let mut child = std::process::Command::new(through_system)
            .arg("60")
            .spawn()
            .unwrap();
        let mut sampler = Sampler::open().unwrap();
        let mut program = || {
            let tasks = sampler.tasks();
            let found = tasks.into_iter().find(|task| task.pid == child.id())?;
            found.program
        };
        let seen = (program(), program());
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(seen, (Some(copy.clone()), Some(copy)));
    }

    #[cfg(all(target_os = "macos", not(feature = "sandbox")))]
    #[test]
    fn a_script_that_turns_into_a_program_is_shown_as_the_program() {
        use std::io::Write as _;

        let mut child = std::process::Command::new("/bin/sh")
            .args(["-c", "read go; exec /bin/sleep 60"])
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut sampler = Sampler::open().unwrap();
        let id = child.id();
        let mut seen = || {
            let tasks = sampler.tasks();
            let task = tasks.iter().find(|task| task.pid == id).unwrap();
            (task.name.clone(), task.command.clone())
        };
        let (before, _) = seen();
        assert_ne!(before, "sleep");
        child.stdin.take().unwrap().write_all(b"\n").unwrap();
        let turned = ("sleep".to_owned(), "/bin/sleep 60".to_owned());
        let became = (0..500).any(|_| {
            std::thread::sleep(Duration::from_millis(5));
            seen() == turned
        });
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(became);
    }
}

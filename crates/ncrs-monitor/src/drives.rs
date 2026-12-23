//! The drives are measured apart from everything else: a network drive that
//! went away lets `statfs` hang for as long as the kernel retries. While one
//! measurement has not come back, no other is started, so the blocking pool
//! does not fill up with threads stuck in it, and the rest of the page keeps
//! running.

use std::collections::BTreeMap;
use std::fmt::Debug;
use std::path::Path;
use std::sync::Arc;

use crate::gate::{Gate, GateGuard};
use crate::snapshot::{DiskRate, DriveRow};

/// What a drive measurement reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriveDepth {
    /// Only what was read and written.
    Io,
    /// The sizes too.
    Full,
}

/// What measures the drives; the real one asks the system, tests bring their
/// own.
pub trait DriveProbe: Send + Sync + Debug {
    fn measure(&self, depth: DriveDepth) -> Vec<DriveRow>;
}

#[derive(Debug)]
pub struct DriveMeasurer {
    probe: Arc<dyn DriveProbe>,
    gate: Gate,
}

impl DriveMeasurer {
    pub fn new(probe: Arc<dyn DriveProbe>) -> Self {
        Self {
            probe,
            gate: Gate::default(),
        }
    }

    /// A measurement to run on a blocking thread, or `None` while the last
    /// one has not finished.
    pub fn start(&self) -> Option<DriveRun> {
        Some(DriveRun {
            probe: Arc::clone(&self.probe),
            guard: self.gate.enter()?,
        })
    }

    #[cfg(test)]
    pub fn is_running(&self) -> bool {
        self.gate.is_running()
    }
}

#[derive(Debug)]
pub struct DriveRun {
    probe: Arc<dyn DriveProbe>,
    guard: GateGuard,
}

impl DriveRun {
    /// Blocks for as long as the system takes. The gate opens when this
    /// returns, or when the run is dropped without having been run.
    pub fn run(self, depth: DriveDepth) -> Vec<DriveRow> {
        let rows = self.probe.measure(depth);
        drop(self.guard);
        rows
    }
}

const PSEUDO_FILE_SYSTEMS: [&str; 22] = [
    "proc",
    "sysfs",
    "devtmpfs",
    "devpts",
    "tmpfs",
    "ramfs",
    "cgroup",
    "cgroup2",
    "squashfs",
    "overlay",
    "efivarfs",
    "securityfs",
    "debugfs",
    "tracefs",
    "configfs",
    "fusectl",
    "mqueue",
    "hugetlbfs",
    "pstore",
    "bpf",
    "autofs",
    "binfmt_misc",
];

const SYSTEM_MOUNT_PREFIXES: [&str; 7] = [
    "/System/Volumes",
    "/Library/Developer/CoreSimulator",
    "/boot",
    "/snap",
    "/sys",
    "/proc",
    "/dev",
];

/// A volume the system keeps for itself: a macOS helper volume, a Linux
/// pseudo file system, a partition without a mount point.
pub fn is_system_volume(mount: &Path, file_system: &str) -> bool {
    mount.as_os_str().is_empty()
        || PSEUDO_FILE_SYSTEMS.contains(&file_system)
        || SYSTEM_MOUNT_PREFIXES
            .iter()
            .any(|prefix| mount.starts_with(prefix))
        || (mount.starts_with("/run") && !mount.starts_with("/run/media"))
}

/// The partitions and volumes of one disk report its counters each, so of one
/// disk only the largest reading counts.
pub fn disk_rate(rows: &[DriveRow]) -> Option<DiskRate> {
    let mut disks: BTreeMap<String, DiskRate> = BTreeMap::new();
    for row in rows {
        let (Some(read), Some(written)) = (row.read_per_second, row.written_per_second) else {
            continue;
        };
        let disk = disk_of(&row.device).map_or_else(|| row.mount.display().to_string(), Into::into);
        let rate = disks.entry(disk).or_default();
        rate.read = rate.read.max(read);
        rate.written = rate.written.max(written);
    }
    disks.into_values().reduce(|sum, one| DiskRate {
        read: sum.read.saturating_add(one.read),
        written: sum.written.saturating_add(one.written),
    })
}

/// The disk a device node belongs to: `disk3s1s1` is on `disk3`, `sda1` on
/// `sda`, `nvme0n1p2` on `nvme0n1`. `None` for what is no device node.
fn disk_of(device: &str) -> Option<&str> {
    let node = device.strip_prefix("/dev/")?;
    let digits_end = |from: usize| {
        node.char_indices()
            .skip(from)
            .find(|(_, character)| !character.is_ascii_digit())
            .map_or(node.len(), |(at, _)| at)
    };
    let end = if node.starts_with("disk") {
        digits_end("disk".len())
    } else if node.starts_with("nvme") || node.starts_with("mmcblk") {
        node.rfind('p')
            .filter(|&at| {
                node.get(at + 1..).is_some_and(|number| {
                    !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())
                })
            })
            .unwrap_or(node.len())
    } else if ["sd", "hd", "vd", "xvd"]
        .iter()
        .any(|prefix| node.starts_with(prefix))
    {
        node.trim_end_matches(|character: char| character.is_ascii_digit())
            .len()
    } else {
        node.len()
    };
    node.get(..end)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;
    use std::sync::Mutex;

    #[derive(Debug)]
    struct BlockingProbe {
        started: AtomicUsize,
        release: Mutex<mpsc::Receiver<()>>,
    }

    impl DriveProbe for BlockingProbe {
        fn measure(&self, _: DriveDepth) -> Vec<DriveRow> {
            self.started.fetch_add(1, Ordering::SeqCst);
            let _ = self.release.lock().unwrap().recv();
            Vec::new()
        }
    }

    #[test]
    fn a_measurement_that_hangs_is_started_only_once() {
        let (release, wait) = mpsc::channel();
        let probe = Arc::new(BlockingProbe {
            started: AtomicUsize::new(0),
            release: Mutex::new(wait),
        });
        let measurer = DriveMeasurer::new(Arc::<BlockingProbe>::clone(&probe));

        let run = measurer.start().expect("the first one starts");
        let blocked = std::thread::spawn(move || run.run(DriveDepth::Io));
        for _ in 0..5 {
            assert!(measurer.start().is_none(), "no second one while it hangs");
        }
        assert!(measurer.is_running());

        release.send(()).unwrap();
        blocked.join().unwrap();
        assert_eq!(probe.started.load(Ordering::SeqCst), 1);
        assert!(
            measurer.start().is_some(),
            "it starts again when it came back"
        );
    }

    #[test]
    fn a_run_that_is_dropped_opens_the_gate_again() {
        let (_release, wait) = mpsc::channel();
        let measurer = DriveMeasurer::new(Arc::new(BlockingProbe {
            started: AtomicUsize::new(0),
            release: Mutex::new(wait),
        }));
        drop(measurer.start());
        assert!(measurer.start().is_some());
    }

    fn row(device: &str, mount: &str, read: u64) -> DriveRow {
        DriveRow {
            name: mount.to_owned(),
            mount: mount.into(),
            file_system: "apfs".to_owned(),
            total: 1,
            available: 1,
            read_per_second: Some(read),
            written_per_second: Some(2 * read),
            is_system_volume: false,
            read_only: false,
            device: device.to_owned(),
        }
    }

    #[test]
    fn partitions_and_volumes_of_one_disk_are_counted_once() {
        for (device, disk) in [
            ("/dev/disk3s1s1", "disk3"),
            ("/dev/disk3s5", "disk3"),
            ("/dev/disk12", "disk12"),
            ("/dev/sda1", "sda"),
            ("/dev/nvme0n1p2", "nvme0n1"),
            ("/dev/nvme0n1", "nvme0n1"),
            ("/dev/mmcblk0p1", "mmcblk0"),
            ("/dev/mapper/root", "mapper/root"),
        ] {
            assert_eq!(disk_of(device), Some(disk), "{device}");
        }
        assert_eq!(disk_of("Data"), None);
        let rows = [
            row("/dev/disk3s1s1", "/", 100),
            row("/dev/disk3s5", "/System/Volumes/Data", 100),
            row("/dev/disk5s1", "/Volumes/stick", 7),
            row("Windows", "C:", 1),
        ];
        assert_eq!(
            disk_rate(&rows),
            Some(DiskRate {
                read: 108,
                written: 216
            })
        );
        assert_eq!(disk_rate(&[]), None);
    }

    #[test]
    fn system_volumes_are_told_from_the_ones_a_user_knows() {
        for system in [
            ("/System/Volumes/VM", "apfs"),
            ("/dev/shm", "tmpfs"),
            ("/run/user/1000", "tmpfs"),
            ("/boot/efi", "vfat"),
            ("", "ntfs"),
        ] {
            assert!(
                is_system_volume(Path::new(system.0), system.1),
                "{system:?}"
            );
        }
        for user in [
            ("/", "apfs"),
            ("/Volumes/Backup", "apfs"),
            ("/home", "ext4"),
            ("/run/media/marc/stick", "vfat"),
            ("C:\\", "NTFS"),
        ] {
            assert!(!is_system_volume(Path::new(user.0), user.1), "{user:?}");
        }
    }
}

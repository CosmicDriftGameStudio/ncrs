//! Progress on a slow drive. Linux takes written data into memory and writes
//! it to the drive later: without this the bar of a copy to a USB drive races
//! to the end, and the job says "done" while the drive is still being written.
//! A drive is paced when the kernel calls it removable (a stick, an SD card) or
//! when it hangs on the USB bus (a USB hard disk or SSD reports removable=0), also
//! behind a device mapper layer whose slave is such a drive. The whole drive is
//! flushed (`syncfs`), because the waiting data counts over all files. Internal
//! drives are never flushed here. On macOS and Windows nothing is done here.

use std::fs::File;
use std::io::{self, Seek, SeekFrom, Write};
use std::path::Path;

/// Whether a drive is paced. `removable` is the kernel's file of the drive (a
/// partition has none of its own and takes the one of its disk). `device_path`
/// is the resolved sysfs path of the device: a USB drive sits under a `usbN`
/// component. `slaves_paced` is the answer for each device below a virtual one
/// (`dm-*`). Anything unknown is left alone: a flush of an internal drive makes
/// every other program's writes wait too.
#[cfg(any(target_os = "linux", test))]
fn is_paced_drive(
    own: Option<&str>,
    parent_disk: Option<&str>,
    device_path: Option<&std::path::Path>,
    slaves_paced: &[bool],
) -> bool {
    let removable = own.or(parent_disk).is_some_and(|text| text.trim() == "1");
    removable || device_path.is_some_and(is_on_usb_bus) || slaves_paced.iter().any(|paced| *paced)
}

#[cfg(any(target_os = "linux", test))]
fn is_on_usb_bus(path: &std::path::Path) -> bool {
    path.components().any(|part| {
        part.as_os_str()
            .to_str()
            .and_then(|name| name.strip_prefix("usb"))
            .is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
    })
}

/// The device a mount was made from, for the mount with `mount_id`, read from
/// the text of `/proc/self/mountinfo`. Only an absolute path counts
/// (`/dev/sdb1`), not a pseudo source like `tmpfs`. Found by the mount ID and
/// not by the `major:minor` field: on btrfs that is the number of the
/// superblock, while `stat` reports the one of the subvolume.
#[cfg(any(target_os = "linux", test))]
fn mount_source_by_id(mountinfo: &str, mount_id: u64) -> Option<&str> {
    mountinfo.lines().find_map(|line| {
        let (before, after) = line.split_once(" - ")?;
        if before.split(' ').next()?.parse::<u64>().ok()? != mount_id {
            return None;
        }
        let source = after.split(' ').nth(1)?;
        source.starts_with('/').then_some(source)
    })
}

/// The `mnt_id:` line of `/proc/self/fdinfo/<fd>`, for kernels without the
/// mount ID in `statx`.
#[cfg(any(target_os = "linux", test))]
fn mount_id_in_fdinfo(fdinfo: &str) -> Option<u64> {
    fdinfo
        .lines()
        .find_map(|line| line.strip_prefix("mnt_id:"))
        .and_then(|id| id.trim().parse().ok())
}

#[cfg(target_os = "linux")]
mod drive {
    use std::fs::File;
    use std::io;
    use std::os::fd::AsRawFd as _;
    use std::os::unix::fs::MetadataExt as _;
    use std::path::Path;
    use std::sync::atomic::{AtomicU64, Ordering};

    /// So much may wait in memory before the copy waits for the drive. Small
    /// enough for the bar to follow a slow stick, large enough to cost nothing
    /// on a fast one.
    const WAITING_LIMIT: u64 = 16 * 1024 * 1024;

    /// Bytes written since the last flush. One count for all files, because
    /// many small ones fill the memory just like a large one.
    static WAITING: AtomicU64 = AtomicU64::new(0);

    /// How deep a stack of virtual devices (dm on dm) is followed.
    const SLAVE_DEPTH: usize = 4;

    fn is_paced_sysfs_dir(dir: &Path, depth: usize) -> bool {
        let read = |relative: &str| std::fs::read_to_string(dir.join(relative)).ok();
        let resolved = std::fs::canonicalize(dir).ok();
        let slaves_paced: Vec<bool> = if depth == 0 {
            Vec::new()
        } else {
            std::fs::read_dir(dir.join("slaves"))
                .map(|entries| {
                    entries
                        .filter_map(Result::ok)
                        .map(|slave| is_paced_sysfs_dir(&slave.path(), depth - 1))
                        .collect()
                })
                .unwrap_or_default()
        };
        super::is_paced_drive(
            read("removable").as_deref(),
            read("../removable").as_deref(),
            resolved.as_deref(),
            &slaves_paced,
        )
    }

    fn read_paced(file: &File, dev: u64) -> bool {
        let (stat_major, stat_minor) = (rustix::fs::major(dev), rustix::fs::minor(dev));
        // Btrfs reports an anonymous device number (major 0) that has no sysfs
        // entry: the block device behind the mount is found through mountinfo.
        let (major, minor) = if stat_major == 0 {
            backing_device(file).unwrap_or((stat_major, stat_minor))
        } else {
            (stat_major, stat_minor)
        };
        let base = format!("/sys/dev/block/{major}:{minor}");
        is_paced_sysfs_dir(Path::new(&base), SLAVE_DEPTH)
    }

    fn mount_id_of(file: &File) -> Option<u64> {
        let found = rustix::fs::statx(
            file,
            "",
            rustix::fs::AtFlags::EMPTY_PATH,
            rustix::fs::StatxFlags::MNT_ID,
        )
        .ok()
        .filter(|stat| stat.stx_mask & rustix::fs::StatxFlags::MNT_ID.bits() != 0)
        .map(|stat| stat.stx_mnt_id);
        found.or_else(|| {
            let fdinfo =
                std::fs::read_to_string(format!("/proc/self/fdinfo/{}", file.as_raw_fd())).ok()?;
            super::mount_id_in_fdinfo(&fdinfo)
        })
    }

    fn backing_device(file: &File) -> Option<(u32, u32)> {
        let mount_id = mount_id_of(file)?;
        let mountinfo = std::fs::read_to_string("/proc/self/mountinfo").ok()?;
        let source = super::mount_source_by_id(&mountinfo, mount_id)?;
        let rdev = std::fs::metadata(source).ok()?.rdev();
        Some((rustix::fs::major(rdev), rustix::fs::minor(rdev)))
    }

    /// Whether the drive under `file` is paced. Asked each time, not cached:
    /// the kernel hands a device number to the next drive after one is pulled.
    pub fn is_paced_drive(file: &File) -> io::Result<bool> {
        Ok(read_paced(file, file.metadata()?.dev()))
    }

    /// Adds `written` to what waits. `true` once that is enough for a flush.
    pub fn is_due(waiting: &AtomicU64, written: u64) -> bool {
        if waiting.fetch_add(written, Ordering::Relaxed) + written < WAITING_LIMIT {
            return false;
        }
        waiting.store(0, Ordering::Relaxed);
        true
    }

    pub fn keep_pace(file: &File, written: u64) -> io::Result<()> {
        if is_due(&WAITING, written) && is_paced_drive(file)? {
            rustix::fs::syncfs(file)?;
        }
        Ok(())
    }

    pub fn finish(folder: &File) -> io::Result<()> {
        if is_paced_drive(folder)? {
            WAITING.store(0, Ordering::Relaxed);
            rustix::fs::syncfs(folder)?;
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn many_small_writes_come_due_together_and_then_count_anew() {
            let waiting = AtomicU64::new(0);
            assert!(!is_due(&waiting, WAITING_LIMIT - 1));
            assert!(is_due(&waiting, 1));
            assert!(!is_due(&waiting, WAITING_LIMIT - 1));
        }
    }
}

/// Called after `written` bytes went into `file`: waits for the drive now and
/// then. An error of the drive that only shows while flushing ends the copy.
#[cfg(target_os = "linux")]
pub fn keep_pace(file: &File, written: u64) -> io::Result<()> {
    drive::keep_pace(file, written)
}

#[cfg(not(target_os = "linux"))]
pub fn keep_pace(_file: &File, _written: u64) -> io::Result<()> {
    Ok(())
}

/// Waits until everything written to the drive of `folder` is on it, so a
/// stick can be pulled once the job says it is done. A folder that cannot be
/// opened (one on a server, inside an archive) has no drive to wait for.
#[cfg(target_os = "linux")]
pub fn finish_drive(folder: &Path) -> io::Result<()> {
    File::open(folder).map_or(Ok(()), |opened| drive::finish(&opened))
}

#[cfg(not(target_os = "linux"))]
pub fn finish_drive(_folder: &Path) -> io::Result<()> {
    Ok(())
}

/// A file that keeps pace with its drive by itself, for a writer that owns it.
#[derive(Debug)]
pub struct PacedFile(pub File);

impl Write for PacedFile {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let written = self.0.write(buf)?;
        keep_pace(&self.0, written as u64)?;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

impl Seek for PacedFile {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.0.seek(pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::path::Path;

    const USB_DISK: &str =
        "/sys/devices/pci0000:00/0000:00:14.0/usb2/2-1/2-1:1.0/host6/target6:0:0/6:0:0:0/block/sda";
    const NVME: &str = "/sys/devices/pci0000:00/0000:00:1d.0/0000:3c:00.0/nvme/nvme0/nvme0n1";

    #[test]
    fn only_a_removable_disk_or_the_disk_of_a_partition_is_paced() {
        assert!(is_paced_drive(Some("1\n"), None, None, &[]));
        assert!(!is_paced_drive(Some("0\n"), Some("1\n"), None, &[]));
        assert!(is_paced_drive(None, Some("1\n"), None, &[]));
        assert!(!is_paced_drive(None, Some("0\n"), None, &[]));
        assert!(!is_paced_drive(None, None, None, &[]));
        assert!(!is_paced_drive(Some("garbage"), None, None, &[]));
    }

    #[test]
    fn a_usb_disk_that_reports_not_removable_is_paced() {
        assert!(is_paced_drive(
            Some("0\n"),
            None,
            Some(Path::new(USB_DISK)),
            &[]
        ));
    }

    #[test]
    fn an_internal_nvme_drive_is_not_paced() {
        assert!(!is_paced_drive(
            Some("0\n"),
            None,
            Some(Path::new(NVME)),
            &[]
        ));
    }

    #[test]
    fn only_a_usb_bus_component_counts_not_a_name_that_starts_like_it() {
        assert!(!is_on_usb_bus(Path::new(
            "/sys/devices/pci0000:00/usbhid/block/sda"
        )));
        assert!(!is_on_usb_bus(Path::new("/sys/devices/usb/block/sda")));
        assert!(is_on_usb_bus(Path::new(
            "/sys/devices/pci0000:00/usb1/1-2/block/sda"
        )));
    }

    #[test]
    fn a_mapped_device_is_paced_when_one_slave_is() {
        let dm = Some(Path::new("/sys/devices/virtual/block/dm-0"));
        assert!(is_paced_drive(None, None, dm, &[false, true]));
        assert!(!is_paced_drive(None, None, dm, &[false]));
        assert!(!is_paced_drive(None, None, dm, &[]));
    }

    #[test]
    fn a_btrfs_mount_is_resolved_by_its_mount_id_not_by_the_device_number() {
        // The subvolume's st_dev (0:99) is in no line: only the mount ID ties
        // the handle to the line of its mount.
        let info = "25 1 0:23 /@ / rw,relatime - btrfs /dev/nvme0n1p2 rw,ssd\n\
                    40 25 0:51 /@usb /media/usb rw,relatime - btrfs /dev/sdb1 rw\n\
                    41 25 0:52 / /run rw - tmpfs tmpfs rw\n";
        assert_eq!(mount_source_by_id(info, 40), Some("/dev/sdb1"));
        assert_eq!(mount_source_by_id(info, 41), None);
        assert_eq!(mount_source_by_id(info, 4), None);
    }

    #[test]
    fn the_mount_id_is_read_from_the_fdinfo() {
        let fdinfo = "pos:\t0\nflags:\t02000000\nmnt_id:\t40\nino:\t5\n";
        assert_eq!(mount_id_in_fdinfo(fdinfo), Some(40));
        assert_eq!(mount_id_in_fdinfo("pos:\t0\n"), None);
    }
}

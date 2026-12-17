//! Progress on a slow drive. Linux takes written data into memory and writes
//! it to the drive later: without this the bar of a copy to a USB stick races
//! to the end, and the job says "done" while the stick is still being written.
//! Only removable drives (as the kernel reports them) are paced, by flushing
//! the file being written; internal drives are never flushed here. On macOS and
//! Windows nothing is done here.

use std::fs::File;
use std::io::{self, Seek, SeekFrom, Write};
use std::path::Path;

#[cfg(any(target_os = "linux", test))]
/// A drive is paced when the kernel calls it removable (a USB stick, an SD
/// card). A partition has no `removable` file of its own, it takes the one
/// of its disk. Anything unknown is left alone: a flush of an internal
/// drive makes every other program's writes wait too.
fn is_removable_from_sysfs(own: Option<&str>, parent_disk: Option<&str>) -> bool {
    own.or(parent_disk).is_some_and(|text| text.trim() == "1")
}

#[cfg(target_os = "linux")]
mod drive {
    use std::collections::HashMap;
    use std::fs::{File, Metadata};
    use std::io;
    use std::os::unix::fs::MetadataExt as _;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Mutex, OnceLock};

    /// So much may wait in memory before the copy waits for the drive. Small
    /// enough for the bar to follow a slow stick, large enough to cost nothing
    /// on a fast one.
    const WAITING_LIMIT: u64 = 16 * 1024 * 1024;

    /// Bytes written since the last flush. One count for all files, because
    /// many small ones fill the memory just like a large one.
    static WAITING: AtomicU64 = AtomicU64::new(0);

    fn read_removable(dev: u64) -> bool {
        let base = format!(
            "/sys/dev/block/{}:{}",
            rustix::fs::major(dev),
            rustix::fs::minor(dev)
        );
        let read = |relative: &str| std::fs::read_to_string(format!("{base}/{relative}")).ok();
        super::is_removable_from_sysfs(
            read("removable").as_deref(),
            read("../removable").as_deref(),
        )
    }

    /// Asked once per device: sysfs does not change while it is mounted.
    pub fn is_removable_drive(target: &Metadata) -> bool {
        static KNOWN: OnceLock<Mutex<HashMap<u64, bool>>> = OnceLock::new();
        let dev = target.dev();
        let mut known = KNOWN
            .get_or_init(Mutex::default)
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *known.entry(dev).or_insert_with(|| read_removable(dev))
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
        if is_due(&WAITING, written) && is_removable_drive(&file.metadata()?) {
            file.sync_data()?;
        }
        Ok(())
    }

    pub fn finish(folder: &File) -> io::Result<()> {
        if is_removable_drive(&folder.metadata()?) {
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

    #[test]
    fn only_a_removable_disk_or_the_disk_of_a_partition_is_paced() {
        assert!(is_removable_from_sysfs(Some("1\n"), None));
        assert!(!is_removable_from_sysfs(Some("0\n"), Some("1\n")));
        assert!(is_removable_from_sysfs(None, Some("1\n")));
        assert!(!is_removable_from_sysfs(None, Some("0\n")));
        assert!(!is_removable_from_sysfs(None, None));
        assert!(!is_removable_from_sysfs(Some("garbage"), None));
    }
}

//! Progress on a slow drive. Linux takes written data into memory and writes
//! it to the drive later: without this the bar of a copy to a USB stick races
//! to the end, and the job says "done" while the stick is still being written.
//! On macOS and Windows nothing is done here.

use std::fs::File;
use std::io::{self, Seek, SeekFrom, Write};
use std::path::Path;

#[cfg(target_os = "linux")]
mod drive {
    use std::fs::{File, Metadata};
    use std::io;
    use std::os::unix::fs::MetadataExt as _;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::OnceLock;

    /// So much may wait in memory before the copy waits for the drive. Small
    /// enough for the bar to follow a slow stick, large enough to cost nothing
    /// on a fast one.
    const WAITING_LIMIT: u64 = 16 * 1024 * 1024;

    /// Bytes written since the last flush. One count for all files, because
    /// many small ones fill the memory just like a large one.
    static WAITING: AtomicU64 = AtomicU64::new(0);

    /// The drive of the home folder is left alone: it is fast, and a flush
    /// there waits for what every other program has written too.
    pub fn is_another_drive(target: &Metadata) -> bool {
        static HOME_DRIVE: OnceLock<Option<u64>> = OnceLock::new();
        let home = HOME_DRIVE.get_or_init(|| {
            std::fs::metadata(crate::home_dir())
                .ok()
                .map(|meta| meta.dev())
        });
        *home != Some(target.dev())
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
        if is_due(&WAITING, written) && is_another_drive(&file.metadata()?) {
            rustix::fs::syncfs(file)?;
        }
        Ok(())
    }

    pub fn finish(folder: &File) -> io::Result<()> {
        if is_another_drive(&folder.metadata()?) {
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
            let half = WAITING_LIMIT / 2;
            assert!(!is_due(&waiting, half));
            assert!(is_due(&waiting, half));
            assert!(!is_due(&waiting, half));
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

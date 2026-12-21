//! What identifies a file between two moments, so a queued delete can tell
//! that the entry it was confirmed for was replaced meanwhile.

use std::path::Path;
use std::sync::mpsc;
use std::time::SystemTime;

/// Device and inode where the system has them, always the modification time
/// and the length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceIdentity {
    #[cfg(unix)]
    device: u64,
    #[cfg(unix)]
    inode: u64,
    modified: Option<SystemTime>,
    len: u64,
}

impl SourceIdentity {
    /// `None` when the path cannot be read: a path on a server or inside an
    /// archive has no identity here, and a job queued for it is not checked.
    pub fn of(path: &Path) -> Option<Self> {
        std::fs::symlink_metadata(path)
            .ok()
            .map(Self::from_metadata)
    }

    /// Like [`Self::of`], but for what a link points at: the file an unpack reads.
    pub fn of_target(path: &Path) -> Option<Self> {
        std::fs::metadata(path).ok().map(Self::from_metadata)
    }

    fn from_metadata(meta: std::fs::Metadata) -> Self {
        #[cfg(unix)]
        let (device, inode) = {
            use std::os::unix::fs::MetadataExt as _;
            (meta.dev(), meta.ino())
        };
        Self {
            #[cfg(unix)]
            device,
            #[cfg(unix)]
            inode,
            modified: meta.modified().ok(),
            len: meta.len(),
        }
    }
}

/// What the paths of a queued job were when it was queued, by position. Read on a thread of its
/// own, because reading can hang on a network mount.
#[derive(Debug)]
pub struct QueuedIdentities(mpsc::Receiver<Vec<Option<SourceIdentity>>>);

impl QueuedIdentities {
    pub fn read(read: impl FnOnce() -> Vec<Option<SourceIdentity>> + Send + 'static) -> Self {
        let (sender, receiver) = mpsc::channel();
        // Not the blocking pool of the runtime: a hanging read there holds up quitting. When no
        // thread can be spawned the sender is dropped, and `wait` reports the read as failed.
        let spawned = std::thread::Builder::new().spawn(move || {
            // Nobody waits any more once the job was taken out of the queue.
            drop(sender.send(read()));
        });
        drop(spawned);
        Self(receiver)
    }

    /// For jobs without a check.
    pub fn known(identities: Vec<Option<SourceIdentity>>) -> Self {
        let (sender, receiver) = mpsc::channel();
        drop(sender.send(identities));
        Self(receiver)
    }

    /// `None` when the read failed: nothing is known then, and nothing may count as unchanged.
    pub fn wait(self) -> Option<Vec<Option<SourceIdentity>>> {
        self.0.recv().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_replaced_file_has_another_identity() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.txt");
        std::fs::write(&file, "one").unwrap();
        let before = SourceIdentity::of(&file).unwrap();
        assert_eq!(SourceIdentity::of(&file), Some(before));

        std::fs::write(&file, "longer content").unwrap();
        assert_ne!(SourceIdentity::of(&file), Some(before));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_a_replaced_file_changes_for_the_target_only() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("real.zip");
        let link = folder.path().join("link.zip");
        std::fs::write(&file, "one").unwrap();
        std::os::unix::fs::symlink(&file, &link).unwrap();
        let (own, target) = (SourceIdentity::of(&link), SourceIdentity::of_target(&link));

        std::fs::write(&file, "longer content").unwrap();
        assert_eq!(SourceIdentity::of(&link), own);
        assert_ne!(SourceIdentity::of_target(&link), target);
    }

    #[test]
    fn queuing_does_not_wait_for_the_read() {
        let (release, released) = mpsc::channel::<()>();
        let queued = QueuedIdentities::read(move || {
            released.recv().unwrap();
            vec![None]
        });
        release.send(()).unwrap();
        assert_eq!(queued.wait(), Some(vec![None]));
    }

    #[test]
    fn a_read_that_dies_leaves_nothing_known() {
        let queued = QueuedIdentities::read(|| panic!("the read dies"));
        assert_eq!(queued.wait(), None);
    }

    #[test]
    fn a_missing_path_has_no_identity() {
        assert_eq!(SourceIdentity::of(Path::new("/no/such/ncrs-file")), None);
    }
}

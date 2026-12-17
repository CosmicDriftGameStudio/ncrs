//! What identifies a file between two moments, so a queued delete can tell
//! that the entry it was confirmed for was replaced meanwhile.

use std::path::Path;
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
    fn a_missing_path_has_no_identity() {
        assert_eq!(SourceIdentity::of(Path::new("/no/such/ncrs-file")), None);
    }
}

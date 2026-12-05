use std::path::PathBuf;

use chrono::{DateTime, Utc};

use crate::{DocumentFields, FileStamp};

/// One document a query found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryHit {
    pub path: PathBuf,
    pub fields: DocumentFields,
    /// The index knows the file is gone.
    pub missing: bool,
    /// When the index found the file gone.
    pub missing_since: Option<DateTime<Utc>>,
    /// Size and date of the file when the index read it.
    pub stamp: Option<FileStamp>,
    /// The mail the file came from, when the file is the attachment of one.
    pub from_mail: Option<MailOrigin>,
}

/// The newest mail a file was an attachment of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailOrigin {
    /// The `From` header as the mail carried it.
    pub sender: String,
    pub sent_at: Option<DateTime<Utc>>,
}

impl QueryHit {
    /// The file is gone and no drive that is not connected could hold it.
    pub fn is_gone(&self) -> bool {
        self.missing && !self.is_on_absent_drive()
    }

    /// The file lies on a drive that is not connected now, so it may well be
    /// back when the drive is.
    pub fn is_on_absent_drive(&self) -> bool {
        self.missing && drive_is_absent(&self.path)
    }
}

/// Where a drive is mounted: the folder below these holds one drive.
const MOUNT_PARENTS: [&str; 4] = ["/Volumes", "/run/media", "/media", "/mnt"];

fn drive_is_absent(path: &std::path::Path) -> bool {
    use std::path::{Component, Path};
    let mut parts = path.components();
    if let Some(Component::Prefix(prefix)) = parts.next() {
        let root = format!("{}\\", prefix.as_os_str().to_string_lossy());
        return !Path::new(&root).exists();
    }
    MOUNT_PARENTS.iter().any(|parent| {
        let Ok(below) = path.strip_prefix(parent) else {
            return false;
        };
        let depth = usize::from(*parent == "/run/media" || *parent == "/media");
        let drive: std::path::PathBuf = below.components().take(depth + 1).collect();
        !drive.as_os_str().is_empty() && !Path::new(parent).join(drive).exists()
    })
}

use std::io;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, SystemTime};

use ncrs_os_probe::{FolderUse, Holder};

use crate::catalog::CatalogId;
use crate::scan::{Entry, EntryKind, Group};

/// How long one look at the open files of a folder may take.
pub const FOLDER_USE_LIMIT: Duration = Duration::from_secs(5);

/// Where the answers about running processes come from; a fake in tests.
pub trait ProcessSource: Send + Sync {
    /// `None` when the processes cannot be listed.
    fn processes(&self) -> Option<Vec<Holder>>;
    fn folder_use(&self, folder: &Path, limit: Duration) -> FolderUse;
}

/// The real system, through `ncrs-os-probe`.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemProbes;

impl ProcessSource for SystemProbes {
    fn processes(&self) -> Option<Vec<Holder>> {
        ncrs_os_probe::running_processes()
    }

    fn folder_use(&self, folder: &Path, limit: Duration) -> FolderUse {
        ncrs_os_probe::folder_in_use(folder, limit)
    }
}

/// What an unknown answer about running tools or open folders means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnknownUse {
    /// Unknown counts as in use: the entry is skipped.
    Skip,
    /// The user confirmed that ncrs cannot check here.
    AllowAfterConfirm,
}

/// What a delete does with an entry a running tool or an open file holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InUsePolicy {
    /// The entry is skipped.
    #[default]
    Respect,
    /// The user was asked and said "delete anyway": the checks for running tools, open files and
    /// changes since the measure (a running tool writes) are left out.
    Override,
}

/// Why an entry was left alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Skip {
    ToolRunning(Holder),
    FolderOpen(Holder),
    UseUnknown,
    Symlink,
    OtherDrive,
    Changed,
    Gone,
    NotGranted,
    Failed(String),
}

impl Skip {
    pub(crate) fn from_io(error: &io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::NotFound => Self::Gone,
            io::ErrorKind::PermissionDenied => Self::NotGranted,
            _ => Self::Failed(error.to_string()),
        }
    }
}

impl Skip {
    /// Reads back what the run log wrote for a skipped row (`tool-running brew 1234`).
    pub fn from_log_words(words: &str) -> Option<Self> {
        let trimmed = words.trim();
        let holder = |rest: &str| {
            let (name, pid) = rest.trim().rsplit_once(' ')?;
            Some(Holder {
                pid: pid.parse().ok()?,
                name: name.to_owned(),
            })
        };
        let (code, rest) = trimmed.split_once(' ').unwrap_or((trimmed, ""));
        match code {
            "tool-running" => holder(rest).map(Self::ToolRunning),
            "folder-open" => holder(rest).map(Self::FolderOpen),
            "use-unknown" => Some(Self::UseUnknown),
            "symlink" => Some(Self::Symlink),
            "other-drive" => Some(Self::OtherDrive),
            "changed" => Some(Self::Changed),
            "gone" => Some(Self::Gone),
            "not-granted" => Some(Self::NotGranted),
            "failed" => Some(Self::Failed(rest.to_owned())),
            _ => None,
        }
    }
}

/// What a check compares the folder on the disk against.
pub struct Subject<'a> {
    pub path: &'a Path,
    pub tools: &'a [&'static str],
    /// `None` when the size cannot be measured again from the path.
    pub bytes: Option<u64>,
    pub modified: Option<SystemTime>,
    pub device: Option<u64>,
    pub in_use: InUsePolicy,
}

pub fn check_before_delete(
    entry: &Entry,
    probes: &dyn ProcessSource,
    unknown: UnknownUse,
) -> Result<(), Skip> {
    check_entry(entry, probes, unknown, InUsePolicy::Respect).map(drop)
}

/// [`check_before_delete`] that also says whether the in-use check got a real answer
/// (`true`), or was let through because it could not tell and the user allowed that.
pub fn check_entry(
    entry: &Entry,
    probes: &dyn ProcessSource,
    unknown: UnknownUse,
    in_use: InUsePolicy,
) -> Result<bool, Skip> {
    let tools = match &entry.kind {
        EntryKind::Catalog(id) => id.tools(),
        EntryKind::Worktree(_) | EntryKind::Decide(_) => &[],
    };
    let measurable = !matches!(
        &entry.kind,
        EntryKind::Catalog(CatalogId::UnavailableSimulators)
    );
    check_subject(
        &Subject {
            path: &entry.path,
            tools,
            // A size cut short by the time limit cannot be matched by a second walk.
            bytes: (measurable && !entry.size.partial).then_some(entry.size.bytes),
            modified: entry.modified,
            device: entry.device,
            in_use: if entry.group == Group::InUse {
                in_use
            } else {
                InUsePolicy::Respect
            },
        },
        probes,
        unknown,
    )
}

pub fn check_subject(
    subject: &Subject<'_>,
    probes: &dyn ProcessSource,
    unknown: UnknownUse,
) -> Result<bool, Skip> {
    let mut answered = true;
    let metadata =
        std::fs::symlink_metadata(subject.path).map_err(|error| Skip::from_io(&error))?;
    if metadata.file_type().is_symlink() {
        return Err(Skip::Symlink);
    }
    if subject.device.is_some() && device_of(subject.path, &metadata) != subject.device {
        return Err(Skip::OtherDrive);
    }
    if subject.in_use == InUsePolicy::Override {
        return Ok(false);
    }
    match probes.processes() {
        Some(running) => {
            if let Some(holder) = running
                .into_iter()
                .find(|holder| runs_tool(holder, subject.tools))
            {
                return Err(Skip::ToolRunning(holder));
            }
        }
        None if unknown == UnknownUse::Skip => return Err(Skip::UseUnknown),
        None => answered = false,
    }
    match probes.folder_use(subject.path, FOLDER_USE_LIMIT) {
        FolderUse::Free => {}
        FolderUse::Held(holders) => {
            return Err(holders
                .into_iter()
                .next()
                .map_or(Skip::UseUnknown, Skip::FolderOpen));
        }
        FolderUse::Unknown(_) if unknown == UnknownUse::Skip => return Err(Skip::UseUnknown),
        FolderUse::Unknown(_) => answered = false,
    }
    if subject.modified.is_some() && metadata.modified().ok() != subject.modified {
        return Err(Skip::Changed);
    }
    if let Some(bytes) = subject.bytes {
        let now = measured_bytes(subject.path, &metadata).ok_or(Skip::Changed)?;
        if now != bytes {
            return Err(Skip::Changed);
        }
    }
    Ok(answered)
}

pub fn measured_bytes(path: &Path, metadata: &std::fs::Metadata) -> Option<u64> {
    if metadata.is_dir() {
        let never = AtomicBool::new(false);
        ncrs_fs::measure_folder(path, &never).map(|size| size.bytes)
    } else {
        Some(metadata.len())
    }
}

pub fn runs_tool(holder: &Holder, tools: &[&str]) -> bool {
    let lowered = holder.name.to_lowercase();
    let name = lowered.strip_suffix(".exe").unwrap_or(&lowered);
    tools.iter().any(|tool| tool.to_lowercase() == name)
}

#[cfg(unix)]
pub fn device_of(_path: &Path, metadata: &std::fs::Metadata) -> Option<u64> {
    use std::os::unix::fs::MetadataExt as _;
    Some(metadata.dev())
}

#[cfg(windows)]
pub fn device_of(path: &Path, _metadata: &std::fs::Metadata) -> Option<u64> {
    ncrs_os_probe::volume_serial_of(path)
}

#[cfg(not(any(unix, windows)))]
pub fn device_of(_path: &Path, _metadata: &std::fs::Metadata) -> Option<u64> {
    None
}

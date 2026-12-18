//! What Files (GNOME) lists on Linux and the drive menu shows too: mounts in
//! `/proc/mounts`, GNOME's network mounts and plugged-in drives that are not
//! mounted yet. The parsers take text, so they run on any machine.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use super::{last_component, BlockDevice, Volume};

/// Mount points of removable media and manual mounts.
pub(in crate::volumes) const MOUNT_PARENTS: [&str; 3] = ["/media", "/run/media", "/mnt"];

/// Kernel and helper file systems: never a place a user goes to, wherever
/// they are mounted.
const PSEUDO_FILE_SYSTEMS: &[&str] = &[
    "proc",
    "sysfs",
    "tmpfs",
    "devtmpfs",
    "devpts",
    "overlay",
    "squashfs",
    "autofs",
    "cgroup",
    "cgroup2",
    "securityfs",
    "debugfs",
    "tracefs",
    "configfs",
    "fusectl",
    "mqueue",
    "hugetlbfs",
    "pstore",
    "bpf",
    "binfmt_misc",
    "efivarfs",
    "ramfs",
    "rpc_pipefs",
    "nsfs",
    "selinuxfs",
    "fuse.portal",
    "fuse.gvfsd-fuse",
    "fuse.lxcfs",
];

/// What a line of `/etc/fstab` says about the file manager's list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::volumes) enum FstabHint {
    Show,
    Hide,
}

/// The mount points with `x-gvfs-show` or `x-gvfs-hide` among their options.
/// A mount point with both is hidden.
pub(in crate::volumes) fn fstab_hints(fstab: &str) -> HashMap<PathBuf, FstabHint> {
    let mut hints = HashMap::new();
    for line in fstab.lines().map(str::trim).filter(|l| !l.starts_with('#')) {
        let mut fields = line.split_whitespace();
        let (Some(mount_point), Some(options)) = (fields.nth(1), fields.nth(1)) else {
            continue;
        };
        let path = PathBuf::from(unescape_mount_field(mount_point));
        for option in options.split(',') {
            match option {
                "x-gvfs-hide" => {
                    hints.insert(path.clone(), FstabHint::Hide);
                }
                "x-gvfs-show" => {
                    hints.entry(path.clone()).or_insert(FstabHint::Show);
                }
                _ => {}
            }
        }
    }
    hints
}

fn is_under_visible_home(path: &Path, home: &Path) -> bool {
    path.strip_prefix(home).is_ok_and(|inside| {
        let mut parts = inside.components().peekable();
        parts.peek().is_some()
            && parts.all(|part| match part {
                Component::Normal(name) => !name.to_string_lossy().starts_with('.'),
                _ => false,
            })
    })
}

/// The volumes among the lines of `/proc/mounts`: mount points under
/// [`MOUNT_PARENTS`] or under a visible folder of `home`, and those `fstab`
/// asks to show; sorted by name. `x-gvfs-hide` and the pseudo file systems
/// are left out. Other mounts (`/proc`, `/sys`, bind mounts of system paths)
/// are not places a user goes to.
pub(in crate::volumes) fn mounted_volumes(mounts: &str, fstab: &str, home: &Path) -> Vec<Volume> {
    let hints = fstab_hints(fstab);
    let mut volumes: Vec<Volume> = mounts
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace().skip(1);
            let mount_point = fields.next()?;
            let file_system = fields.next().unwrap_or_default();
            Some((
                PathBuf::from(unescape_mount_field(mount_point)),
                file_system,
            ))
        })
        .filter(|(_, file_system)| !PSEUDO_FILE_SYSTEMS.contains(file_system))
        .filter(|(path, _)| match hints.get(path) {
            Some(FstabHint::Hide) => false,
            Some(FstabHint::Show) => true,
            None => {
                MOUNT_PARENTS.iter().any(|parent| path.starts_with(parent))
                    || is_under_visible_home(path, home)
            }
        })
        .map(|(path, _)| Volume::named_by_path(path))
        .collect();
    volumes.sort_by_cached_key(|volume| volume.name.to_lowercase());
    volumes
}

/// `/proc/mounts` writes a space, tab, newline or backslash in a path as a
/// backslash and three octal digits (`\040`).
pub(in crate::volumes) fn unescape_mount_field(field: &str) -> String {
    let bytes = field.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while let Some(&byte) = bytes.get(index) {
        let octal = bytes
            .get(index + 1..index + 4)
            .filter(|_| byte == b'\\')
            .filter(|digits| digits.iter().all(|d| (b'0'..=b'7').contains(d)))
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 8).ok());
        match octal {
            Some(value) => {
                out.push(value);
                index += 4;
            }
            None => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Runs `work` on its own thread and waits at most `limit` for the answer.
/// A call that hangs in the kernel (a dead network mount) keeps its thread
/// but not the caller.
pub(in crate::volumes) fn within<T: Send + 'static>(
    limit: Duration,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(work());
    });
    receiver.recv_timeout(limit).ok()
}

/// [`within`], but one run at a time per `running`: while an earlier call of
/// the same source is still stuck (its thread cannot be killed), a new one
/// gives nothing at once instead of piling up another thread per menu open.
pub(in crate::volumes) fn within_once<T: Send + 'static>(
    running: &'static AtomicBool,
    limit: Duration,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    if running.swap(true, Ordering::AcqRel) {
        return None;
    }
    within(limit, move || {
        struct Release(&'static AtomicBool);
        impl Drop for Release {
            fn drop(&mut self) {
                self.0.store(false, Ordering::Release);
            }
        }
        let _release = Release(running);
        work()
    })
}

static GVFS_READ_RUNNING: AtomicBool = AtomicBool::new(false);

/// The folders GNOME mounts network places in, one per place. Only names are
/// read, nothing is looked at: this is a FUSE directory and can hang, so the
/// read has a time limit and gives nothing when it is missed.
pub(in crate::volumes) fn gvfs_volumes(dir: &Path, limit: Duration) -> Vec<Volume> {
    let listed = dir.to_path_buf();
    let names = within_once(&GVFS_READ_RUNNING, limit, move || {
        std::fs::read_dir(listed)
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .map(|entry| entry.file_name().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    })
    .unwrap_or_default();
    let mut volumes: Vec<Volume> = names
        .into_iter()
        .map(|folder| Volume::new(gvfs_display_name(&folder), dir.join(&folder)))
        .collect();
    volumes.sort_by_cached_key(|volume| volume.name.to_lowercase());
    volumes
}

/// `$XDG_RUNTIME_DIR/gvfs`, or `/run/user/<uid>/gvfs` without the variable.
pub(in crate::volumes) fn gvfs_dir(runtime_dir: Option<&str>, uid: u32) -> PathBuf {
    match runtime_dir.filter(|dir| !dir.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(format!("/run/user/{uid}")),
    }
    .join("gvfs")
}

/// `smb-share:server=nas,share=foto` is `foto (nas)`, `sftp:host=x,user=y`
/// is `x`. Anything not understood keeps the folder name.
pub(in crate::volumes) fn gvfs_display_name(folder: &str) -> String {
    let Some((scheme, parameters)) = folder.split_once(':') else {
        return folder.to_string();
    };
    let value = |wanted: &str| {
        parameters
            .split(',')
            .filter_map(|pair| pair.split_once('='))
            .find(|(key, _)| *key == wanted)
            .map(|(_, value)| percent_decoded(value))
            .filter(|value| !value.is_empty())
    };
    let shown = match scheme {
        "smb-share" => value("share").map(|share| match value("server") {
            Some(server) => format!("{share} ({server})"),
            None => share,
        }),
        "afp-volume" => value("volume").map(|volume| match value("host") {
            Some(host) => format!("{volume} ({host})"),
            None => volume,
        }),
        _ => value("host"),
    };
    shown.unwrap_or_else(|| folder.to_string())
}

fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while let Some(&byte) = bytes.get(index) {
        let decoded = bytes
            .get(index + 1..index + 3)
            .filter(|_| byte == b'%')
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        match decoded {
            Some(value) => {
                out.push(value);
                index += 3;
            }
            None => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// One device of `lsblk --pairs`, as far as the drive menu needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::volumes) struct BlockRow {
    pub path: String,
    pub label: String,
    pub file_system: String,
    pub mount_points: Vec<String>,
    pub kind: String,
    pub partition_type: String,
}

/// `KEY="value" KEY="value"`: lsblk writes `"`, `\` and anything unprintable
/// as `\xNN`. `None` for a line that is not that.
fn parse_pairs(line: &str) -> Option<HashMap<String, String>> {
    let bytes = line.as_bytes();
    let mut pairs = HashMap::new();
    let mut index = 0;
    loop {
        while bytes.get(index) == Some(&b' ') {
            index += 1;
        }
        if index >= bytes.len() {
            break;
        }
        let key_end = index + line.get(index..)?.find('=')?;
        let key = line.get(index..key_end)?;
        if key.is_empty() || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            return None;
        }
        index = key_end + 1;
        if bytes.get(index) != Some(&b'"') {
            return None;
        }
        index += 1;
        let mut value = Vec::new();
        loop {
            match bytes.get(index)? {
                b'"' => {
                    index += 1;
                    break;
                }
                b'\\' if bytes.get(index + 1) == Some(&b'x') => {
                    let escaped = bytes
                        .get(index + 2..index + 4)
                        .and_then(|digits| std::str::from_utf8(digits).ok())
                        .and_then(|digits| u8::from_str_radix(digits, 16).ok());
                    match escaped {
                        Some(byte) => {
                            value.push(byte);
                            index += 4;
                        }
                        None => {
                            value.push(b'\\');
                            index += 1;
                        }
                    }
                }
                byte => {
                    value.push(*byte);
                    index += 1;
                }
            }
        }
        pairs.insert(
            key.to_string(),
            String::from_utf8_lossy(&value).into_owned(),
        );
    }
    (!pairs.is_empty()).then_some(pairs)
}

/// The devices in the output of `lsblk --pairs`. Lines that are not pairs and
/// devices without a path are skipped. Older lsblk call the mount points
/// `MOUNTPOINT`.
pub(in crate::volumes) fn parse_lsblk(output: &str) -> Vec<BlockRow> {
    output
        .lines()
        .filter_map(parse_pairs)
        .filter_map(|mut pairs| {
            let mut take = |key: &str| pairs.remove(key).unwrap_or_default();
            let path = take("PATH");
            if path.is_empty() {
                return None;
            }
            let mut mount_points = take("MOUNTPOINTS");
            if mount_points.is_empty() {
                mount_points = take("MOUNTPOINT");
            }
            Some(BlockRow {
                path,
                label: take("LABEL"),
                file_system: take("FSTYPE"),
                mount_points: mount_points
                    .split('\n')
                    .map(str::trim)
                    .filter(|point| !point.is_empty())
                    .map(str::to_string)
                    .collect(),
                kind: take("TYPE"),
                partition_type: take("PARTTYPENAME"),
            })
        })
        .collect()
}

const NOT_BROWSABLE_FILE_SYSTEMS: &[&str] = &[
    "swap",
    "crypto_LUKS",
    "LVM2_member",
    "LVM1_member",
    "linux_raid_member",
    "isw_raid_member",
    "ddf_raid_member",
    "zfs_member",
    "bcache",
];

/// EFI system, recovery and boot partitions are the system's, not data.
fn is_system_partition(partition_type: &str) -> bool {
    let lower = partition_type.to_lowercase();
    ["efi", "recovery", "boot"]
        .iter()
        .any(|word| lower.contains(word))
}

/// The devices Files would list without a mount: a partition or disk with a
/// file system it can open, mounted nowhere. Named after the label, else the
/// device. Sorted by name.
pub(in crate::volumes) fn unmounted_volumes(rows: &[BlockRow]) -> Vec<Volume> {
    let mut volumes: Vec<Volume> = rows
        .iter()
        .filter(|row| matches!(row.kind.as_str(), "part" | "disk"))
        .filter(|row| !row.file_system.is_empty() && row.mount_points.is_empty())
        .filter(|row| !NOT_BROWSABLE_FILE_SYSTEMS.contains(&row.file_system.as_str()))
        .filter(|row| !is_system_partition(&row.partition_type))
        .map(|row| {
            let device = PathBuf::from(&row.path);
            let name = Some(row.label.clone())
                .filter(|label| !label.is_empty())
                .or_else(|| last_component(&device))
                .unwrap_or_else(|| row.path.clone());
            Volume::unmounted_device(name, BlockDevice::new(device))
        })
        .collect();
    volumes.sort_by_cached_key(|volume| volume.name.to_lowercase());
    volumes
}

/// Where `device` is mounted, from the rows `lsblk` gave for it.
pub(in crate::volumes) fn mount_point_of(rows: &[BlockRow], device: &Path) -> Option<PathBuf> {
    rows.iter()
        .find(|row| Path::new(&row.path) == device)
        .and_then(|row| row.mount_points.first())
        .map(PathBuf::from)
}

/// What `udisksctl` said when it failed: its error text, else its output.
pub(in crate::volumes) fn failure_text(stderr: &str, stdout: &str) -> String {
    [stderr, stdout]
        .into_iter()
        .map(str::trim)
        .find(|text| !text.is_empty())
        .unwrap_or_default()
        .to_string()
}

#[cfg(target_os = "linux")]
mod system {
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::sync::atomic::AtomicBool;
    use std::time::Duration;

    use super::{
        failure_text, gvfs_dir, gvfs_volumes, mount_point_of, mounted_volumes, parse_lsblk,
        unmounted_volumes, within_once, BlockRow,
    };
    use crate::volumes::{home_dir, BlockDevice, Volume};

    const MOUNTS_FILE: &str = "/proc/mounts";
    const FSTAB_FILE: &str = "/etc/fstab";
    const LSBLK: &str = "/usr/bin/lsblk";
    const UDISKSCTL: &str = "/usr/bin/udisksctl";
    const GVFS_LIMIT: Duration = Duration::from_millis(500);
    const LSBLK_LIMIT: Duration = Duration::from_secs(3);

    fn read_text(file: &str) -> String {
        std::fs::read(file)
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .unwrap_or_default()
    }

    /// One run at a time each for the drive list and for the query after a
    /// mount: a list call that is still running must not make the mount look
    /// failed, and the other way round.
    static LSBLK_LIST_RUNNING: AtomicBool = AtomicBool::new(false);
    static LSBLK_DEVICE_RUNNING: AtomicBool = AtomicBool::new(false);

    /// `lsblk` without a shell. Older versions do not know `MOUNTPOINTS`, so
    /// the singular is tried when the plural is refused, and before 2.35 not
    /// `PARTTYPENAME` either: then no partition counts as a system one.
    /// `None` without `lsblk` or when it takes too long.
    fn lsblk_rows(device: Option<PathBuf>) -> Option<Vec<BlockRow>> {
        let running = if device.is_some() {
            &LSBLK_DEVICE_RUNNING
        } else {
            &LSBLK_LIST_RUNNING
        };
        within_once(running, LSBLK_LIMIT, move || {
            [
                "MOUNTPOINTS,TYPE,PARTTYPENAME",
                "MOUNTPOINT,TYPE,PARTTYPENAME",
                "MOUNTPOINT,TYPE",
            ]
            .into_iter()
            .find_map(|columns| {
                let mut command = Command::new(LSBLK);
                command
                    .args(["--pairs", "-o"])
                    .arg(format!("PATH,LABEL,FSTYPE,{columns}"))
                    .stdin(Stdio::null());
                command.args(device.as_deref());
                let output = command.output().ok()?;
                output
                    .status
                    .success()
                    .then(|| parse_lsblk(&String::from_utf8_lossy(&output.stdout)))
            })
        })
        .flatten()
    }

    /// Everything the drive menu lists on Linux besides `/` and home.
    pub(in crate::volumes) fn platform_volumes() -> Vec<Volume> {
        let home = home_dir();
        let mut volumes = mounted_volumes(&read_text(MOUNTS_FILE), &read_text(FSTAB_FILE), &home);
        let runtime_dir = std::env::var("XDG_RUNTIME_DIR").ok();
        let uid = nix::unistd::Uid::current().as_raw();
        volumes.extend(gvfs_volumes(
            &gvfs_dir(runtime_dir.as_deref(), uid),
            GVFS_LIMIT,
        ));
        volumes.extend(unmounted_volumes(&lsblk_rows(None).unwrap_or_default()));
        volumes
    }

    fn mounted_at(device: &Path) -> Option<PathBuf> {
        mount_point_of(&lsblk_rows(Some(device.to_path_buf()))?, device)
    }

    /// Mounts `device` the way the desktop does, with a prompt for the
    /// password when polkit wants one, and says where it is mounted. The
    /// mount point is asked of `lsblk` afterwards instead of read from the
    /// text of `udisksctl`. A device that was mounted in the meantime is
    /// reported as mounted, not as an error.
    pub(in crate::volumes) fn mount_block_device(device: &BlockDevice) -> Result<PathBuf, String> {
        let path = device.path();
        if !path.starts_with("/dev/") {
            return Err(path.display().to_string());
        }
        let output = Command::new(UDISKSCTL)
            .args(["mount", "--block-device"])
            .arg(path)
            .stdin(Stdio::null())
            .output()
            .map_err(|error| error.to_string())?;
        if let Some(mount_point) = mounted_at(path) {
            return Ok(mount_point);
        }
        let said = failure_text(
            &String::from_utf8_lossy(&output.stderr),
            &String::from_utf8_lossy(&output.stdout),
        );
        Err(if said.is_empty() {
            output.status.to_string()
        } else {
            said
        })
    }
}

#[cfg(target_os = "linux")]
pub(in crate::volumes) use system::{mount_block_device, platform_volumes};

// A failing assertion in a test is the signal, so `unwrap` belongs here.
#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(volumes: &[Volume]) -> Vec<(&str, &str)> {
        volumes
            .iter()
            .map(|v| (v.name.as_str(), v.path.to_str().unwrap()))
            .collect()
    }

    const HOME: &str = "/home/marc";

    #[test]
    fn only_removable_and_manual_mounts_are_volumes() {
        let mounts = "\
sysfs /sys sysfs rw,nosuid 0 0
/dev/nvme0n1p2 / ext4 rw 0 0
/dev/sda1 /run/media/user/STICK vfat rw 0 0
server:/share /mnt/nas nfs rw 0 0
/dev/sdb1 /media/disk\\040two ext4 rw 0 0
tmpfs /run/user/1000 tmpfs rw 0 0
/dev/sdc1 /mnt2 ext4 rw 0 0
";
        assert_eq!(
            pairs(&mounted_volumes(mounts, "", Path::new(HOME))),
            [
                ("disk two", "/media/disk two"),
                ("nas", "/mnt/nas"),
                ("STICK", "/run/media/user/STICK"),
            ]
        );
    }

    #[test]
    fn mounts_in_a_visible_home_folder_are_volumes() {
        let mounts = "\
/dev/sdb1 /home/marc/Fotos ext4 rw 0 0
/dev/sdb2 /home/marc/.cache/hidden ext4 rw 0 0
/dev/sdb3 /home/marc ext4 rw 0 0
/dev/sdb4 /home/other/Fotos ext4 rw 0 0
tmpfs /home/marc/ram tmpfs rw 0 0
fuse.sshfs /home/marc/server fuse.sshfs rw 0 0
";
        assert_eq!(
            pairs(&mounted_volumes(mounts, "", Path::new(HOME))),
            [
                ("Fotos", "/home/marc/Fotos"),
                ("server", "/home/marc/server")
            ]
        );
    }

    #[test]
    fn fstab_can_show_and_hide_mounts() {
        let fstab = "\
# comment x-gvfs-show
UUID=1 /data ext4 defaults,x-gvfs-show 0 2
UUID=2 /mnt/backup ext4 defaults,x-gvfs-hide 0 2
UUID=3 /srv/both ext4 x-gvfs-show,x-gvfs-hide 0 2
UUID=4 /mnt/plain ext4 defaults 0 2
short
";
        let mounts = "\
/dev/a /data ext4 rw 0 0
/dev/b /mnt/backup ext4 rw 0 0
/dev/c /srv/both ext4 rw 0 0
/dev/d /mnt/plain ext4 rw 0 0
/dev/e /srv/other ext4 rw 0 0
";
        assert_eq!(
            pairs(&mounted_volumes(mounts, fstab, Path::new(HOME))),
            [("data", "/data"), ("plain", "/mnt/plain")]
        );
        assert_eq!(
            fstab_hints(fstab).get(Path::new("/srv/both")),
            Some(&FstabHint::Hide)
        );
    }

    #[test]
    fn pseudo_file_systems_are_never_volumes_even_when_fstab_shows_them() {
        let mounts = "\
proc /mnt/proc proc rw 0 0
overlay /mnt/o overlay rw 0 0
/dev/loop3 /mnt/snap squashfs ro 0 0
gvfsd-fuse /media/gvfs fuse.gvfsd-fuse rw 0 0
portal /home/marc/doc fuse.portal rw 0 0
";
        assert!(mounted_volumes(
            mounts,
            "portal /home/marc/doc x x-gvfs-show",
            Path::new(HOME)
        )
        .is_empty());
    }

    #[test]
    fn octal_escapes_are_decoded() {
        assert_eq!(unescape_mount_field("/mnt/a\\040b"), "/mnt/a b");
        assert_eq!(unescape_mount_field("/mnt/t\\011ab\\012"), "/mnt/t\tab\n");
        assert_eq!(
            unescape_mount_field("/mnt/back\\134slash"),
            "/mnt/back\\slash"
        );
        // Not an escape: too short, or not octal.
        assert_eq!(unescape_mount_field("/mnt/a\\04"), "/mnt/a\\04");
        assert_eq!(unescape_mount_field("/mnt/a\\089"), "/mnt/a\\089");
        // Multi-byte UTF-8 is written as plain bytes, escapes are decoded as bytes.
        assert_eq!(unescape_mount_field("/mnt/Gr\u{fc}n"), "/mnt/Gr\u{fc}n");
        assert_eq!(unescape_mount_field("/mnt/Gr\\303\\274n"), "/mnt/Gr\u{fc}n");
    }

    #[test]
    fn mounts_without_a_second_field_are_skipped() {
        assert!(mounted_volumes("garbage\n\n", "", Path::new(HOME)).is_empty());
    }

    #[test]
    fn gvfs_folders_are_named_like_in_files() {
        assert_eq!(
            gvfs_display_name("smb-share:server=nas,share=foto"),
            "foto (nas)"
        );
        assert_eq!(gvfs_display_name("sftp:host=x,user=y"), "x");
        assert_eq!(
            gvfs_display_name("dav:host=cloud.example.org,ssl=true"),
            "cloud.example.org"
        );
        assert_eq!(
            gvfs_display_name("google-drive:host=me%40gmail.com"),
            "me@gmail.com"
        );
        assert_eq!(
            gvfs_display_name("afp-volume:host=mac,user=u,volume=Time%20Machine"),
            "Time Machine (mac)"
        );
        assert_eq!(
            gvfs_display_name("smb-share:server=nas"),
            "smb-share:server=nas"
        );
        assert_eq!(gvfs_display_name("mtp"), "mtp");
        assert_eq!(gvfs_display_name("weird:a=b"), "weird:a=b");
    }

    #[test]
    fn the_gvfs_folder_comes_from_the_runtime_dir_or_the_user_id() {
        assert_eq!(
            gvfs_dir(Some("/run/user/7"), 1000),
            Path::new("/run/user/7/gvfs")
        );
        assert_eq!(gvfs_dir(None, 1000), Path::new("/run/user/1000/gvfs"));
        assert_eq!(gvfs_dir(Some(""), 1000), Path::new("/run/user/1000/gvfs"));
    }

    // Windows takes no ':' in a folder name.
    #[cfg(unix)]
    #[test]
    fn gvfs_folders_are_listed_by_name() {
        let dir = tempfile::Builder::new()
            .prefix("ncrs-gvfs-")
            .tempdir()
            .unwrap();
        std::fs::create_dir(dir.path().join("smb-share:server=nas,share=foto")).unwrap();
        std::fs::create_dir(dir.path().join("sftp:host=alpha,user=y")).unwrap();
        let volumes = gvfs_volumes(dir.path(), Duration::from_secs(5));
        let names: Vec<_> = volumes.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names, ["alpha", "foto (nas)"]);
        assert_eq!(
            volumes[1].path,
            dir.path().join("smb-share:server=nas,share=foto")
        );
    }

    #[test]
    fn without_gvfs_nothing_is_listed() {
        assert!(gvfs_volumes(Path::new("/definitely/not/here"), Duration::from_secs(5)).is_empty());
    }

    #[test]
    fn a_read_that_hangs_gives_nothing_after_the_limit() {
        let answer = within(Duration::from_millis(50), || {
            std::thread::sleep(Duration::from_secs(5));
            1
        });
        assert_eq!(answer, None);
        assert_eq!(within(Duration::from_secs(5), || 2), Some(2));
    }

    #[test]
    fn a_stuck_probe_blocks_a_second_one_until_it_ends() {
        static RUNNING: AtomicBool = AtomicBool::new(false);
        let (release, wait) = mpsc::channel::<()>();
        let (started, is_started) = mpsc::channel::<()>();
        let first = within_once(&RUNNING, Duration::from_millis(50), move || {
            started.send(()).unwrap();
            let _ = wait.recv();
            1
        });
        assert_eq!(first, None);
        is_started.recv().unwrap();
        assert_eq!(within_once(&RUNNING, Duration::from_secs(5), || 2), None);

        release.send(()).unwrap();
        // The thread resets the flag when it ends.
        let started_at = std::time::Instant::now();
        while RUNNING.load(Ordering::Acquire) {
            assert!(
                started_at.elapsed() < Duration::from_secs(5),
                "never released"
            );
            std::thread::yield_now();
        }
        assert_eq!(within_once(&RUNNING, Duration::from_secs(5), || 3), Some(3));
    }

    const LSBLK_OUTPUT: &str = r#"PATH="/dev/nvme0n1" LABEL="" FSTYPE="" MOUNTPOINTS="" TYPE="disk" PARTTYPENAME=""
PATH="/dev/nvme0n1p1" LABEL="" FSTYPE="vfat" MOUNTPOINTS="/boot/efi" TYPE="part" PARTTYPENAME="EFI System"
PATH="/dev/nvme0n1p2" LABEL="" FSTYPE="ext4" MOUNTPOINTS="/" TYPE="part" PARTTYPENAME="Linux filesystem"
PATH="/dev/sda1" LABEL="Fotos \x26 mehr" FSTYPE="exfat" MOUNTPOINTS="" TYPE="part" PARTTYPENAME="Microsoft basic data"
PATH="/dev/sdb1" LABEL="" FSTYPE="ntfs" MOUNTPOINTS="" TYPE="part" PARTTYPENAME="Microsoft basic data"
PATH="/dev/sdb2" LABEL="" FSTYPE="ntfs" MOUNTPOINTS="" TYPE="part" PARTTYPENAME="Windows recovery environment"
PATH="/dev/sdb3" LABEL="" FSTYPE="vfat" MOUNTPOINTS="" TYPE="part" PARTTYPENAME="EFI System"
PATH="/dev/sdc1" LABEL="" FSTYPE="swap" MOUNTPOINTS="[SWAP]" TYPE="part" PARTTYPENAME="Linux swap"
PATH="/dev/sdc2" LABEL="" FSTYPE="crypto_LUKS" MOUNTPOINTS="" TYPE="part" PARTTYPENAME="Linux filesystem"
PATH="/dev/sdc3" LABEL="" FSTYPE="LVM2_member" MOUNTPOINTS="" TYPE="part" PARTTYPENAME="Linux LVM"
PATH="/dev/sdc4" LABEL="" FSTYPE="ext4" MOUNTPOINTS="/mnt/a\x20b\x0a/mnt/other" TYPE="part" PARTTYPENAME="Linux filesystem"
PATH="/dev/loop0" LABEL="" FSTYPE="squashfs" MOUNTPOINTS="" TYPE="loop" PARTTYPENAME=""
PATH="/dev/sdd" LABEL="STICK" FSTYPE="vfat" MOUNTPOINTS="" TYPE="disk" PARTTYPENAME=""
PATH="/dev/mapper/vg-root" LABEL="" FSTYPE="ext4" MOUNTPOINTS="" TYPE="lvm" PARTTYPENAME=""
"#;

    #[test]
    fn lsblk_pairs_are_read_with_their_escapes() {
        let rows = parse_lsblk(LSBLK_OUTPUT);
        assert_eq!(rows.len(), 14);
        assert_eq!(rows[3].label, "Fotos & mehr");
        assert_eq!(rows[10].mount_points, ["/mnt/a b", "/mnt/other"]);
        assert_eq!(rows[1].partition_type, "EFI System");
    }

    #[test]
    fn only_plugged_in_drives_with_a_file_system_and_no_mount_are_offered() {
        let volumes = unmounted_volumes(&parse_lsblk(LSBLK_OUTPUT));
        assert_eq!(
            pairs(&volumes),
            [
                ("Fotos & mehr", "/dev/sda1"),
                ("sdb1", "/dev/sdb1"),
                ("STICK", "/dev/sdd"),
            ]
        );
        assert_eq!(
            volumes[2].unmounted.as_ref().map(BlockDevice::path),
            Some(Path::new("/dev/sdd"))
        );
    }

    #[test]
    fn an_old_lsblk_names_the_column_in_the_singular() {
        let rows = parse_lsblk(
            "PATH=\"/dev/sda1\" LABEL=\"\" FSTYPE=\"ext4\" MOUNTPOINT=\"/mnt/x\" TYPE=\"part\" PARTTYPENAME=\"\"\n\
             PATH=\"/dev/sda2\" LABEL=\"\" FSTYPE=\"ext4\" MOUNTPOINT=\"\" TYPE=\"part\" PARTTYPENAME=\"\"\n",
        );
        assert_eq!(rows[0].mount_points, ["/mnt/x"]);
        assert_eq!(pairs(&unmounted_volumes(&rows)), [("sda2", "/dev/sda2")]);
    }

    #[test]
    fn garbage_from_lsblk_gives_no_devices() {
        for garbage in [
            "",
            "lsblk: command not found\n",
            "PATH=/dev/sda1\n",
            "PATH=\"/dev/sda1\n",
            "=\"x\"\n",
            "LABEL=\"no path\" FSTYPE=\"ext4\"\n",
            "\u{0}\u{1}\n\n",
        ] {
            assert!(
                unmounted_volumes(&parse_lsblk(garbage)).is_empty(),
                "{garbage:?}"
            );
        }
    }

    #[test]
    fn the_mount_point_of_a_device_is_read_from_its_row() {
        let rows = parse_lsblk(LSBLK_OUTPUT);
        assert_eq!(
            mount_point_of(&rows, Path::new("/dev/sdc4")),
            Some(PathBuf::from("/mnt/a b"))
        );
        assert_eq!(mount_point_of(&rows, Path::new("/dev/sda1")), None);
        assert_eq!(mount_point_of(&rows, Path::new("/dev/none")), None);
    }

    #[test]
    fn the_failure_text_prefers_the_error_output() {
        assert_eq!(failure_text(" Error mounting\n", "out"), "Error mounting");
        assert_eq!(failure_text("  ", "out\n"), "out");
        assert_eq!(failure_text("", ""), "");
    }
}

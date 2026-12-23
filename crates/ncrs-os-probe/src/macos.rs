//! libproc: every process, its working directory and its open files. Buffers are
//! plain bytes or the `libc` structs; the kernel fills them and the path is read
//! from the known offset. Processes of other users refuse and are skipped.

use std::collections::{HashMap, HashSet};
use std::ffi::{c_int, c_void};
use std::fs;
use std::mem::offset_of;
use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::{FolderUse, Holder, ProcessFigures, UnknownWhy, Unreaped};

/// `PROC_PIDFDVNODEPATHINFO`, which `libc` does not define.
const PROC_PIDFDVNODEPATHINFO: c_int = 2;

/// `struct proc_fileinfo`: open flags, status, offset, type, guard flags.
const PROC_FILEINFO_SIZE: usize = 24;

/// `vnode_fdinfowithpath` is a `proc_fileinfo` followed by a `vnode_info_path`;
/// the path is the last part of both.
const FD_INFO_SIZE: usize = PROC_FILEINFO_SIZE + size_of::<libc::vnode_info_path>();
const FD_PATH_OFFSET: usize = PROC_FILEINFO_SIZE + size_of::<libc::vnode_info>();
const CWD_INFO_SIZE: usize = size_of::<libc::proc_vnodepathinfo>();
const CWD_PATH_OFFSET: usize = size_of::<libc::vnode_info>();
const PATH_BYTES: usize = 1024;

pub fn folder_use(folder: &Path) -> FolderUse {
    folder_use_among(folder, &all_pids())
}

/// An empty process list means the listing failed (this process is always in it), so the
/// folder is not reported free.
fn folder_use_among(folder: &Path, pids: &[c_int]) -> FolderUse {
    if pids.is_empty() {
        return FolderUse::Unknown(UnknownWhy::Failed("no process list".to_owned()));
    }
    let canonical = fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
    let mut held = Vec::new();
    for &pid in pids {
        if process_holds(pid, &canonical) {
            held.push(Holder {
                pid: u32::try_from(pid).unwrap_or(0),
                name: process_name(pid),
            });
        }
    }
    held.sort_by_key(|holder| holder.pid);
    if held.is_empty() {
        FolderUse::Free
    } else {
        FolderUse::Held(held)
    }
}

fn process_holds(pid: c_int, folder: &Path) -> bool {
    if cwd_of(pid).is_some_and(|cwd| cwd.starts_with(folder)) {
        return true;
    }
    open_files_of(pid)
        .into_iter()
        .any(|path| path.starts_with(folder))
}

fn path_from(buffer: &[u8], offset: usize) -> Option<PathBuf> {
    let raw = buffer.get(offset..offset + PATH_BYTES)?;
    let length = raw.iter().position(|byte| *byte == 0).unwrap_or(raw.len());
    let text = raw.get(..length).filter(|text| !text.is_empty())?;
    Some(PathBuf::from(std::ffi::OsStr::from_bytes(text)))
}

/// The file a process runs, as the kernel knows it. sysinfo reads the path from the process's own
/// memory, which the process can rewrite.
#[allow(unsafe_code)]
pub fn program_path(pid: u32) -> Option<PathBuf> {
    let id = c_int::try_from(pid).ok()?;
    let mut buffer: Vec<u8> = vec![0; usize::try_from(libc::PROC_PIDPATHINFO_MAXSIZE).ok()?];
    let size = u32::try_from(buffer.len()).ok()?;
    // SAFETY: `buffer` is `size` writable bytes that outlive the call; the
    // kernel writes at most `size` bytes and returns the length of the path.
    let got = unsafe { libc::proc_pidpath(id, buffer.as_mut_ptr().cast::<c_void>(), size) };
    let length = usize::try_from(got).ok().filter(|&written| written > 0)?;
    buffer.truncate(length);
    Some(PathBuf::from(std::ffi::OsString::from_vec(buffer)))
}

/// The parent of one process, also of another account's, whose full record
/// cannot be read (`login` between a terminal and its shell).
pub fn parent_pid(pid: u32) -> Option<u32> {
    let buffer = short_info(c_int::try_from(pid).ok()?, 0)?;
    let parent = number_at(&buffer, offset_of!(libc::proc_bsdshortinfo, pbsi_ppid))?;
    (parent > 0).then_some(parent)
}

/// Every process with what it has used; the names and command lines are left out.
pub fn process_figures() -> Option<HashMap<u32, ProcessFigures>> {
    let figures: HashMap<u32, ProcessFigures> = all_pids()
        .into_iter()
        .filter_map(|pid| Some((u32::try_from(pid).ok()?, figures_of(pid))))
        .collect();
    (!figures.is_empty()).then_some(figures)
}

fn figures_of(pid: c_int) -> ProcessFigures {
    let mut buffer = [u8::MIN; size_of::<libc::proc_taskallinfo>()];
    if pid_info(pid, libc::PROC_PIDTASKALLINFO, &mut buffer).is_none_or(|got| got < buffer.len()) {
        return identity_of(pid).unwrap_or_default();
    }
    let ticks = |at| wide_at(&buffer, at).unwrap_or_default();
    let used = ticks(offset_of!(libc::proc_taskallinfo, ptinfo.pti_total_user)).saturating_add(
        ticks(offset_of!(libc::proc_taskallinfo, ptinfo.pti_total_system)),
    );
    let (read, written) = disk_use(pid).unwrap_or_default();
    ProcessFigures {
        cpu_millis: millis(used),
        resident: ticks(offset_of!(libc::proc_taskallinfo, ptinfo.pti_resident_size)),
        read,
        written,
        ..identity_in(&buffer).unwrap_or_default()
    }
}

/// Of a process of another account the system tells only its short name.
fn identity_of(pid: c_int) -> Option<ProcessFigures> {
    let buffer = short_info(pid, 0)?;
    Some(ProcessFigures {
        short_name: short_name_at(&buffer, offset_of!(libc::proc_bsdshortinfo, pbsi_comm))?,
        ..ProcessFigures::default()
    })
}

fn short_name_at(buffer: &[u8], at: usize) -> Option<[u8; libc::MAXCOMLEN]> {
    buffer.get(at..at + libc::MAXCOMLEN)?.try_into().ok()
}

/// `proc_bsdinfo` is also the first part of `proc_taskallinfo`.
fn identity_in(buffer: &[u8]) -> Option<ProcessFigures> {
    let parent = number_at(buffer, offset_of!(libc::proc_bsdinfo, pbi_ppid))?;
    Some(ProcessFigures {
        start_time: wide_at(buffer, offset_of!(libc::proc_bsdinfo, pbi_start_tvsec))?,
        short_name: short_name_at(buffer, offset_of!(libc::proc_bsdinfo, pbi_comm))?,
        parent: (parent > 0).then_some(parent),
        ..ProcessFigures::default()
    })
}

/// Bytes read from and written to drives.
#[allow(unsafe_code)]
fn disk_use(pid: c_int) -> Option<(u64, u64)> {
    let mut usage = std::mem::MaybeUninit::<libc::rusage_info_v2>::zeroed();
    // SAFETY: `usage` is a writable `rusage_info_v2`, the struct this flavor
    // fills, and outlives the call.
    let failed =
        unsafe { libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V2, usage.as_mut_ptr().cast()) };
    if failed != 0 {
        return None;
    }
    // SAFETY: plain integers, zeroed before and filled by the successful call.
    let filled = unsafe { usage.assume_init() };
    Some((filled.ri_diskio_bytesread, filled.ri_diskio_byteswritten))
}

/// CPU times are counted in ticks of the machine: 125/3 ns each on Apple silicon.
fn millis(ticks: u64) -> u64 {
    static NANOS_PER_TICK: OnceLock<(u32, u32)> = OnceLock::new();
    let &(numer, denom) = NANOS_PER_TICK.get_or_init(timebase);
    let nanos = (u128::from(ticks) * u128::from(numer)).div_euclid(u128::from(denom.max(1)));
    u64::try_from(nanos.div_euclid(1_000_000)).unwrap_or(u64::MAX)
}

#[allow(unsafe_code, deprecated)]
fn timebase() -> (u32, u32) {
    let mut info = libc::mach_timebase_info { numer: 1, denom: 1 };
    // SAFETY: `info` is a writable struct of the asked kind that outlives the call.
    let _status = unsafe { libc::mach_timebase_info(&raw mut info) };
    (info.numer, info.denom)
}

/// The processes outside `known` that have ended and wait for their parent to
/// collect them. The full record of such a process cannot be read any more.
pub fn unreaped(known: &HashSet<u32>) -> Vec<Unreaped> {
    all_pids()
        .into_iter()
        .filter_map(|listed| {
            let pid = u32::try_from(listed)
                .ok()
                .filter(|pid| !known.contains(pid))?;
            // With 1 the kernel also answers for a process that has ended.
            let buffer = short_info(listed, 1)?;
            let status = number_at(&buffer, offset_of!(libc::proc_bsdshortinfo, pbsi_status))?;
            if status != libc::SZOMB {
                return None;
            }
            let start = offset_of!(libc::proc_bsdshortinfo, pbsi_comm);
            let name: Vec<u8> = buffer
                .iter()
                .skip(start)
                .take(libc::MAXCOMLEN)
                .copied()
                .take_while(|&byte| byte != 0)
                .collect();
            Some(Unreaped {
                pid,
                parent: number_at(&buffer, offset_of!(libc::proc_bsdshortinfo, pbsi_ppid))?,
                name: String::from_utf8_lossy(&name).into_owned(),
            })
        })
        .collect()
}

type ShortInfo = [u8; size_of::<libc::proc_bsdshortinfo>()];

fn short_info(pid: c_int, arg: u64) -> Option<ShortInfo> {
    let mut buffer = [u8::MIN; size_of::<libc::proc_bsdshortinfo>()];
    let got = pid_info_with(pid, libc::PROC_PIDT_SHORTBSDINFO, arg, &mut buffer)?;
    (got >= buffer.len()).then_some(buffer)
}

fn number_at(buffer: &[u8], at: usize) -> Option<u32> {
    let number = lowest_first(buffer.get(at..at + size_of::<u32>())?);
    u32::try_from(number).ok()
}

fn wide_at(buffer: &[u8], at: usize) -> Option<u64> {
    Some(lowest_first(buffer.get(at..at + size_of::<u64>())?))
}

/// Every Mac stores the lowest byte first.
fn lowest_first(raw: &[u8]) -> u64 {
    raw.iter()
        .rev()
        .fold(0, |number, &byte| (number << 8) | u64::from(byte))
}

fn all_pids() -> Vec<c_int> {
    let wanted = list_all_pids(None);
    if wanted <= 0 {
        return Vec::new();
    }
    // Both calls answer with a number of processes, not of bytes. Room for
    // those that start in between.
    let capacity = usize::try_from(wanted).unwrap_or(0) + 64;
    let mut pids: Vec<c_int> = vec![0; capacity];
    let count = usize::try_from(list_all_pids(Some(&mut pids))).unwrap_or(0);
    pids.truncate(count);
    pids.retain(|pid| *pid > 0);
    pids
}

#[allow(unsafe_code)]
fn list_all_pids(into: Option<&mut [c_int]>) -> c_int {
    let (pointer, size) = match into {
        Some(buffer) => (
            buffer.as_mut_ptr().cast::<c_void>(),
            c_int::try_from(size_of_val(buffer)).unwrap_or(c_int::MAX),
        ),
        None => (std::ptr::null_mut(), 0),
    };
    // SAFETY: `pointer` is null with size 0 (the call then only reports the
    // size it needs) or points to `size` writable bytes of `buffer`, which
    // outlives the call.
    unsafe { libc::proc_listallpids(pointer, size) }
}

fn cwd_of(pid: c_int) -> Option<PathBuf> {
    let mut buffer: Vec<u8> = vec![0; CWD_INFO_SIZE];
    let got = pid_info(pid, libc::PROC_PIDVNODEPATHINFO, &mut buffer)?;
    (got >= CWD_PATH_OFFSET + PATH_BYTES)
        .then(|| path_from(&buffer, CWD_PATH_OFFSET))
        .flatten()
}

fn open_files_of(pid: c_int) -> Vec<PathBuf> {
    let Some(wanted) = descriptor_list_size(pid) else {
        return Vec::new();
    };
    let capacity = wanted.div_euclid(size_of::<libc::proc_fdinfo>()) + 8;
    let mut descriptors = vec![
        libc::proc_fdinfo {
            proc_fd: 0,
            proc_fdtype: 0,
        };
        capacity
    ];
    let Some(bytes) = list_descriptors(pid, &mut descriptors) else {
        return Vec::new();
    };
    descriptors.truncate(bytes.div_euclid(size_of::<libc::proc_fdinfo>()));
    let mut paths = Vec::new();
    for descriptor in descriptors {
        if descriptor.proc_fdtype != u32::try_from(libc::PROX_FDTYPE_VNODE).unwrap_or(u32::MAX) {
            continue;
        }
        let mut buffer: Vec<u8> = vec![0; FD_INFO_SIZE];
        let Some(got) = fd_info(pid, descriptor.proc_fd, &mut buffer) else {
            continue;
        };
        if got >= FD_PATH_OFFSET + PATH_BYTES {
            paths.extend(path_from(&buffer, FD_PATH_OFFSET));
        }
    }
    paths
}

fn pid_info(pid: c_int, flavor: c_int, buffer: &mut [u8]) -> Option<usize> {
    pid_info_with(pid, flavor, 0, buffer)
}

#[allow(unsafe_code)]
fn pid_info_with(pid: c_int, flavor: c_int, arg: u64, buffer: &mut [u8]) -> Option<usize> {
    let size = c_int::try_from(buffer.len()).ok()?;
    // SAFETY: `buffer` is `size` writable bytes that outlive the call; the
    // kernel writes at most `size` bytes and reports failure as a value <= 0.
    let got =
        unsafe { libc::proc_pidinfo(pid, flavor, arg, buffer.as_mut_ptr().cast::<c_void>(), size) };
    usize::try_from(got).ok().filter(|&written| written > 0)
}

#[allow(unsafe_code)]
fn descriptor_list_size(pid: c_int) -> Option<usize> {
    // SAFETY: a null buffer with size 0 only asks for the size the list needs.
    let got = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDLISTFDS, 0, std::ptr::null_mut(), 0) };
    usize::try_from(got).ok().filter(|&written| written > 0)
}

#[allow(unsafe_code)]
fn list_descriptors(pid: c_int, descriptors: &mut [libc::proc_fdinfo]) -> Option<usize> {
    let size = c_int::try_from(size_of_val(descriptors)).ok()?;
    // SAFETY: `descriptors` is `size` writable bytes of plain integers that
    // outlive the call; the kernel writes whole entries, at most `size` bytes.
    let got = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDLISTFDS,
            0,
            descriptors.as_mut_ptr().cast::<c_void>(),
            size,
        )
    };
    usize::try_from(got).ok().filter(|&written| written > 0)
}

#[allow(unsafe_code)]
fn fd_info(pid: c_int, descriptor: c_int, buffer: &mut [u8]) -> Option<usize> {
    let size = c_int::try_from(buffer.len()).ok()?;
    // SAFETY: `buffer` is `size` writable bytes that outlive the call; the
    // kernel writes at most `size` bytes and reports failure as a value <= 0.
    let got = unsafe {
        libc::proc_pidfdinfo(
            pid,
            descriptor,
            PROC_PIDFDVNODEPATHINFO,
            buffer.as_mut_ptr().cast::<c_void>(),
            size,
        )
    };
    usize::try_from(got).ok().filter(|&written| written > 0)
}

#[allow(unsafe_code)]
fn process_name(pid: c_int) -> String {
    let mut buffer: Vec<u8> = vec![0; 256];
    let size = u32::try_from(buffer.len()).unwrap_or(0);
    // SAFETY: `buffer` is `size` writable bytes that outlive the call; the
    // kernel NUL-terminates inside them.
    let got = unsafe { libc::proc_name(pid, buffer.as_mut_ptr().cast::<c_void>(), size) };
    let length = usize::try_from(got).unwrap_or(0).min(buffer.len());
    buffer.truncate(length);
    String::from_utf8_lossy(&buffer).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_process_list_is_not_a_free_folder() {
        assert_eq!(
            folder_use_among(Path::new("/tmp"), &[]),
            FolderUse::Unknown(UnknownWhy::Failed("no process list".to_owned()))
        );
    }

    #[test]
    fn the_own_figures_are_those_sysinfo_reads() {
        use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

        let own = std::process::id();
        let before = process_figures().unwrap()[&own];
        let mut system = System::new().unwrap();
        system.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[Pid::from_u32(own)]),
            true,
            ProcessRefreshKind::nothing().with_cpu().with_memory(),
        );
        let after = process_figures().unwrap()[&own];
        let told = system.process(Pid::from_u32(own)).unwrap();
        assert_eq!(before.start_time, told.start_time());
        assert_eq!(before.parent, told.parent().map(Pid::as_u32));
        let used = told.accumulated_cpu_time();
        assert!((before.cpu_millis..=after.cpu_millis).contains(&used));
        assert!(before.resident > 0);
    }
}

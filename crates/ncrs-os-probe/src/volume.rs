use std::io;
use std::path::Path;

use crate::VolumeSpace;

/// Space of the volume `path` lives on. Stats only that path, never the mount list.
pub fn volume_space(path: &Path) -> io::Result<VolumeSpace> {
    platform_volume_space(path)
}

#[cfg(unix)]
fn platform_volume_space(path: &Path) -> io::Result<VolumeSpace> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt as _;

    let c_path = CString::new(path.as_os_str().as_bytes())
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidInput, err))?;
    let stat = statvfs_of(&c_path)?;
    let unit = stat.f_frsize as u64;
    Ok(VolumeSpace {
        total: (stat.f_blocks as u64).saturating_mul(unit),
        available: (stat.f_bavail as u64).saturating_mul(unit),
    })
}

#[cfg(unix)]
#[allow(unsafe_code)]
fn statvfs_of(path: &std::ffi::CStr) -> io::Result<libc::statvfs> {
    let mut stat = std::mem::MaybeUninit::<libc::statvfs>::zeroed();
    // SAFETY: `path` is NUL-terminated and `stat` points to writable memory
    // for one `statvfs`, both alive for the call.
    let status = unsafe { libc::statvfs(path.as_ptr(), stat.as_mut_ptr()) };
    if status != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the call returned 0, so it filled the whole struct (which was
    // zeroed to begin with, a valid value for these integer fields).
    Ok(unsafe { stat.assume_init() })
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn platform_volume_space(path: &Path) -> io::Result<VolumeSpace> {
    use std::os::windows::ffi::OsStrExt as _;

    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut available: u64 = 0;
    let mut total: u64 = 0;
    // SAFETY: `wide` is NUL-terminated and alive for the call; the two out
    // pointers point to live `u64`s and the third (total free) may be null.
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut available,
            &mut total,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(VolumeSpace { total, available })
}

/// The largest file the volume of `path` takes, when its file system sets a
/// limit people run into: FAT32, the usual one on USB sticks, ends at 4 GiB
/// less one byte. `None` without such a limit or when the volume cannot be asked.
pub fn largest_file(path: &Path) -> Option<u64> {
    const FAT32_LARGEST_FILE: u64 = 0xFFFF_FFFF;
    is_fat(path).then_some(FAT32_LARGEST_FILE)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[allow(unsafe_code)]
fn statfs_of(path: &Path) -> Option<libc::statfs> {
    use std::os::unix::ffi::OsStrExt as _;

    let c_path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut stat = std::mem::MaybeUninit::<libc::statfs>::zeroed();
    // SAFETY: `c_path` is NUL-terminated and `stat` points to writable memory
    // for one `statfs`, both alive for the call.
    let status = unsafe { libc::statfs(c_path.as_ptr(), stat.as_mut_ptr()) };
    // SAFETY: on 0 the call filled the whole struct (which was zeroed to begin
    // with, a valid value for its integer fields).
    (status == 0).then(|| unsafe { stat.assume_init() })
}

#[cfg(target_os = "linux")]
fn is_fat(path: &Path) -> bool {
    statfs_of(path).is_some_and(|stat| stat.f_type == libc::MSDOS_SUPER_MAGIC)
}

#[cfg(target_os = "macos")]
fn is_fat(path: &Path) -> bool {
    statfs_of(path).is_some_and(|stat| {
        stat.f_fstypename
            .iter()
            .take_while(|&&letter| letter != 0)
            .map(|&letter| letter as u8)
            .eq(*b"msdos")
    })
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn is_fat(path: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt as _;

    use windows_sys::Win32::Storage::FileSystem::{GetVolumeInformationW, GetVolumePathNameW};

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    // As long as the path itself, or the three letters of a drive root.
    let mut root: Vec<u16> = vec![0; wide.len().max(4) + 1];
    // SAFETY: `wide` is NUL-terminated; `root` is writable for the length given.
    let found = unsafe { GetVolumePathNameW(wide.as_ptr(), root.as_mut_ptr(), root.len() as u32) };
    if found == 0 {
        return false;
    }
    let mut name: [u16; 32] = [0; 32];
    // SAFETY: `root` was filled with a NUL-terminated path; every out pointer
    // that is not wanted may be null, `name` is writable for the length given.
    let asked = unsafe {
        GetVolumeInformationW(
            root.as_ptr(),
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            name.as_mut_ptr(),
            name.len() as u32,
        )
    };
    asked != 0 && name.into_iter().take(3).eq("FAT".encode_utf16())
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn is_fat(_path: &Path) -> bool {
    false
}

#[cfg(not(any(unix, windows)))]
fn platform_volume_space(_path: &Path) -> io::Result<VolumeSpace> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "no volume space on this platform",
    ))
}

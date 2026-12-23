//! How long a drive has been at work, which tells a slow drive from one that
//! is waiting for the other side of a copy.

use std::time::Duration;

/// Time the drive has spent on read and on write requests since it was mounted.
/// Requests run side by side and each counts in full, so both can grow faster
/// than the clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DriveTime {
    pub reading: Duration,
    pub writing: Duration,
}

/// `device` is the device node, like `/dev/disk3s5`. `None` where the system
/// does not tell.
pub fn drive_time(device: &str) -> Option<DriveTime> {
    platform::drive_time(device)
}

#[cfg(target_os = "macos")]
mod platform {
    use std::ffi::{CStr, CString};
    use std::time::Duration;

    use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained, CFString, CFType};
    use objc2_io_kit::{
        io_object_t, io_registry_entry_t, kIOServicePlane, IOBSDNameMatching, IOIteratorNext,
        IOObjectConformsTo, IOObjectRelease, IORegistryEntryCreateCFProperty,
        IORegistryEntryGetParentEntry, IOServiceGetMatchingServices,
    };

    use super::DriveTime;

    /// The default port of IOKit.
    const MAIN_PORT: libc::mach_port_t = 0;

    /// An object of the registry, released when dropped.
    struct Held(io_object_t);

    impl Held {
        /// Zero stands for no object.
        fn new(object: io_object_t) -> Option<Self> {
            (object != 0).then_some(Self(object))
        }
    }

    impl Drop for Held {
        fn drop(&mut self) {
            let _status = IOObjectRelease(self.0);
        }
    }

    pub fn drive_time(device: &str) -> Option<DriveTime> {
        let name = CString::new(device.strip_prefix("/dev/")?).ok()?;
        let services = services_named(&name)?;
        while let Some(service) = Held::new(IOIteratorNext(services.0)) {
            let mut entry = service;
            while let Some(parent) = parent_of(&entry) {
                if let Some(times) = times_of_driver(&parent) {
                    return Some(times);
                }
                entry = parent;
            }
        }
        None
    }

    #[allow(unsafe_code)]
    fn services_named(name: &CStr) -> Option<Held> {
        // SAFETY: `name` is a nul terminated string that outlives the call.
        let matching = unsafe { IOBSDNameMatching(MAIN_PORT, 0, name.as_ptr()) }?;
        let dictionary = CFRetained::<CFDictionary>::from(&matching);
        let mut iterator: io_object_t = 0;
        // SAFETY: `dictionary` is a matching dictionary made for this call and
        // `iterator` is writable.
        let status =
            unsafe { IOServiceGetMatchingServices(MAIN_PORT, Some(dictionary), &raw mut iterator) };
        // Some systems report success and hand out no iterator.
        if status == libc::KERN_SUCCESS {
            Held::new(iterator)
        } else {
            None
        }
    }

    #[allow(unsafe_code)]
    fn parent_of(entry: &Held) -> Option<Held> {
        let mut parent: io_registry_entry_t = 0;
        // SAFETY: `entry` is a live registry object, the plane name is nul
        // terminated and only read, and `parent` is writable.
        let status = unsafe {
            IORegistryEntryGetParentEntry(
                entry.0,
                kIOServicePlane.as_ptr().cast_mut().cast(),
                &raw mut parent,
            )
        };
        if status == libc::KERN_SUCCESS {
            Held::new(parent)
        } else {
            None
        }
    }

    #[allow(unsafe_code)]
    fn times_of_driver(entry: &Held) -> Option<DriveTime> {
        // SAFETY: `entry` is a live registry object; the class name is nul
        // terminated and only read.
        let is_driver = unsafe {
            IOObjectConformsTo(entry.0, c"IOBlockStorageDriver".as_ptr().cast_mut().cast())
        };
        if !is_driver {
            return None;
        }
        let key = CFString::from_static_str("Statistics");
        // SAFETY: `entry` is a live registry object; the default allocator is meant.
        let property = unsafe { IORegistryEntryCreateCFProperty(entry.0, Some(&key), None, 0) }?;
        let statistics = property.downcast::<CFDictionary>().ok()?;
        // SAFETY: the properties of the registry have strings for keys and
        // CF objects for values.
        let typed = unsafe { statistics.cast_unchecked::<CFString, CFType>() };
        let nanoseconds = |name: &'static str| {
            let value = typed.get(&CFString::from_static_str(name))?;
            let number = value.downcast::<CFNumber>().ok()?;
            u64::try_from(number.as_i64()?).ok()
        };
        Some(DriveTime {
            reading: Duration::from_nanos(nanoseconds("Total Time (Read)")?),
            writing: Duration::from_nanos(nanoseconds("Total Time (Write)")?),
        })
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use std::fs;

    use super::{times_in, DriveTime};

    pub fn drive_time(device: &str) -> Option<DriveTime> {
        // `/dev/mapper/x` is a link to the name the statistics go by.
        let node = fs::canonicalize(device).ok()?;
        let name = node.file_name()?.to_str()?;
        times_in(&fs::read_to_string("/proc/diskstats").ok()?, name)
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
mod platform {
    use super::DriveTime;

    pub fn drive_time(_device: &str) -> Option<DriveTime> {
        None
    }
}

/// The line of `name` in `/proc/diskstats`: the milliseconds spent reading are
/// the seventh column, those spent writing the eleventh.
#[cfg(any(target_os = "linux", test))]
fn times_in(diskstats: &str, name: &str) -> Option<DriveTime> {
    let mut columns = diskstats
        .lines()
        .map(str::split_whitespace)
        .find(|line| line.clone().nth(2) == Some(name))?;
    let mut milliseconds = |skipped| {
        columns
            .nth(skipped)?
            .parse()
            .ok()
            .map(Duration::from_millis)
    };
    Some(DriveTime {
        reading: milliseconds(6)?,
        writing: milliseconds(3)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_of_a_drive_gives_its_times() {
        let stats = "   8       0 sda 10 2 30 400 50 6 70 800 0 90 100\n\
                     \x20  8       1 sda1 1 0 3 41 5 0 7 81 0 9 10\n";
        assert_eq!(
            times_in(stats, "sda1"),
            Some(DriveTime {
                reading: Duration::from_millis(41),
                writing: Duration::from_millis(81),
            })
        );
        assert_eq!(times_in(stats, "sdb"), None);
        assert_eq!(times_in("8 0 sda 10 2", "sda"), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_drive_of_the_root_folder_tells_its_times() {
        use std::os::unix::fs::MetadataExt as _;

        let root = std::fs::metadata("/").unwrap().dev();
        let device = std::fs::read_dir("/dev")
            .unwrap()
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().starts_with("disk"))
            .find(|entry| entry.metadata().is_ok_and(|node| node.rdev() == root))
            .expect("the root folder lies on a disk")
            .path()
            .display()
            .to_string();
        let first = drive_time(&device).expect("the times of the drive");
        let second = drive_time(&device).expect("the times of the drive");
        assert!(second.reading >= first.reading && second.writing >= first.writing);
    }
}

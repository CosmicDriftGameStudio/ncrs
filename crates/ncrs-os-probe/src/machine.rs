//! Two questions about the machine that the monitor asks: which kinds of cores
//! it has, and how tight memory is. These also answer in the App Sandbox, so
//! they do not go through `platform`.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoreKinds {
    pub efficient: usize,
    pub fast: usize,
    /// The efficient ones come first in the system's order.
    pub efficient_first: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pressure {
    pub percent: f32,
    pub raised: bool,
}

/// Where the system gives no own verdict, memory counts as tight from here on.
#[cfg(any(not(target_os = "macos"), test))]
const RAISED_PERCENT: f32 = 90.0;

/// `None` where there is only one kind of core, or the order is not known.
pub fn core_kinds() -> Option<CoreKinds> {
    system::core_kinds()
}

pub fn memory_pressure(total: u64, available: u64) -> Pressure {
    system::memory_pressure(total, available)
}

fn percent_used(total: u64, available: u64) -> f32 {
    if total == 0 {
        0.0
    } else {
        (total.saturating_sub(available) as f64 * 100.0 / total as f64) as f32
    }
}

/// The share of the last ten seconds in which some task waited for memory,
/// from `/proc/pressure/memory`.
#[cfg(any(target_os = "linux", test))]
fn parse_pressure_stall(text: &str) -> Option<f32> {
    text.lines()
        .find_map(|line| line.strip_prefix("some "))?
        .split_whitespace()
        .find_map(|field| field.strip_prefix("avg10="))?
        .parse()
        .ok()
}

#[cfg(any(not(target_os = "macos"), test))]
fn pressure_from(total: u64, available: u64, stalled: Option<f32>) -> Pressure {
    let percent = percent_used(total, available);
    let raised = stalled.map_or(percent >= RAISED_PERCENT, |share| share >= 10.0);
    Pressure { percent, raised }
}

/// A CPU list such as `0-7,16`, as one range; `None` if it has a gap.
#[cfg(any(target_os = "linux", test))]
fn parse_cpu_range(text: &str) -> Option<(usize, usize)> {
    let mut range: Option<(usize, usize)> = None;
    for part in text.trim().split(',') {
        let (from, to) = part.split_once('-').unwrap_or((part, part));
        let (low, high): (usize, usize) = (from.parse().ok()?, to.parse().ok()?);
        range = match range {
            None => Some((low, high)),
            Some((start, end)) if end + 1 == low => Some((start, high)),
            Some(_) => return None,
        };
    }
    range.filter(|(from, to)| from <= to)
}

#[cfg(any(target_os = "linux", test))]
fn kinds_from_lists(efficient: &str, fast: &str) -> Option<CoreKinds> {
    let small = parse_cpu_range(efficient)?;
    let big = parse_cpu_range(fast)?;
    Some(CoreKinds {
        efficient: small.1 - small.0 + 1,
        fast: big.1 - big.0 + 1,
        efficient_first: small.0 < big.0,
    })
}

/// From the `cpu_capacity` of every core in the system's order: two values,
/// each in one block.
#[cfg(any(target_os = "linux", test))]
fn kinds_from_capacities(capacities: &[u32]) -> Option<CoreKinds> {
    let low = *capacities.iter().min()?;
    let high = *capacities.iter().max()?;
    let changes = capacities
        .windows(2)
        .filter(|pair| pair.first() != pair.last())
        .count();
    let two_values = capacities.iter().all(|&one| one == low || one == high);
    if low == high || changes != 1 || !two_values {
        return None;
    }
    let efficient = capacities.iter().filter(|&&one| one == low).count();
    Some(CoreKinds {
        efficient,
        fast: capacities.len() - efficient,
        efficient_first: capacities.first() == Some(&low),
    })
}

#[cfg(target_os = "macos")]
mod system {
    use std::ffi::{c_void, CStr};

    use super::{percent_used, CoreKinds, Pressure};

    /// The bytes written into `buffer`.
    #[allow(unsafe_code)]
    fn sysctl(name: &CStr, buffer: &mut [u8]) -> Option<usize> {
        let mut length = buffer.len();
        // SAFETY: the name is NUL-terminated, `length` says how many bytes
        // `buffer` holds, and nothing is written to the system.
        let status = unsafe {
            libc::sysctlbyname(
                name.as_ptr(),
                buffer.as_mut_ptr().cast::<c_void>(),
                &raw mut length,
                std::ptr::null_mut(),
                0,
            )
        };
        (status == 0 && length <= buffer.len()).then_some(length)
    }

    fn number(name: &CStr) -> Option<usize> {
        let mut bytes = [0; 4];
        if sysctl(name, &mut bytes)? != bytes.len() {
            return None;
        }
        // Little-endian, as every Mac is; none of the values is ever negative.
        Some(
            bytes
                .iter()
                .rev()
                .fold(0, |value, byte| (value << 8) | usize::from(*byte)),
        )
    }

    pub fn core_kinds() -> Option<CoreKinds> {
        if number(c"hw.nperflevels")? != 2 {
            return None;
        }
        let mut brand = [0; 128];
        let length = sysctl(c"machdep.cpu.brand_string", &mut brand)?;
        // An Ultra is two chips, so the two kinds lie interleaved.
        if String::from_utf8_lossy(brand.get(..length)?).contains("Ultra") {
            return None;
        }
        Some(CoreKinds {
            efficient: number(c"hw.perflevel1.logicalcpu")?,
            fast: number(c"hw.perflevel0.logicalcpu")?,
            efficient_first: true,
        })
    }

    pub fn memory_pressure(total: u64, available: u64) -> Pressure {
        let free = number(c"kern.memorystatus_level").filter(|&level| level <= 100);
        let percent = free.map_or_else(
            || percent_used(total, available),
            |level| (100 - level) as f32,
        );
        // 1 normal, 2 warning, 4 critical.
        let raised = number(c"kern.memorystatus_vm_pressure_level").is_some_and(|level| level >= 2);
        Pressure { percent, raised }
    }
}

#[cfg(target_os = "linux")]
mod system {
    use std::fs;

    use super::{
        kinds_from_capacities, kinds_from_lists, parse_pressure_stall, pressure_from, CoreKinds,
        Pressure,
    };

    pub fn core_kinds() -> Option<CoreKinds> {
        // Intel hybrids name the two kinds; their capacities differ even
        // between fast cores, so the lists come first.
        if let (Ok(efficient), Ok(fast)) = (
            fs::read_to_string("/sys/devices/cpu_atom/cpus"),
            fs::read_to_string("/sys/devices/cpu_core/cpus"),
        ) {
            return kinds_from_lists(&efficient, &fast);
        }
        let capacities: Vec<u32> = (0..)
            .map_while(|core| {
                fs::read_to_string(format!("/sys/devices/system/cpu/cpu{core}/cpu_capacity")).ok()
            })
            .map_while(|text| text.trim().parse().ok())
            .collect();
        kinds_from_capacities(&capacities)
    }

    pub fn memory_pressure(total: u64, available: u64) -> Pressure {
        let stalled = fs::read_to_string("/proc/pressure/memory")
            .ok()
            .and_then(|text| parse_pressure_stall(&text));
        pressure_from(total, available, stalled)
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
mod system {
    use super::{pressure_from, CoreKinds, Pressure};

    pub fn core_kinds() -> Option<CoreKinds> {
        None
    }

    pub fn memory_pressure(total: u64, available: u64) -> Pressure {
        pressure_from(total, available, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stall_share_is_the_ten_second_average_of_some() {
        let text = "some avg10=12.50 avg60=1.00 avg300=0.00 total=1\n\
                    full avg10=99.00 avg60=0.00 avg300=0.00 total=1\n";
        assert_eq!(parse_pressure_stall(text), Some(12.5));
        assert_eq!(parse_pressure_stall("garbage"), None);
    }

    #[test]
    fn pressure_is_the_share_in_use_and_raised_by_stalls_or_fullness() {
        let calm = pressure_from(100, 25, None);
        assert_eq!((calm.percent, calm.raised), (75.0, false));
        assert!(pressure_from(100, 10, None).raised);
        assert!(pressure_from(100, 90, Some(10.0)).raised);
        assert!(!pressure_from(100, 1, Some(0.0)).raised);
        assert_eq!(percent_used(0, 0), 0.0);
    }

    #[test]
    fn capacities_give_kinds_only_in_two_blocks() {
        assert_eq!(
            kinds_from_capacities(&[512, 512, 1024, 1024, 1024]),
            Some(CoreKinds {
                efficient: 2,
                fast: 3,
                efficient_first: true
            })
        );
        assert_eq!(kinds_from_capacities(&[1024, 512, 1024]), None);
        assert_eq!(kinds_from_capacities(&[1024, 1024]), None);
        assert_eq!(kinds_from_capacities(&[256, 512, 1024]), None);
    }

    #[test]
    fn cpu_lists_give_kinds_only_without_gaps() {
        assert_eq!(
            kinds_from_lists("16-23\n", "0-15\n"),
            Some(CoreKinds {
                efficient: 8,
                fast: 16,
                efficient_first: false
            })
        );
        assert_eq!(parse_cpu_range("0-3,4,5-7"), Some((0, 7)));
        assert_eq!(parse_cpu_range("0-3,8-11"), None);
    }
}

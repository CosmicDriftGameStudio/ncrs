//! Whether something is being copied from one drive to another, and which of
//! the two holds it up. Nothing is claimed that the measurements do not clearly show.

use std::collections::{BTreeMap, VecDeque};

use crate::drives::disk_of;
use crate::snapshot::DriveRow;

/// Measurements a copy has to last through.
pub const ROUNDS: usize = 5;

/// Bytes written per second from which it is a copy and not the system's own work.
const AT_LEAST: f64 = 5_000_000.0;
/// The same while this app copies itself, so a copy is known to run.
const AT_LEAST_OWN: f64 = 500_000.0;
/// What is read, against what is written, for the two to be one copy.
const READ_FROM: f64 = 0.7;
const READ_TO: f64 = 3.0;
/// What is read, against what is written, up to which nobody else reads much.
const READ_ALONE_TO: f64 = 1.3;
/// Share of the time a drive has to be busy in every measurement to be what
/// holds a copy up.
const BRAKES_FROM: f64 = 0.8;
/// And how many times the other side's share it has to be.
const BRAKES_TIMES: f64 = 2.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopySeen {
    pub from: String,
    pub to: String,
    pub per_second: u64,
    pub brake: Option<Brake>,
    /// The drive that brakes sits on a cable.
    pub brake_is_external: bool,
    /// The program that does the copying, where one can be named.
    pub program: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Brake {
    From,
    To,
}

/// One physical disk in one measurement; its volumes share the figures.
#[derive(Debug, Default)]
struct Disk {
    /// The volume it is called after, and whether that is the root folder's.
    name: Option<(String, bool)>,
    read: u64,
    written: u64,
    reading: Option<f32>,
    writing: Option<f32>,
    removable: bool,
}

fn disks(rows: &[DriveRow]) -> BTreeMap<String, Disk> {
    let mut disks: BTreeMap<String, Disk> = BTreeMap::new();
    for row in rows {
        let key = disk_of(&row.device).map_or_else(|| row.mount.display().to_string(), Into::into);
        let disk = disks.entry(key).or_default();
        let is_root = row.mount.as_os_str() == "/";
        if !row.is_system_volume && (disk.name.is_none() || is_root) {
            disk.name = Some((row.name.clone(), is_root));
        }
        disk.read = disk.read.max(row.read_per_second.unwrap_or_default());
        disk.written = disk.written.max(row.written_per_second.unwrap_or_default());
        disk.removable |= row.removable;
        if let Some(busy) = row.busy {
            disk.reading = Some(busy.reading);
            disk.writing = Some(busy.writing);
        }
    }
    disks
}

/// `rounds` are the last measurements, the latest last; `own_copy` while this
/// app copies.
pub fn copy_seen(rounds: &VecDeque<Vec<DriveRow>>, own_copy: bool) -> Option<CopySeen> {
    if rounds.len() < ROUNDS {
        return None;
    }
    let seen: Vec<BTreeMap<String, Disk>> = rounds
        .iter()
        .skip(rounds.len() - ROUNDS)
        .map(|rows| disks(rows))
        .collect();
    let latest = seen.last()?;
    // One burst of another program must not hide the copy.
    let usual = |key: &str, figure: fn(&Disk) -> u64| {
        let rates = seen
            .iter()
            .map(|round| round.get(key).map(figure).unwrap_or_default());
        median(rates.map(|rate| rate as f64))
    };
    let named = || {
        latest
            .iter()
            .filter_map(|(key, disk)| Some((key.as_str(), disk.name.as_ref()?.0.as_str())))
    };
    let written = |disk: &Disk| disk.written;
    let read = |disk: &Disk| disk.read;
    let (to, to_name) =
        named().max_by(|a, b| usual(a.0, written).total_cmp(&usual(b.0, written)))?;
    let (from, from_name) = named()
        .filter(|(key, _)| *key != to)
        .max_by(|a, b| usual(a.0, read).total_cmp(&usual(b.0, read)))?;
    let steady = seen.iter().all(|round| {
        round.get(to).is_some_and(|disk| disk.written > 0)
            && round.get(from).is_some_and(|disk| disk.read > 0)
    });
    let (written_usual, read_usual) = (usual(to, written), usual(from, read));
    let at_least = if own_copy { AT_LEAST_OWN } else { AT_LEAST };
    // Besides its own copy, something else may well read more.
    let matching = read_usual >= READ_FROM * written_usual
        && (own_copy || read_usual <= READ_TO * written_usual);
    if !steady || written_usual < at_least || !matching {
        return None;
    }
    let shares = |key: &str, figure: fn(&Disk) -> Option<f32>| -> Option<Vec<f64>> {
        seen.iter()
            // Parallel requests count each on their own, so a drive can seem
            // busy several times as long as the clock ran.
            .map(|round| Some(f64::from(round.get(key).and_then(figure)?.min(1.0))))
            .collect()
    };
    let brake = shares(to, |disk| disk.writing)
        .zip(shares(from, |disk| disk.reading))
        .and_then(|(writing, reading)| brake_of(&reading, &writing))
        // Others who read keep the source as busy as a slow one would be.
        .filter(|brake| *brake == Brake::To || read_usual <= READ_ALONE_TO * written_usual);
    let brake_is_external = brake.is_some_and(|side| {
        let key = match side {
            Brake::From => from,
            Brake::To => to,
        };
        latest.get(key).is_some_and(|disk| disk.removable)
    });
    Some(CopySeen {
        brake_is_external,
        program: None,
        from: from_name.to_owned(),
        to: to_name.to_owned(),
        per_second: written_usual as u64,
        brake,
    })
}

/// The middle one of an odd number of figures.
fn median(figures: impl Iterator<Item = f64>) -> f64 {
    let mut sorted: Vec<f64> = figures.collect();
    sorted.sort_by(f64::total_cmp);
    sorted.get(sorted.len() >> 1).copied().unwrap_or_default()
}

fn brake_of(reading: &[f64], writing: &[f64]) -> Option<Brake> {
    let clearly = |one: &[f64], other: &[f64]| {
        let least = one.iter().copied().fold(1.0, f64::min);
        least >= BRAKES_FROM && least >= BRAKES_TIMES * median(other.iter().copied())
    };
    if clearly(writing, reading) {
        Some(Brake::To)
    } else if clearly(reading, writing) {
        Some(Brake::From)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::DriveBusy;

    const MB: u64 = 1_000_000;

    fn row(device: &str, mount: &str, name: &str) -> DriveRow {
        DriveRow {
            name: name.to_owned(),
            mount: mount.into(),
            file_system: "apfs".to_owned(),
            total: 1,
            available: 1,
            read_per_second: Some(0),
            written_per_second: Some(0),
            is_system_volume: mount.starts_with("/System"),
            read_only: false,
            removable: false,
            device: device.to_owned(),
            busy: Some(DriveBusy::default()),
        }
    }

    /// The internal disk reads and the external one writes.
    fn round(read: u64, written: u64, reading: f32, writing: f32) -> Vec<DriveRow> {
        let mut system = row("/dev/disk3s1s1", "/", "Macintosh HD");
        system.read_per_second = Some(read);
        system.busy = Some(DriveBusy {
            reading,
            writing: 0.0,
        });
        let mut external = row("/dev/disk5s1", "/Volumes/T7 Fotos", "T7 Fotos");
        external.written_per_second = Some(written);
        external.busy = Some(DriveBusy {
            reading: 0.0,
            writing,
        });
        vec![system, external]
    }

    fn five(one: Vec<DriveRow>) -> VecDeque<Vec<DriveRow>> {
        std::iter::repeat_n(one, ROUNDS).collect()
    }

    fn brake(reading: f32, writing: f32) -> Option<Brake> {
        let rounds = five(round(90 * MB, 90 * MB, reading, writing));
        let seen = copy_seen(&rounds, false);
        assert!(seen.is_some(), "a copy");
        seen?.brake
    }

    #[test]
    fn a_slow_external_drive_brakes() {
        let rounds = five(round(95 * MB, 90 * MB, 0.1, 0.9));
        assert_eq!(
            copy_seen(&rounds, false),
            Some(CopySeen {
                from: "Macintosh HD".to_owned(),
                to: "T7 Fotos".to_owned(),
                per_second: 90 * MB,
                brake: Some(Brake::To),
                brake_is_external: false,
                program: None,
            })
        );
    }

    #[test]
    fn a_brake_is_external_when_a_volume_of_its_disk_is_removable() {
        let external = |mut rows: Vec<DriveRow>, position: usize| {
            if let Some(row) = rows.get_mut(position) {
                row.removable = true;
            }
            copy_seen(&five(rows), false).is_some_and(|copy| copy.brake_is_external)
        };
        let to_brakes = round(95 * MB, 90 * MB, 0.1, 0.9);
        assert!(external(to_brakes.clone(), 1));
        assert!(!external(to_brakes, 0));
        assert!(external(round(90 * MB, 90 * MB, 0.9, 0.1), 0));
        assert!(!external(round(90 * MB, 90 * MB, 0.3, 0.3), 1));
    }

    #[test]
    fn a_share_counts_up_to_the_whole_time_and_brakes_from_most_of_it() {
        assert_eq!(brake(3.2, 1.0), None);
        assert_eq!(brake(0.3, 1.4), Some(Brake::To));
        assert_eq!(brake(0.6, 0.2), None);
    }

    #[test]
    fn a_slow_source_brakes_but_not_with_one_side_unknown() {
        assert_eq!(brake(1.4, 0.2), Some(Brake::From));
        let mut unknown = five(round(90 * MB, 90 * MB, 0.1, 0.9));
        if let Some(row) = unknown.front_mut().and_then(|rows| rows.first_mut()) {
            row.busy = None;
        }
        assert_eq!(copy_seen(&unknown, false).expect("a copy").brake, None);
    }

    #[test]
    fn one_disk_read_and_written_is_no_copy() {
        let mut system = row("/dev/disk3s1s1", "/", "Macintosh HD");
        system.read_per_second = Some(90 * MB);
        let mut data = row("/dev/disk3s5", "/System/Volumes/Data", "Data");
        data.written_per_second = Some(90 * MB);
        let other = row("/dev/disk5s1", "/Volumes/T7 Fotos", "T7 Fotos");
        assert_eq!(copy_seen(&five(vec![system, data, other]), false), None);
    }

    #[test]
    fn the_volumes_of_a_disk_are_one_drive_named_after_the_one_to_see() {
        let mut rows = round(0, 90 * MB, 0.0, 0.9);
        let mut data = row("/dev/disk3s5", "/System/Volumes/Data", "Data");
        data.read_per_second = Some(90 * MB);
        rows.insert(0, data);
        let seen = copy_seen(&five(rows), false).expect("a copy");
        assert_eq!(seen.from, "Macintosh HD");
    }

    #[test]
    fn it_takes_five_measurements_that_all_write() {
        let mut rounds = five(round(90 * MB, 90 * MB, 0.1, 0.9));
        rounds.pop_back();
        assert_eq!(copy_seen(&rounds, false), None);
        rounds.push_back(round(90 * MB, 0, 0.1, 0.9));
        assert_eq!(copy_seen(&rounds, false), None);
    }

    #[test]
    fn slow_rates_are_a_copy_only_while_this_app_copies() {
        let rounds = five(round(2 * MB, 2 * MB, 0.1, 0.9));
        assert_eq!(copy_seen(&rounds, false), None);
        assert!(copy_seen(&rounds, true).is_some());
    }

    #[test]
    fn what_is_read_has_to_match_what_is_written() {
        assert_eq!(
            copy_seen(&five(round(10 * MB, 90 * MB, 0.1, 0.9)), true),
            None
        );
        let much = five(round(900 * MB, 90 * MB, 0.1, 0.9));
        assert_eq!(copy_seen(&much, false), None);
        assert!(copy_seen(&much, true).is_some());
    }

    #[test]
    fn one_burst_of_another_program_does_not_hide_the_copy() {
        let mut rounds = five(round(90_000_000, 90_000_000, 0.1, 1.0));
        rounds.pop_front();
        rounds.insert(2, round(2_900_000_000, 90_000_000, 68.0, 1.0));
        let seen = copy_seen(&rounds, false).unwrap();
        assert_eq!((seen.per_second, seen.brake), (90_000_000, Some(Brake::To)));
    }

    #[test]
    fn a_source_that_others_read_from_is_not_blamed() {
        let mut rounds = five(round(100_000_000, 90_000_000, 1.0, 0.1));
        assert_eq!(copy_seen(&rounds, false).unwrap().brake, Some(Brake::From));
        rounds.pop_front();
        rounds.push_back(round(100_000_000, 90_000_000, 0.6, 0.1));
        assert_eq!(copy_seen(&rounds, false).unwrap().brake, None);
        let shared = five(round(200_000_000, 90_000_000, 1.0, 0.1));
        assert_eq!(copy_seen(&shared, false).unwrap().brake, None);
    }
}

//! What the verdict is told, and the line of one drive.

use ncrs_config::space::{warns_for_drive, SpaceSettings};
use ncrs_os_probe::VolumeSpace;

use super::*;
use crate::copying::{copy_seen, CopySeen};
use crate::space_hint::disk_hint;

impl HeadFacts {
    /// The rule of the status bar: only a drive the settings warn about, and
    /// of those no disk image or locked volume, which is as full as it was
    /// made.
    fn nearly_full(&self, drive: &DriveRow, drives: &[&DriveRow]) -> bool {
        let home_mount = self.home.as_deref().and_then(|home| {
            drives
                .iter()
                .filter(|other| home.starts_with(&other.mount))
                .max_by_key(|other| other.mount.components().count())
                .map(|other| other.mount.as_path())
        });
        let is_home = home_mount == Some(drive.mount.as_path());
        let settings = SpaceSettings {
            warn_drives: self.warn_drives.clone(),
            ..SpaceSettings::default()
        };
        let volume = VolumeSpace {
            total: drive.total,
            available: drive.available,
        };
        // macOS mounts its own system volume, which holds "/", as read-only.
        (is_home || !drive.read_only)
            && warns_for_drive(&settings, &drive.label(), is_home)
            && disk_hint(volume, self.drive_warn_from).is_some()
    }
}

impl Sheet<'_> {
    pub fn now_seen(&self, sample: &Sample, facts: &HeadFacts, drives: &[&DriveRow]) -> NowSeen {
        let programs = self.recording.programs.at(self.now);
        let memory_short = sample.pressure_raised.then(|| {
            busiest(&programs, |usage| usage.memory)
                .map(|(holder, usage)| (shown_name(&holder.name), usage.memory))
        });
        let busy_for = self
            .busy
            .last()
            .filter(|span| span.to.saturating_add(RUNNING_SLACK_SECONDS) >= sample.at)
            .map(|span| self.now.saturating_sub(span.from));
        let rate_of = |drive: &DriveRow| {
            drive
                .read_per_second
                .unwrap_or_default()
                .saturating_add(drive.written_per_second.unwrap_or_default())
        };
        let drive_busy = self.busy_disk(self.now).and_then(|total| {
            let drive = drives.iter().max_by_key(|drive| rate_of(drive))?;
            Some(self.drive_use(self.now, shown_name(&drive.label()), total))
        });
        let full_drive = drives
            .iter()
            .filter(|drive| facts.nearly_full(drive, drives))
            .max_by(|a, b| a.used_percent().total_cmp(&b.used_percent()))
            .map(|drive| FullDrive {
                name: shown_name(&drive.label()),
                free: drive.available,
            });
        let copy =
            copy_seen(&self.recording.drive_rounds, facts.own_copy_rate.is_some()).map(|seen| {
                CopySeen {
                    from: shown_name(&seen.from),
                    to: shown_name(&seen.to),
                    program: copier(&programs, seen.per_second)
                        .map(|copying| shown_name(&copying.name)),
                    ..seen
                }
            });
        NowSeen {
            overbooked: sample
                .load
                .zip(self.cores)
                .and_then(|([one, ..], cores)| load::overbooked(one, cores)),
            memory_short,
            busy_for,
            cpu: sample.cpu,
            working: self.working(sample.load),
            cpu_program: self.cpu_culprit(self.now),
            copy,
            drive_busy,
            own_copy_rate: facts.own_copy_rate,
            full_drive,
        }
    }

    pub fn past_seen(&self, at: u64) -> PastSeen {
        let history = &self.recording.history;
        let Some(sample) = history.at(at) else {
            return if history.oldest().is_none_or(|oldest| at < oldest) {
                PastSeen::NotRecorded
            } else {
                PastSeen::Asleep
            };
        };
        PastSeen::Measured {
            cpu: sample.cpu,
            busy: self
                .busy
                .iter()
                .any(|span| (span.from..=span.to).contains(&at)),
            cpu_program: self.cpu_culprit(at),
            drive_busy: self.busy_disk(at).map(|total| {
                let disk = self.lang.text(Msg::MonitorDisk).to_owned();
                self.drive_use(at, disk, total)
            }),
            memory_short: self.memory_short_at(at),
        }
    }

    pub fn drive_line(
        &self,
        drive: &DriveRow,
        facts: &HeadFacts,
        drives: &[&DriveRow],
    ) -> DriveLine {
        let percent = drive.used_percent();
        let read = drive.read_per_second.unwrap_or_default();
        let written = drive.written_per_second.unwrap_or_default();
        let rate = |per_second| wording::rate(per_second, false, self.lang);
        let (read_text, written_text) = (rate(read), rate(written));
        let idle = read_text == "0" && written_text == "0";
        let (transfer, transfer_short) = if self.looking.at.is_some() {
            (String::new(), String::new())
        } else if idle {
            let text = self.lang.text(Msg::MonitorDriveIdle).to_owned();
            (text.clone(), text)
        } else {
            // One unit for both is said once, so the line fits the column.
            let read_value = match (read_text.rsplit_once(' '), written_text.rsplit_once(' ')) {
                (Some((value, unit)), Some((_, other))) if unit == other => value,
                _ => read_text.as_str(),
            };
            let both = fill_template(
                self.lang.text(Msg::MonitorDriveBoth),
                &[("{read}", read_value), ("{written}", &written_text)],
            );
            let (msg, value) = if read >= written {
                (Msg::MonitorDiskReads, &read_text)
            } else {
                (Msg::MonitorDiskWrites, &written_text)
            };
            (
                both,
                fill_template(self.lang.text(msg), &[("{rate}", value)]),
            )
        };
        DriveLine {
            name: shown_name(&drive.label()),
            mount: drive.mount.clone(),
            fraction: percent / 100.0,
            level: meter_level_from(
                if facts.nearly_full(drive, drives) {
                    percent
                } else {
                    0.0
                },
                f32::from(facts.drive_warn_from),
            ),
            percent: fill_template(
                self.lang.text(Msg::MonitorSpacePercent),
                &[("{percent}", &format!("{percent:.0}"))],
            ),
            free: format!(
                "{} {}",
                wording::bytes(drive.available, self.lang),
                self.lang.text(Msg::MonitorDriveFree).to_lowercase()
            ),
            transfer,
            transfer_short,
            idle,
        }
    }
}

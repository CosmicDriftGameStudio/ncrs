//! The short forms of sizes and dates the mail and space boards show.

use std::time::SystemTime;

use chrono::{DateTime, Local};
use ncrs_i18n::{fill_template, Language, Msg};

use super::{local_time, with_decimal_mark, BYTES_PER_KILOBYTE};

const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
const WHOLE_FROM: f64 = 10.0;

/// The one size text of the app: bytes whole, then one decimal below 10 of a
/// unit and whole from 10 (`1,2 MB`, `4,5 GB`, `134 GB`, `300 MB`).
pub fn size_compact(bytes: u64, lang: Language) -> String {
    compact(bytes, BYTES_PER_KILOBYTE, lang)
}

/// [`size_compact`] in steps of 1024, the way systems count memory: a Mac with
/// 48 GB has 48 GB. Disks are counted in steps of 1000.
pub fn size_compact_binary(bytes: u64, lang: Language) -> String {
    compact(bytes, 1024, lang)
}

fn compact(bytes: u64, per_step: u64, lang: Language) -> String {
    if bytes < per_step {
        return format!("{bytes} B");
    }
    let step = per_step as f64;
    let mut value = bytes as f64 / step;
    let mut unit = 1;
    loop {
        let decimals = if (value * 10.0).round() / 10.0 >= WHOLE_FROM {
            0
        } else {
            1
        };
        let factor = f64::from(10).powi(decimals);
        let rounded = (value * factor).round() / factor;
        if rounded >= step && unit < UNITS.len() - 1 {
            value /= step;
            unit += 1;
            continue;
        }
        let label = UNITS.get(unit).copied().unwrap_or("?");
        return with_decimal_mark(format!("{rounded:.*} {label}", decimals as usize), lang);
    }
}

/// [`size_compact`] for the Platz boards, where sizes are read against gigabytes: from 100 MB up
/// to a gigabyte one decimal of GB (`0,9 GB`), everything else as [`size_compact`].
pub fn size_compact_gb(bytes: u64, lang: Language) -> String {
    const TENTH_GB: u64 = 100_000_000;
    if !(TENTH_GB..1_000_000_000).contains(&bytes) {
        return size_compact(bytes, lang);
    }
    let tenths = bytes
        .saturating_add(TENTH_GB.div_euclid(2))
        .div_euclid(TENTH_GB);
    with_decimal_mark(
        format!("{}.{} GB", tenths.div_euclid(10), tenths.rem_euclid(10)),
        lang,
    )
}

/// `Heute 14:02`, `Gestern 09:12`, `25.11. 18:40` (with the year before this year).
pub fn stamp_short(at: DateTime<Local>, now: DateTime<Local>, lang: Language) -> String {
    let clock = at.format("%H:%M").to_string();
    let today = now.date_naive();
    if at.date_naive() == today {
        return fill_template(lang.text(Msg::FormatStampToday), &[("{time}", &clock)]);
    }
    if at.date_naive().succ_opt() == Some(today) {
        return fill_template(lang.text(Msg::FormatStampYesterday), &[("{time}", &clock)]);
    }
    super::short_date(at, now, lang)
}

/// [`stamp_short`] for a file or mail time; empty when unknown.
pub fn stamp_short_of(time: Option<SystemTime>, now: SystemTime, lang: Language) -> String {
    let (Some(at), Some(current)) = (time.and_then(local_time), local_time(now)) else {
        return String::new();
    };
    stamp_short(at, current, lang)
}

/// `heute 14:02`, `gestern 09:12`, `25.11. 18:40`: [`stamp_short`] for the middle of a sentence or a
/// narrow column; empty when unknown.
pub fn stamp_inline_of(time: Option<SystemTime>, now: SystemTime, lang: Language) -> String {
    let (Some(at), Some(current)) = (time.and_then(local_time), local_time(now)) else {
        return String::new();
    };
    let clock = at.format("%H:%M").to_string();
    let today = current.date_naive();
    if at.date_naive() == today {
        return fill_template(lang.text(Msg::FormatDateToday), &[("{time}", &clock)]);
    }
    if at.date_naive().succ_opt() == Some(today) {
        return fill_template(lang.text(Msg::FormatDateYesterday), &[("{time}", &clock)]);
    }
    super::short_date(at, current, lang)
}

/// Day and clock time always (`27.11. 14:02`), also for today; empty when unknown.
pub fn stamp_dated_of(time: Option<SystemTime>, now: SystemTime, lang: Language) -> String {
    let (Some(at), Some(current)) = (time.and_then(local_time), local_time(now)) else {
        return String::new();
    };
    super::short_date(at, current, lang)
}

/// `Stand 13:58`: what a list shows is as of that clock time.
pub fn stamp_as_of(at: DateTime<Local>, lang: Language) -> String {
    let clock = at.format("%H:%M").to_string();
    fill_template(lang.text(Msg::FormatStampAsOf), &[("{time}", &clock)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone as _;

    fn local(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> DateTime<Local> {
        Local
            .with_ymd_and_hms(year, month, day, hour, minute, 0)
            .single()
            .unwrap()
    }

    #[test]
    fn sizes_follow_the_board_rule() {
        let german = |bytes| size_compact(bytes, Language::German);
        assert_eq!(german(512), "512 B");
        assert_eq!(german(184_000), "184 KB");
        assert_eq!(german(1_200_000), "1,2 MB");
        assert_eq!(german(1_450_000), "1,5 MB");
        assert_eq!(german(300_000_000), "300 MB");
        assert_eq!(german(812_400_000), "812 MB");
        assert_eq!(german(4_500_000_000), "4,5 GB");
        assert_eq!(german(9_960_000_000), "10 GB");
        assert_eq!(german(134_200_000_000), "134 GB");
        assert_eq!(german(999_600_000), "1,0 GB");
        assert_eq!(size_compact(4_500_000_000, Language::English), "4.5 GB");
    }

    #[test]
    fn gigabyte_sizes_read_below_a_gigabyte_as_tenths() {
        let german = |bytes| size_compact_gb(bytes, Language::German);
        assert_eq!(german(900_000_000), "0,9 GB");
        assert_eq!(german(999_600_000), "1,0 GB");
        assert_eq!(german(99_000_000), "99 MB");
        assert_eq!(german(4_500_000_000), "4,5 GB");
    }

    #[test]
    fn short_stamps_name_today_and_yesterday() {
        let now = local(2026, 11, 27, 15, 0);
        let written = |at| stamp_short(at, now, Language::German);
        assert_eq!(written(local(2026, 11, 27, 14, 2)), "Heute 14:02");
        assert_eq!(written(local(2026, 11, 26, 9, 12)), "Gestern 09:12");
        assert_eq!(written(local(2026, 11, 25, 18, 40)), "25.11. 18:40");
        assert_eq!(
            stamp_as_of(local(2026, 11, 27, 13, 58), Language::German),
            "Stand 13:58"
        );
    }
}

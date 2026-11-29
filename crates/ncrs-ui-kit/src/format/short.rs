//! The short forms of sizes and dates the mail and space boards show.

use std::time::SystemTime;

use chrono::{DateTime, Local};
use ncrs_i18n::{fill_template, Language, Msg};

use super::{local_time, with_decimal_mark, BYTES_PER_KILOBYTE};

const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
/// Units up to and including MB never show a decimal.
const LAST_WHOLE_UNIT: usize = 2;
const WHOLE_FROM: f64 = 10.0;

/// A size as the boards write it: bytes, KB and MB whole, above that one
/// decimal below 10 and whole from 10 (`4,5 GB`, `134 GB`, `812 MB`).
pub fn size_compact(bytes: u64, lang: Language) -> String {
    if bytes < BYTES_PER_KILOBYTE {
        return format!("{bytes} B");
    }
    let step = BYTES_PER_KILOBYTE as f64;
    let mut value = bytes as f64 / step;
    let mut unit = 1;
    loop {
        let decimals = if unit <= LAST_WHOLE_UNIT || (value * 10.0).round() / 10.0 >= WHOLE_FROM {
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
        assert_eq!(german(812_400_000), "812 MB");
        assert_eq!(german(4_500_000_000), "4,5 GB");
        assert_eq!(german(9_960_000_000), "10 GB");
        assert_eq!(german(134_200_000_000), "134 GB");
        assert_eq!(german(999_600_000), "1,0 GB");
        assert_eq!(size_compact(4_500_000_000, Language::English), "4.5 GB");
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

//! How the Monitor page writes times, shares, sizes and rates.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::format::{clock_minutes, clock_seconds, local_time, with_decimal_mark};

use ncrs_ui_kit::format::size_compact_binary;

use crate::units::{one_decimal_or_dash, page_size};

const NOTHING: &str = "0";
const MINUS: char = '\u{2212}';
const PER_MEGABYTE: u64 = 1_000_000;
const PER_MEBIBYTE: u64 = 1 << 20;
const SHOWN_PERCENT_FROM: f32 = 0.05;
const SHOWN_RATE_FROM: u64 = 100_000;
const SHOWN_GROWTH_FROM: u64 = 50 * PER_MEGABYTE;

fn system_time(at: u64) -> Option<SystemTime> {
    UNIX_EPOCH.checked_add(Duration::from_secs(at))
}

/// The moment at which the clock here shows what the one in Berlin shows at `winter`.
/// Windows goes by the zone of the computer, whatever `TZ` says.
#[cfg(test)]
pub fn as_in_berlin(winter: u64) -> u64 {
    const BERLIN_WINTER: i64 = 3600;
    let here = system_time(winter)
        .and_then(local_time)
        .map_or(BERLIN_WINTER, |time| {
            i64::from(time.offset().local_minus_utc())
        });
    winter.saturating_add_signed(BERLIN_WINTER - here)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Day {
    Today,
    Yesterday,
    Other,
}

/// By the local calendar, not by the hours between the two.
fn day_of(at: u64, now: u64) -> Option<Day> {
    let then = local_time(system_time(at)?)?.date_naive();
    let today = local_time(system_time(now)?)?.date_naive();
    Some(if then == today {
        Day::Today
    } else if then.succ_opt() == Some(today) {
        Day::Yesterday
    } else {
        Day::Other
    })
}

/// `20.12.` or `Dec 20`.
fn date(at: u64, lang: Language) -> String {
    let format = match lang.base() {
        Language::German => "%d.%m.",
        _ => "%b %-d",
    };
    system_time(at)
        .and_then(local_time)
        .map(|time| time.format(format).to_string())
        .unwrap_or_default()
}

/// `14:24` or `14:24:20`, local time.
pub fn clock(at: u64, with_seconds: bool) -> String {
    if with_seconds {
        clock_seconds(system_time(at))
    } else {
        clock_minutes(system_time(at))
    }
}

/// `14:24`, `yesterday 16:48`, `Dec 20 16:48`.
pub fn moment(at: u64, now: u64, with_seconds: bool, lang: Language) -> String {
    let time = clock(at, with_seconds);
    match day_of(at, now) {
        Some(Day::Yesterday) => {
            fill_template(lang.text(Msg::MonitorYesterdayAt), &[("{clock}", &time)])
        }
        Some(Day::Other) => format!("{} {time}", date(at, lang)),
        Some(Day::Today) | None => time,
    }
}

/// Since when something runs, short enough for a column.
pub fn since(start: u64, now: u64, lang: Language) -> String {
    match day_of(start, now) {
        Some(Day::Today) => clock(start, false),
        Some(Day::Yesterday) => lang.text(Msg::MonitorYesterday).to_owned(),
        Some(Day::Other) => date(start, lang),
        None => String::new(),
    }
}

/// `40 s ago`, `6 min ago`, `2.5 h ago`.
pub fn ago(at: u64, now: u64, lang: Language) -> String {
    let seconds = now.saturating_sub(at);
    let (msg, count) = if seconds < 60 {
        (Msg::MonitorAgoSeconds, seconds.to_string())
    } else if seconds < 3600 {
        (Msg::MonitorAgoMinutes, seconds.div_euclid(60).to_string())
    } else {
        let hours = with_decimal_mark(format!("{:.1}", seconds as f64 / 3600.0), lang);
        (Msg::MonitorAgoHours, hours)
    };
    fill_template(lang.text(msg), &[("{count}", &count)])
}

/// `61,3 %`, and `0` for what would read as nothing.
pub fn percent(value: f32, lang: Language) -> String {
    if value < SHOWN_PERCENT_FROM {
        NOTHING.to_owned()
    } else {
        format!("{} %", one_decimal_or_dash(Some(value), lang))
    }
}

/// `6,3 GB`, `41 MB`; below 1 MB `0`.
pub fn bytes(amount: u64, lang: Language) -> String {
    if amount < PER_MEGABYTE {
        NOTHING.to_owned()
    } else {
        page_size(amount, lang)
    }
}

/// [`bytes`] for memory, which is counted in steps of 1024.
pub fn memory(amount: u64, lang: Language) -> String {
    if amount < PER_MEBIBYTE {
        NOTHING.to_owned()
    } else {
        size_compact_binary(amount, lang)
    }
}

/// `227 MB/s`, `0,2 MB/s`; below 0.1 MB/s `0`. With `bits` the same in bits.
pub fn rate(per_second: u64, bits: bool, lang: Language) -> String {
    let shown = if bits {
        per_second.saturating_mul(8)
    } else {
        per_second
    };
    if shown < SHOWN_RATE_FROM {
        return NOTHING.to_owned();
    }
    // The kit would write `200 KB` below a megabyte; a column of rates keeps one unit there.
    let size = if shown < PER_MEGABYTE {
        let megabytes = shown as f64 / PER_MEGABYTE as f64;
        with_decimal_mark(format!("{megabytes:.1} MB"), lang)
    } else {
        page_size(shown, lang)
    };
    match size.strip_suffix('B') {
        Some(prefix) if bits => format!("{prefix}b/s"),
        _ => format!("{size}/s"),
    }
}

/// A change of memory: `+400 MB`, `−1,2 GB`; below 50 MB `0`.
pub fn growth(by: i64, lang: Language) -> String {
    let amount = by.unsigned_abs();
    if amount < SHOWN_GROWTH_FROM {
        return NOTHING.to_owned();
    }
    let sign = if by < 0 { MINUS } else { '+' };
    format!("{sign}{}", size_compact_binary(amount, lang))
}

/// `40 s`, `6 min`, `2 h`.
pub fn duration(seconds: u64) -> String {
    if seconds < 60 {
        format!("{seconds} s")
    } else if seconds < 3600 {
        format!("{} min", seconds.div_euclid(60))
    } else {
        format!("{} h", seconds.div_euclid(3600))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DE: Language = Language::German;
    const EN: Language = Language::English;
    // As the clock in Berlin shows them.
    const NOW: u64 = 1_798_032_260; // 2026-12-23 14:24:20
    const YESTERDAY: u64 = 1_797_954_480; // 2026-12-22 16:48
    const BEFORE_MIDNIGHT: u64 = 1_797_978_600; // 2026-12-22 23:30
    const AFTER_MIDNIGHT: u64 = 1_797_982_200; // 2026-12-23 00:30
    const EARLIER: u64 = 1_797_757_200; // 2026-12-20 10:00

    #[test]
    fn a_clock_is_local_time() {
        let now = as_in_berlin(NOW);
        assert_eq!(clock(now, false), "14:24");
        assert_eq!(clock(now, true), "14:24:20");
    }

    #[test]
    fn a_moment_names_the_day_once_it_is_not_today() {
        let now = as_in_berlin(NOW);
        let yesterday = as_in_berlin(YESTERDAY);
        let earlier = as_in_berlin(EARLIER);
        assert_eq!(moment(now, now, false, DE), "14:24");
        assert_eq!(moment(now, now, true, EN), "14:24:20");
        assert_eq!(moment(yesterday, now, false, DE), "gestern 16:48");
        assert_eq!(moment(yesterday, now, false, EN), "yesterday 16:48");
        assert_eq!(moment(earlier, now, false, DE), "20.12. 10:00");
        assert_eq!(moment(earlier, now, false, EN), "Dec 20 10:00");
    }

    #[test]
    fn since_goes_by_the_calendar_day_not_by_24_hours() {
        let now = as_in_berlin(NOW);
        let earlier = as_in_berlin(EARLIER);
        let after_midnight = as_in_berlin(AFTER_MIDNIGHT);
        let before_midnight = as_in_berlin(BEFORE_MIDNIGHT);
        assert_eq!(since(after_midnight, now, DE), "00:30");
        assert_eq!(since(after_midnight, now, EN), "00:30");
        assert_eq!(since(before_midnight, after_midnight, DE), "gestern");
        assert_eq!(since(before_midnight, after_midnight, EN), "yesterday");
        assert_eq!(since(earlier, now, DE), "20.12.");
        assert_eq!(since(earlier, now, EN), "Dec 20");
    }

    #[test]
    fn ago_changes_its_unit_with_the_distance() {
        assert_eq!(ago(NOW - 40, NOW, DE), "vor 40 s");
        assert_eq!(ago(NOW - 40, NOW, EN), "40 s ago");
        assert_eq!(ago(NOW - 390, NOW, DE), "vor 6 min");
        assert_eq!(ago(NOW - 390, NOW, EN), "6 min ago");
        assert_eq!(ago(NOW - 9000, NOW, DE), "vor 2,5 h");
        assert_eq!(ago(NOW - 9000, NOW, EN), "2.5 h ago");
    }

    #[test]
    fn a_share_too_small_to_read_is_zero() {
        assert_eq!(percent(61.3, DE), "61,3 %");
        assert_eq!(percent(61.3, EN), "61.3 %");
        assert_eq!(percent(0.04, DE), "0");
        assert_eq!(percent(0.04, EN), "0");
    }

    #[test]
    fn bytes_below_a_megabyte_are_zero() {
        assert_eq!(bytes(999_999, DE), "0");
        assert_eq!(bytes(999_999, EN), "0");
        assert_eq!(bytes(6_300_000_000, DE), "6,3 GB");
        assert_eq!(bytes(6_300_000_000, EN), "6.3 GB");
        assert_eq!(bytes(41_000_000, DE), "41 MB");
        assert_eq!(bytes(1_100_000_000_000, DE), "1,1 TB");
    }

    #[test]
    fn rates_stay_in_megabytes_down_to_a_tenth() {
        assert_eq!(rate(99_999, false, DE), "0");
        assert_eq!(rate(99_999, false, EN), "0");
        assert_eq!(rate(200_000, false, DE), "0,2 MB/s");
        assert_eq!(rate(200_000, false, EN), "0.2 MB/s");
        assert_eq!(rate(227_000_000, false, DE), "227 MB/s");
        assert_eq!(rate(1_100_000_000, false, EN), "1.1 GB/s");
        assert_eq!(rate(1_000_000, true, DE), "8,0 Mb/s");
        assert_eq!(rate(25_000, true, EN), "0.2 Mb/s");
    }

    #[test]
    fn growth_has_a_sign_and_ignores_small_changes() {
        assert_eq!(growth(400 << 20, DE), "+400 MB");
        assert_eq!(growth(400 << 20, EN), "+400 MB");
        assert_eq!(growth(-1_288_490_189, DE), "\u{2212}1,2 GB");
        assert_eq!(growth(-1_288_490_189, EN), "\u{2212}1.2 GB");
        assert_eq!(growth(49_999_999, DE), "0");
        assert_eq!(growth(-49_999_999, EN), "0");
    }

    #[test]
    fn a_duration_takes_the_largest_unit_it_fills() {
        assert_eq!(duration(40), "40 s");
        assert_eq!(duration(360), "6 min");
        assert_eq!(duration(7_300), "2 h");
    }

    #[test]
    fn memory_below_a_mebibyte_is_zero() {
        assert_eq!(memory(1_000_000, DE), "0");
        assert_eq!(memory(1 << 20, DE), "1,0 MB");
    }
}

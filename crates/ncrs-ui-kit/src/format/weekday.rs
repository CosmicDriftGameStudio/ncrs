//! Dates with the weekday in front, as a mail's head and the quote of an answer write them.

use std::time::SystemTime;

use chrono::{DateTime, Datelike as _, Local};
use ncrs_i18n::{Language, Msg};

use super::local_time;

fn weekday_name(at: DateTime<Local>, lang: Language) -> String {
    lang.text(Msg::FormatWeekdaysShort)
        .split(',')
        .nth(at.weekday().num_days_from_monday() as usize)
        .unwrap_or_default()
        .to_owned()
}

fn with_weekday(time: Option<SystemTime>, pattern: &str, lang: Language) -> String {
    let Some(at) = time.and_then(local_time) else {
        return String::new();
    };
    let mut written = String::new();
    if std::fmt::Write::write_fmt(&mut written, format_args!("{}", at.format(pattern))).is_err() {
        return at.format("%Y-%m-%d %H:%M").to_string();
    }
    written.replace("{weekday}", &weekday_name(at, lang))
}

/// `Fr 27.11.2026 14:01`: the date and clock time of a mail.
pub fn stamp_with_weekday(time: Option<SystemTime>, lang: Language) -> String {
    with_weekday(time, lang.text(Msg::FormatStampWithWeekday), lang)
}

/// `So 22.11.2026`: the day of a mail, for the line that introduces a quote.
pub fn day_with_weekday(time: Option<SystemTime>, lang: Language) -> String {
    with_weekday(time, lang.text(Msg::FormatDayWithWeekday), lang)
}

/// `Do 3.12.`: the short weekday and the day without the year, for an ISO day.
pub fn weekday_day_short_in(day: &str, lang: Language) -> String {
    let Ok(parsed) = chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d") else {
        return day.to_owned();
    };
    let weekday = lang
        .text(Msg::FormatWeekdaysShort)
        .split(',')
        .nth(parsed.weekday().num_days_from_monday() as usize)
        .unwrap_or_default();
    format!("{weekday} {}", super::iso_day_short_in(day, lang))
}

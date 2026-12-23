//! Presentation helpers for sizes and dates.
use std::fmt::Write as _;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{DateTime, Datelike as _, Local};
pub use ncrs_core::DateFormat;
use ncrs_core::{FileEntry, SizeFormat, WindowsAttributes};
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_index_types::Amount;

pub use ncrs_index_types::{amount_digits, amount_text, MINOR_UNITS_PER_UNIT};

mod short;
pub use short::{
    size_compact, size_compact_binary, size_compact_gb, stamp_dated_of, stamp_inline_of,
    stamp_short, stamp_short_of,
};
mod weekday;
pub use weekday::{day_with_weekday, stamp_with_weekday, weekday_day_short_in};

/// Appended to a computed folder size that missed unreadable parts. Untranslated
/// like the markers.
pub const PARTIAL_SIZE_MARK: char = '+';

/// Sizes count in decimal units as the Finder does, so a size here matches the
/// one a download source or another app names.
const BYTES_PER_KILOBYTE: u64 = 1000;

/// Size column text: `<UP>` / `<DIR>` for directories (the computed size once
/// there is one), size otherwise.
///
/// The markers are a classic dual-panel convention and are deliberately not
/// translated, so this takes no `Language`.
pub fn entry_size(entry: &FileEntry) -> String {
    entry_size_in(entry, SizeFormat::Readable, Language::English)
}

/// [`entry_size`] with the sizes written as `format` says.
pub fn entry_size_in(entry: &FileEntry, format: SizeFormat, lang: Language) -> String {
    if entry.is_parent {
        Msg::MarkerUp.text().into()
    } else if let (true, Some(computed)) = (entry.is_dir, entry.folder_size) {
        let text = size_in(computed.bytes, format, lang);
        if computed.partial {
            format!("{text}{PARTIAL_SIZE_MARK}")
        } else {
            text
        }
    } else if entry.is_dir {
        Msg::MarkerDir.text().into()
    } else {
        size_in(entry.size, format, lang)
    }
}

/// `1 234 567 B`, `1 206 KB` or `1.2 MB`, as the Size setting says. A file
/// with content is never shown as 0 KB.
pub fn size_in(bytes: u64, format: SizeFormat, lang: Language) -> String {
    match format {
        SizeFormat::Bytes => format!("{} B", grouped(bytes, lang)),
        SizeFormat::Kilobytes => {
            let rounded = bytes
                .saturating_add(BYTES_PER_KILOBYTE.div_euclid(2))
                .div_euclid(BYTES_PER_KILOBYTE);
            let kilobytes = if bytes == 0 { 0 } else { rounded.max(1) };
            format!("{} KB", grouped(kilobytes, lang))
        }
        SizeFormat::Readable => size_shown(bytes, lang),
    }
}

/// The extension of a file without its dot; empty for a folder and for a name
/// without one.
pub fn extension(entry: &FileEntry) -> String {
    if entry.is_dir || entry.is_parent {
        return String::new();
    }
    Path::new(&entry.name)
        .extension()
        .map(|extension| extension.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// `drwxr-xr-x`, `-rw-r--r--` or `lrwxrwxrwx`; `s`/`S` and `t`/`T` mark the
/// set-id and sticky bits with and without the execute bit below them. On
/// Windows the attributes: `R--`, `-H-`, `--S`. Empty when the source knows
/// neither.
pub fn permissions(entry: &FileEntry) -> String {
    if let Some(attributes) = entry.details.windows {
        return windows_attributes(attributes);
    }
    let Some(mode) = entry.details.mode else {
        return String::new();
    };
    let kind = if entry.is_symlink {
        'l'
    } else if entry.is_dir {
        'd'
    } else {
        '-'
    };
    permission_string(mode, kind)
}

/// The nine permission characters of `mode` behind `kind` (`d`, `l` or `-`).
pub fn permission_string(mode: u32, kind: char) -> String {
    struct Class {
        read: u32,
        write: u32,
        execute: u32,
        special: u32,
        special_executable: char,
        special_not_executable: char,
    }
    const CLASSES: [Class; 3] = [
        Class {
            read: 0o400,
            write: 0o200,
            execute: 0o100,
            special: 0o4000,
            special_executable: 's',
            special_not_executable: 'S',
        },
        Class {
            read: 0o040,
            write: 0o020,
            execute: 0o010,
            special: 0o2000,
            special_executable: 's',
            special_not_executable: 'S',
        },
        Class {
            read: 0o004,
            write: 0o002,
            execute: 0o001,
            special: 0o1000,
            special_executable: 't',
            special_not_executable: 'T',
        },
    ];
    let mut text = String::with_capacity(10);
    text.push(kind);
    for class in CLASSES {
        text.push(if mode & class.read != 0 { 'r' } else { '-' });
        text.push(if mode & class.write != 0 { 'w' } else { '-' });
        text.push(
            match (mode & class.execute != 0, mode & class.special != 0) {
                (true, true) => class.special_executable,
                (false, true) => class.special_not_executable,
                (true, false) => 'x',
                (false, false) => '-',
            },
        );
    }
    text
}

fn windows_attributes(attributes: WindowsAttributes) -> String {
    let flag = |set: bool, letter: char| if set { letter } else { '-' };
    [
        flag(attributes.read_only, 'R'),
        flag(attributes.hidden, 'H'),
        flag(attributes.system, 'S'),
    ]
    .into_iter()
    .collect()
}

/// Whole megabytes (1 MB = 1,000,000 bytes like the file sizes), rounded: the
/// one unit and rounding of a download and of the model that is downloaded.
fn whole_megabytes(bytes: u64) -> u64 {
    let megabyte = BYTES_PER_KILOBYTE * BYTES_PER_KILOBYTE;
    bytes
        .saturating_add(megabyte.div_euclid(2))
        .div_euclid(megabyte)
}

/// `639 MB`: the size of a download as its card and its progress line say it.
pub fn megabytes(bytes: u64) -> String {
    format!("{} MB", whole_megabytes(bytes))
}

/// Megabytes (as in [`size`]) received and in all, and the percent
/// done, rounded and as text for the line under a download's bar.
pub fn download_figures(received: u64, total: u64) -> (String, String, String) {
    let megabytes = whole_megabytes;
    let percent = if total == 0 {
        0
    } else {
        (u128::from(received.min(total)) * 100 + u128::from(total).div_euclid(2))
            .div_euclid(u128::from(total))
    };
    (
        megabytes(received).to_string(),
        megabytes(total).to_string(),
        percent.to_string(),
    )
}

/// Human readable size, e.g. `512 B`, `1.4 KB`, `3.0 GB`.
pub fn size(bytes: u64) -> String {
    size_shown(bytes, Language::English)
}

/// [`size`] with the decimal mark of `lang`.
pub fn size_shown(bytes: u64, lang: Language) -> String {
    const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
    if bytes < BYTES_PER_KILOBYTE {
        return format!("{bytes} B");
    }
    let step = BYTES_PER_KILOBYTE as f64;
    let mut value = bytes as f64;
    let mut unit = 0;
    // Round first: 999 999 bytes is 999.999 KB, which prints as 1000.0.
    while (value * 10.0).round() / 10.0 >= step && unit < UNITS.len() - 1 {
        value /= step;
        unit += 1;
    }
    // `get` rather than `[]`: the loop above keeps `unit` inside the array, but
    // saying so with a type instead of relying on it means a later change to the
    // loop cannot turn a file size into a panic.
    let label = UNITS.get(unit).copied().unwrap_or("?");
    with_decimal_mark(format!("{value:.1} {label}"), lang)
}

pub fn with_decimal_mark(text: String, lang: Language) -> String {
    match lang {
        Language::German | Language::GermanFuturama => text.replacen('.', ",", 1),
        Language::English | Language::EnglishFuturama => text,
    }
}

/// An amount for display: thousands grouped and the decimal mark of `lang`, and `€` for EUR
/// in German (`1.424,00 €`); other currencies keep their code. [`amount_text`] stays the form
/// that is read back and put into names.
pub fn amount_shown(amount: &Amount, lang: Language) -> String {
    let unit = MINOR_UNITS_PER_UNIT.unsigned_abs();
    let magnitude = amount.minor_units.unsigned_abs();
    let sign = if amount.minor_units < 0 { "-" } else { "" };
    let decimal_mark = match lang.base() {
        Language::German => ',',
        _ => '.',
    };
    let currency = match (lang.base(), amount.currency.as_str()) {
        (Language::German, "EUR") => "€",
        (_, code) => code,
    };
    format!(
        "{sign}{}{decimal_mark}{:02} {currency}",
        grouped(magnitude.div_euclid(unit), lang),
        magnitude.rem_euclid(unit)
    )
}

/// The number of the target at `index` as the user reads it: "T1" in English, "Z1" in German.
pub fn target_number(index: usize, lang: Language) -> String {
    fill_template(
        lang.text(Msg::FormatTargetNumber),
        &[("{n}", &(index + 1).to_string())],
    )
}

/// A file name for display: control characters as their visible symbol
/// (U+2400 block), direction and invisible characters as `<U+202E>`. Only for
/// showing; the real name stays what is passed to the file system.
pub fn shown_name(name: &str) -> String {
    let mut shown = String::with_capacity(name.len());
    for glyph in name.chars() {
        let code = glyph as u32;
        if glyph.is_control() {
            match code {
                0..=0x1f => shown.push(char::from_u32(0x2400 + code).unwrap_or('\u{fffd}')),
                0x7f => shown.push('\u{2421}'),
                _ => {
                    let _ = write!(shown, "<U+{code:04X}>");
                }
            }
        } else if is_hidden_format_glyph(glyph) {
            let _ = write!(shown, "<U+{code:04X}>");
        } else {
            shown.push(glyph);
        }
    }
    shown
}

/// Characters that change the direction of a text or do not show.
pub fn is_hidden_format_glyph(glyph: char) -> bool {
    matches!(
        glyph as u32,
        0x00AD
            | 0x034F
            | 0x061C
            | 0x115F..=0x1160
            | 0x180E
            | 0x200B..=0x200F
            | 0x2028..=0x202E
            | 0x2060..=0x2064
            | 0x2066..=0x206F
            | 0x3164
            | 0xFEFF
            | 0xFFF9..=0xFFFB
            | 0xE0000..=0xE007F
    )
}

/// The folder of `path` as a hit list shows it below the name: relative to
/// `scope` (`./` for a file directly in it), the full folder outside of it.
pub fn folder_below(path: &std::path::Path, scope: &std::path::Path) -> String {
    let folder = path.parent().unwrap_or(path);
    match folder.strip_prefix(scope) {
        Ok(relative) if relative.as_os_str().is_empty() => "./".to_owned(),
        Ok(relative) => relative.to_string_lossy().into_owned(),
        Err(_) => folder.to_string_lossy().into_owned(),
    }
}

/// Seconds from 0001-01-01 to the epoch, and from the epoch to 9999-12-31: the
/// years a date can be shown in.
const EARLIEST_SHOWN_SECONDS: i64 = -62_135_596_800;
const LATEST_SHOWN_SECONDS: i64 = 253_402_300_799;

/// `time` in the local zone, or `None` for a time outside the years 1 to 9999.
/// A file's time is whatever the file system or an archive says, and
/// `DateTime::from(SystemTime)` panics on a value it cannot hold.
pub fn local_time(time: SystemTime) -> Option<DateTime<Local>> {
    let (seconds, nanos) = match time.duration_since(UNIX_EPOCH) {
        Ok(after) => (i64::try_from(after.as_secs()).ok()?, after.subsec_nanos()),
        Err(earlier) => {
            let before = earlier.duration();
            let seconds = i64::try_from(before.as_secs()).ok()?;
            match before.subsec_nanos() {
                0 => (-seconds, 0),
                nanos => (-seconds - 1, 1_000_000_000 - nanos),
            }
        }
    };
    if !(EARLIEST_SHOWN_SECONDS..=LATEST_SHOWN_SECONDS).contains(&seconds) {
        return None;
    }
    Some(DateTime::from_timestamp(seconds, nanos)?.with_timezone(&Local))
}

/// Local timestamp `YYYY-MM-DD HH:MM`, or empty if unknown.
pub fn time(time: Option<SystemTime>) -> String {
    time.and_then(local_time)
        .map(|at| at.format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_default()
}

/// Local clock time without seconds, `HH:MM`, or empty if unknown.
pub fn clock_minutes(time: Option<SystemTime>) -> String {
    time.and_then(local_time)
        .map(|at| at.format("%H:%M").to_string())
        .unwrap_or_default()
}

/// Local clock time with seconds, `HH:MM:SS`, or empty if unknown.
pub fn clock_seconds(time: Option<SystemTime>) -> String {
    time.and_then(local_time)
        .map(|at| at.format("%H:%M:%S").to_string())
        .unwrap_or_default()
}

/// The day of a time with its year, no clock time (`01.03.2025`). Empty when
/// unknown.
pub fn day_in(time: Option<SystemTime>, lang: Language) -> String {
    let Some(at) = time.and_then(local_time) else {
        return String::new();
    };
    let mut written = String::new();
    if write!(
        written,
        "{}",
        at.format(lang.text(Msg::FormatDateShortWithYear))
    )
    .is_err()
    {
        return at.format("%Y-%m-%d").to_string();
    }
    written
}

/// The date column of a mail list: `HH:MM` for today, "gestern" for yesterday, day and month for
/// this year, the ISO day before that. Empty when unknown.
pub fn mail_day(time: Option<SystemTime>, now: SystemTime, lang: Language) -> String {
    let (Some(at), Some(today)) = (time.and_then(local_time), local_time(now)) else {
        return String::new();
    };
    if at.date_naive() == today.date_naive() {
        return at.format("%H:%M").to_string();
    }
    if at.date_naive().succ_opt() == Some(today.date_naive()) {
        return lang.text(Msg::FormatMailDayYesterday).to_owned();
    }
    if at.year() != today.year() {
        return at.format("%Y-%m-%d").to_string();
    }
    let mut written = String::new();
    match write!(written, "{}", at.format(lang.text(Msg::FormatDateDayMonth))) {
        Ok(()) => written,
        Err(_) => at.format("%m-%d").to_string(),
    }
}

/// A day written as `year-month-day`, in the way [`day_in`] writes days; text that
/// is no such day stays as it is.
pub fn iso_day_in(day: &str, lang: Language) -> String {
    let Ok(parsed) = chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d") else {
        return day.to_owned();
    };
    let mut written = String::new();
    match write!(
        written,
        "{}",
        parsed.format(lang.text(Msg::FormatDateShortWithYear))
    ) {
        Ok(()) => written,
        Err(_) => day.to_owned(),
    }
}

/// Like [`iso_day_in`], without the year: `18.11.` or `Nov 18`.
pub fn iso_day_short_in(day: &str, lang: Language) -> String {
    let Ok(parsed) = chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d") else {
        return day.to_owned();
    };
    let mut written = String::new();
    match write!(written, "{}", parsed.format(lang.text(Msg::FormatDateDay))) {
        Ok(()) => written,
        Err(_) => day.to_owned(),
    }
}

/// A time as a date column writes it. Empty when unknown.
pub fn time_in(time: Option<SystemTime>, format: DateFormat, lang: Language) -> String {
    time.and_then(local_time)
        .map(|moment| date_text(moment, Local::now(), format, lang))
        .unwrap_or_default()
}

/// `at` written as `format` says, seen from `now`.
pub fn date_text(
    at: DateTime<Local>,
    now: DateTime<Local>,
    format: DateFormat,
    lang: Language,
) -> String {
    match format {
        DateFormat::Iso => at.format("%Y-%m-%d %H:%M").to_string(),
        DateFormat::Short => short_date(at, now, lang),
        DateFormat::Relative => relative_date(at, now, lang),
    }
}

fn relative_date(at: DateTime<Local>, now: DateTime<Local>, lang: Language) -> String {
    let age = now.signed_duration_since(at);
    if age >= chrono::Duration::zero() {
        if age < chrono::Duration::hours(1) {
            let minutes = age.num_minutes().max(1).to_string();
            return fill_template(lang.text(Msg::FormatDateMinutesAgo), &[("{n}", &minutes)]);
        }
        if age < chrono::Duration::hours(24) {
            let hours = age.num_hours().to_string();
            return fill_template(lang.text(Msg::FormatDateHoursAgo), &[("{n}", &hours)]);
        }
        if at.date_naive().succ_opt() == Some(now.date_naive()) {
            let time = at.format("%H:%M").to_string();
            return fill_template(lang.text(Msg::FormatDateYesterday), &[("{time}", &time)]);
        }
    }
    short_date(at, now, lang)
}

fn short_date(at: DateTime<Local>, now: DateTime<Local>, lang: Language) -> String {
    let pattern = if at.year() == now.year() {
        lang.text(Msg::FormatDateShort)
    } else {
        lang.text(Msg::FormatDateShortWithYear)
    };
    let mut written = String::new();
    // A pattern chrono cannot write fails here instead of panicking in
    // `to_string`; the fixed ISO form stands in.
    if write!(written, "{}", at.format(pattern)).is_err() {
        return at.format("%Y-%m-%d %H:%M").to_string();
    }
    written
}

const ELLIPSIS: char = '…';

/// `text` cut after `max_chars` characters (the ellipsis included), for text
/// that must stay on one line. Counts characters, not bytes.
pub fn ellipsize_end(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_owned();
    }
    let Some(kept) = max_chars.checked_sub(1) else {
        return String::new();
    };
    let mut cut: String = text.chars().take(kept).collect();
    cut.push(ELLIPSIS);
    cut
}

/// What `ellipsize_middle` keeps of a text: this many characters from the
/// start and this many from the end, with `…` between.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MiddleCut {
    pub head: usize,
    pub tail: usize,
}

/// How `text` is cut to fit `max_chars` characters, or `None` when it fits.
/// A budget of zero keeps nothing, not even the `…`.
pub fn middle_cut(text: &str, max_chars: usize) -> Option<MiddleCut> {
    if text.chars().count() <= max_chars {
        return None;
    }
    let kept = max_chars.saturating_sub(1);
    let last_component = text
        .rsplit(['/', '\\'])
        .next()
        .map_or(0, |component| component.chars().count());
    // The tail holds the whole last component and its separator where that
    // fits, else everything there is room for; at least half is the tail.
    let tail = last_component
        .saturating_add(1)
        .max(kept.div_ceil(2))
        .min(kept);
    Some(MiddleCut {
        head: kept.saturating_sub(tail),
        tail,
    })
}

/// `path` with the home folder written `~`; a path outside it, or no known
/// home, stays whole.
pub fn home_relative(path: &Path, home: &Path) -> String {
    if home.as_os_str().is_empty() {
        return path.display().to_string();
    }
    match path.strip_prefix(home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Ok(rest) => format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display()),
        Err(_) => path.display().to_string(),
    }
}

/// `text` with the middle cut out so at most `max_chars` characters remain, for
/// paths: the end stays, so the last component (the file name) is visible.
pub fn ellipsize_middle(text: &str, max_chars: usize) -> String {
    let Some(cut) = middle_cut(text, max_chars) else {
        return text.to_owned();
    };
    if max_chars == 0 {
        return String::new();
    }
    let count = text.chars().count();
    let mut shortened: String = text.chars().take(cut.head).collect();
    shortened.push(ELLIPSIS);
    shortened.extend(text.chars().skip(count.saturating_sub(cut.tail)));
    shortened
}

const WIDE_GLYPHS: &str = "mwMW@%—–";
const WIDE_EM: f32 = 0.85;
/// Every glyph of the app's monospace font is this wide, in ems.
pub const MONOSPACE_EM: f32 = 0.62;
const FULL_WIDTH_EM: f32 = 1.0;
/// Names without a separator keep this many glyphs before the extension.
const KEPT_BEFORE_EXTENSION: f32 = 3.0;
const SUMMING_SLACK_PX: f32 = 0.01;

/// How wide `glyph` is at most, in ems. Deliberately on the wide side: a text
/// that is estimated to fit must fit, so the cut loses a glyph now and then
/// rather than letting text touch the next column.
fn glyph_em(glyph: char) -> f32 {
    if WIDE_GLYPHS.contains(glyph) {
        WIDE_EM
    } else if glyph.is_ascii() || (glyph.is_alphabetic() && !is_full_width(glyph)) {
        MONOSPACE_EM
    } else {
        FULL_WIDTH_EM
    }
}

fn is_full_width(glyph: char) -> bool {
    matches!(glyph as u32, 0x1100..=0x11FF | 0x2E80..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0xFE30..=0xFE6F | 0xFF00..=0xFF60 | 0x1F000..=0x1FAFF)
}

/// An estimate of the width of `text` in pixels at `font_size`, never below
/// the real width of the UI font.
pub fn estimated_width(text: &str, font_size: f32) -> f32 {
    text.chars().map(glyph_em).sum::<f32>() * font_size
}

/// How wide `chars` characters of the monospace font are at `font_size`.
pub fn estimated_text_width(chars: usize, font_size: f32) -> f32 {
    chars as f32 * font_size * MONOSPACE_EM
}

/// A count with its thousands separated the way `lang` writes it: `2,421` or `2.421`.
pub fn grouped(count: u64, lang: Language) -> String {
    let separator = match lang.base() {
        Language::German => ".",
        _ => ",",
    };
    let reversed: Vec<char> = count.to_string().chars().rev().collect();
    let groups: Vec<String> = reversed
        .chunks(3)
        .map(|chunk| chunk.iter().rev().collect())
        .collect();
    groups
        .iter()
        .rev()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(separator)
}

/// A mail folder as the user reads it: the names every server shares (INBOX, Drafts, Sent, Trash)
/// in the words of `lang`; any other name decoded from the server's modified UTF-7.
pub fn folder_name_shown(raw: &str, lang: Language) -> String {
    let msg = match raw.to_ascii_lowercase().as_str() {
        "inbox" => Msg::MailViewFolderInbox,
        "drafts" => Msg::MailViewComposeDraftsWord,
        "sent" | "sent items" => Msg::MailViewComposeSentWord,
        "trash" | "deleted items" => Msg::MailViewFolderTrash,
        _ => return ncrs_index_types::decode_mailbox_name(raw),
    };
    lang.text(msg).to_owned()
}

/// `3 files`, `1 file`: how many files, worded for `lang`.
pub fn files_counted(count: usize, lang: Language) -> String {
    let msg = if count == 1 {
        Msg::PanelFooterFilesOne
    } else {
        Msg::PanelFooterFiles
    };
    lang.text(msg)
        .replace("{count}", &grouped(count as u64, lang))
}

/// `3 folders`, `1 folder`: how many folders, worded for `lang`.
pub fn folders_counted(count: usize, lang: Language) -> String {
    let msg = if count == 1 {
        Msg::PanelFooterFoldersOne
    } else {
        Msg::PanelFooterFolders
    };
    lang.text(msg)
        .replace("{count}", &grouped(count as u64, lang))
}

/// `text` as it is, or cut at the end with `…` to fit `width_px`.
pub fn fit_end(text: &str, width_px: f32, font_size: f32) -> String {
    if estimated_width(text, font_size) <= width_px {
        return text.to_owned();
    }
    let budget = width_px - estimated_width("…", font_size);
    let mut used = 0.0;
    let mut cut: String = text
        .chars()
        .take_while(|glyph| {
            used += glyph_em(*glyph) * font_size;
            used <= budget
        })
        .collect();
    if width_px >= estimated_width("…", font_size) {
        cut.push(ELLIPSIS);
    }
    cut
}

/// `text` as it is, or with the middle cut out to fit `width_px`. A path keeps
/// its last component; a bare name keeps its extension and a few glyphs
/// before it.
pub fn fit_middle(text: &str, width_px: f32, font_size: f32) -> String {
    if estimated_width(text, font_size) <= width_px {
        return text.to_owned();
    }
    let ellipsis = estimated_width("…", font_size);
    if width_px < ellipsis {
        return String::new();
    }
    // The widths are sums of floats added in different orders, so a tail that
    // is exactly as wide as its budget can come out a hair above it. The
    // tail gets that hair back, and the whole budget gives it up front.
    let budget = width_px - ellipsis - SUMMING_SLACK_PX;
    let tail_wanted = match text.rfind(['/', '\\']) {
        Some(separator) => {
            let component = text.get(separator..).unwrap_or_default();
            estimated_width(component, font_size).max(budget / 2.0)
        }
        None => {
            let extension = text
                .rfind('.')
                .and_then(|dot| text.get(dot..))
                .unwrap_or_default();
            (estimated_width(extension, font_size)
                + KEPT_BEFORE_EXTENSION * MONOSPACE_EM * font_size)
                .min(budget / 2.0)
        }
    };
    let tail_budget = tail_wanted.min(budget);
    let head_budget = budget - tail_budget;
    let mut head_used = 0.0;
    let head: String = text
        .chars()
        .take_while(|glyph| {
            head_used += glyph_em(*glyph) * font_size;
            head_used <= head_budget
        })
        .collect();
    let mut used = 0.0;
    let mut tail: Vec<char> = text
        .chars()
        .rev()
        .take_while(|glyph| {
            used += glyph_em(*glyph) * font_size;
            used <= tail_budget + SUMMING_SLACK_PX
        })
        .collect();
    tail.reverse();
    format!("{head}{ELLIPSIS}{}", tail.into_iter().collect::<String>())
}

/// A file name keeps at least this many characters beside the `…` before the
/// folder in front of it gives way.
const MIN_NAME_CHARS: usize = 8;

/// [`fit_middle`] for a text that ends in a file name: the folder in front stays
/// whole and the middle of the file name goes, so where the file ends up stays
/// readable. A folder that leaves the name too little room is cut like a path.
pub fn fit_keeping_folder(text: &str, width_px: f32, font_size: f32) -> String {
    if estimated_width(text, font_size) <= width_px {
        return text.to_owned();
    }
    let Some(separator) = text.rfind(['/', '\\']) else {
        return fit_middle(text, width_px, font_size);
    };
    let (folder, name) = text.split_at(separator + 1);
    let name_room = width_px - estimated_width(folder, font_size);
    if name_room < estimated_text_width(MIN_NAME_CHARS, font_size) {
        return fit_middle(text, width_px, font_size);
    }
    format!("{folder}{}", fit_middle(name, name_room, font_size))
}

/// The key that copies in a list: `⌘C` on the Mac, `Ctrl+C` elsewhere.
pub fn copy_key_label() -> &'static str {
    if cfg!(target_os = "macos") {
        "\u{2318}C"
    } else {
        "Ctrl+C"
    }
}

/// The key that opens a context menu when it is tapped alone: the Mac's `⌥`, `Alt` elsewhere.
pub fn menu_key_label() -> &'static str {
    if cfg!(target_os = "macos") {
        "\u{2325}"
    } else {
        "Alt"
    }
}

/// The menu key with a direction arrow behind it, as the chord table spells it: `⌥←`, `Alt+←`.
pub fn menu_key_arrow_label(arrow: char) -> String {
    if cfg!(target_os = "macos") {
        format!("{}{arrow}", menu_key_label())
    } else {
        format!("{}+{arrow}", menu_key_label())
    }
}

/// A path cut to `width_px` like [`fit_middle`], except that a file name too
/// wide for the room on its own is cut in its middle and stands without the
/// folder (`Vaillant-of…part-0.pdf`), where [`fit_middle`] would cut its front.
pub fn fit_path_or_name_middle(path: &str, width_px: f32, font_size: f32) -> String {
    if estimated_width(path, font_size) <= width_px {
        return path.to_owned();
    }
    let Some(separator) = path.rfind(['/', '\\']) else {
        return fit_middle(path, width_px, font_size);
    };
    let component = path.get(separator..).unwrap_or_default();
    let budget = width_px - estimated_width("…", font_size) - SUMMING_SLACK_PX;
    if estimated_width(component, font_size) <= budget {
        return fit_middle(path, width_px, font_size);
    }
    fit_middle(component.get(1..).unwrap_or_default(), width_px, font_size)
}

/// [`fit_keeping_folder`] counted in characters.
pub fn ellipsize_keeping_folder(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_owned();
    }
    let Some(separator) = text.rfind(['/', '\\']) else {
        return ellipsize_middle(text, max_chars);
    };
    let (folder, name) = text.split_at(separator + 1);
    let name_room = max_chars.saturating_sub(folder.chars().count());
    if name_room < MIN_NAME_CHARS {
        return ellipsize_middle(text, max_chars);
    }
    let extension = name
        .rfind('.')
        .and_then(|dot| name.get(dot..))
        .unwrap_or_default();
    let kept = name_room - 1;
    let tail = (extension.chars().count() + KEPT_BEFORE_EXTENSION as usize).min(kept.div_euclid(2));
    let head: String = name.chars().take(kept - tail).collect();
    let count = name.chars().count();
    let end: String = name.chars().skip(count.saturating_sub(tail)).collect();
    format!("{folder}{head}{ELLIPSIS}{end}")
}

/// A path cut to `max_chars` in its middle folders, so the first folders and the last one stay whole:
/// `~/Library/…/com~apple~CloudDocs`.
pub fn ellipsize_path_middle(path: &str, max_chars: usize) -> String {
    if path.chars().count() <= max_chars {
        return path.to_owned();
    }
    let Some(separator) = path.find(['/', '\\']) else {
        return ellipsize_middle(path, max_chars);
    };
    let sep = path[separator..].chars().next().unwrap_or('/');
    let trimmed = path.trim_end_matches(sep);
    let Some(last_at) = trimmed.rfind(sep) else {
        return ellipsize_middle(path, max_chars);
    };
    let last = &trimmed[last_at + 1..];
    let tail = format!("{sep}{ELLIPSIS}{sep}{last}");
    let mut lead = String::new();
    let mut kept = 0;
    for (index, part) in trimmed[..last_at].split(sep).enumerate() {
        let grown = if index == 0 {
            part.to_owned()
        } else {
            format!("{lead}{sep}{part}")
        };
        if grown.chars().count() + tail.chars().count() > max_chars {
            break;
        }
        lead = grown;
        kept += 1;
    }
    if kept == 0 || lead.is_empty() {
        return ellipsize_middle(path, max_chars);
    }
    format!("{lead}{tail}")
}

/// `~` for the home directory and what lies below it, so the card shows
/// short paths.
pub fn shown_path(path: &Path, home: &Path) -> String {
    match path.strip_prefix(home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Ok(rest) => format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display()),
        Err(_) => path.display().to_string(),
    }
}

// A failing assertion in a test is the signal, so `unwrap` belongs here; the
// lint is meant for the production paths.
#[cfg(test)]
mod tests;

#[cfg(test)]
mod local_time_tests;

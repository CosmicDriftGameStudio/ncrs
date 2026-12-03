//! The read errors page of the settings: the files Hermes could not read,
//! newest first, each with its reason and how long ago it happened. Pure view
//! over [`FilingStatus`].

use std::path::Path;
use std::time::SystemTime;

use iced::Element;
use ncrs_config::palette::Palette;
use ncrs_i18n::{Language, Msg};
use ncrs_pipeline::FailureKind;
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::setting_rows::{Group, RowButton, SettingRow};

use crate::filing_status::FilingStatus;
use crate::message::{FilingStatusMessage, Message};

/// From this many rows on, a button reads all of them again at once.
const MIN_ROWS_FOR_ALL_AT_ONCE: usize = 2;
/// The searched place of the PDF library in the notice: the middle goes, the file name at the
/// end stays.
const SEARCHED_PATH_CHARS: usize = 70;
const SECONDS_PER_MINUTE: u64 = 60;
const SECONDS_PER_HOUR: u64 = 3600;

fn send(message: FilingStatusMessage) -> Message {
    Message::FilingStatus(message)
}

/// The sections of the page: one row per file that could not be read, or one
/// row that says there are none.
pub fn groups<'a>(
    status: &FilingStatus,
    pdf_library_missing: bool,
    lang: Language,
    palette: &Palette,
) -> Vec<Group<'a, Message>> {
    let mut rows: Vec<SettingRow<'a, Message>> = status
        .errors_newest_first()
        .map(|error| {
            let mail_sender = status.mail_sender_of(&error.file);
            let mut reason = reason_of(&error.file, &error.message, lang);
            if let Some(sender) = mail_sender {
                reason.push_str(" \u{b7} ");
                reason.push_str(&ncrs_i18n::fill_template(
                    lang.text(Msg::FilingStatusFromMail),
                    &[("{sender}", sender_name(sender))],
                ));
            }
            let mut buttons = Vec::new();
            if is_stored_file(&error.file) {
                buttons.push(RowButton::new(
                    lang.text(Msg::FilingStatusShowFile),
                    Some(send(FilingStatusMessage::ErrorActivated(
                        error.file.clone(),
                    ))),
                    Tone::Secondary,
                ));
            }
            if mail_sender.is_some() {
                buttons.push(RowButton::new(
                    lang.text(Msg::FilingStatusShowMail),
                    Some(send(FilingStatusMessage::ErrorMailActivated(
                        error.file.clone(),
                    ))),
                    Tone::Secondary,
                ));
            }
            if retry_helps(&error.file, &error.message) {
                buttons.push(RowButton::new(
                    lang.text(Msg::FilingStatusProcessAgain),
                    Some(send(FilingStatusMessage::ProcessOneAgain(
                        error.file.clone(),
                    ))),
                    Tone::Secondary,
                ));
            }
            SettingRow::listed_buttons(
                file_label(&error.file),
                Some(reason),
                Some(age_label(status, error.at, lang)),
                buttons,
                palette,
            )
        })
        .collect();
    if rows.is_empty() {
        rows.push(SettingRow::adding(
            Some(
                lang.text(if pdf_library_missing {
                    Msg::FilingStatusErrorsNonePdfMissing
                } else {
                    Msg::FilingStatusErrorsNone
                })
                .to_owned(),
            ),
            None,
            Vec::new(),
        ));
    } else if status
        .errors_newest_first()
        .filter(|error| retry_helps(&error.file, &error.message))
        .count()
        >= MIN_ROWS_FOR_ALL_AT_ONCE
    {
        rows.push(SettingRow::adding_buttons(
            None,
            None,
            vec![RowButton::new(
                lang.text(Msg::FilingStatusProcessAllAgain),
                Some(send(FilingStatusMessage::ProcessAllAgain)),
                Tone::Secondary,
            )],
            palette,
        ));
    }
    vec![Group {
        intro: None,
        title: String::new(),
        rows,
    }]
}

/// The notice that the PDF library is missing, with the place it was
/// searched in.
pub fn pdf_missing_notice<'a>(
    searched: &Path,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    kit::warning_box(
        format!(
            "{}\n{}",
            lang.text(if cfg!(target_os = "macos") {
                Msg::FilingStatusPdfMissingMacos
            } else if cfg!(target_os = "windows") {
                Msg::FilingStatusPdfMissingWindows
            } else {
                Msg::FilingStatusPdfMissing
            }),
            ncrs_i18n::fill_template(
                lang.text(Msg::FilingStatusPdfSearched),
                &[(
                    "{path}",
                    &ncrs_ui_kit::format::ellipsize_middle(
                        &searched.display().to_string(),
                        SEARCHED_PATH_CHARS,
                    ),
                )],
            ),
        ),
        palette,
    )
}

/// The name of a sender without the address behind it.
fn sender_name(sender: &str) -> &str {
    sender
        .split_once(" <")
        .map_or(sender, |(name, _)| name)
        .trim()
}

/// An attachment that was never stored as a file has only its name, no folder to show.
fn is_stored_file(file: &Path) -> bool {
    file.is_absolute()
}

pub fn retry_helps(file: &Path, message: &str) -> bool {
    FailureKind::retry_helps(reason_without_path(file, message))
}

fn reason_without_path<'a>(file: &Path, message: &'a str) -> &'a str {
    message
        .strip_prefix(&format!("{}: ", file.display()))
        .unwrap_or(message)
}

fn file_label(file: &Path) -> String {
    file.file_name().map_or_else(
        || file.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// The reason of an error without the path in front of it: the file name is
/// the title of the row already.
fn reason_of(file: &Path, message: &str, lang: Language) -> String {
    let reason = reason_without_path(file, message);
    match FailureKind::of_message(reason) {
        Some(FailureKind::Stopped) => lang.text(Msg::FilingStatusReasonStopped).to_owned(),
        Some(FailureKind::NoIndex) => lang.text(Msg::FilingStatusReasonNoIndex).to_owned(),
        Some(FailureKind::NoDocument) => lang.text(Msg::FilingStatusReasonNoDocument).to_owned(),
        Some(FailureKind::Crashed) => lang.text(Msg::FilingStatusReasonCrashed).to_owned(),
        Some(FailureKind::CannotBeChecked) => {
            lang.text(Msg::FilingStatusReasonCannotBeChecked).to_owned()
        }
        None => ncrs_i18n::fill_template(
            lang.text(Msg::FilingStatusReasonOther),
            &[("{reason}", reason)],
        ),
    }
}

/// How long ago an error happened, in whole minutes or hours.
fn age_label(status: &FilingStatus, at: SystemTime, lang: Language) -> String {
    let total = status
        .taken_at()
        .duration_since(at)
        .unwrap_or_default()
        .as_secs();
    let (template, count) = if total >= SECONDS_PER_HOUR {
        (
            Msg::FilingStatusAgeHours,
            total.div_euclid(SECONDS_PER_HOUR),
        )
    } else if total >= SECONDS_PER_MINUTE {
        (
            Msg::FilingStatusAgeMinutes,
            total.div_euclid(SECONDS_PER_MINUTE),
        )
    } else {
        return lang.text(Msg::FilingStatusAgeNow).to_owned();
    };
    ncrs_i18n::fill_template(lang.text(template), &[("{count}", &count.to_string())])
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use ncrs_i18n::Language;

    use super::{is_stored_file, reason_of};

    #[test]
    fn a_bare_attachment_name_is_no_file_to_show() {
        assert!(is_stored_file(&std::env::temp_dir().join("scan.pdf")));
        assert!(!is_stored_file(Path::new("Befund.pdf")));
    }

    #[test]
    fn the_reason_leaves_out_the_path_in_front_of_it() {
        let file = Path::new("/archive/scan.pdf");
        assert_eq!(
            reason_of(file, "/archive/scan.pdf: not a PDF", Language::English),
            "This file could not be read: not a PDF"
        );
        assert_eq!(
            reason_of(file, "no text could be read", Language::English),
            "This file could not be read: no text could be read"
        );
    }
}

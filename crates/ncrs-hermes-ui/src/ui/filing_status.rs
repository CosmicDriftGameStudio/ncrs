//! The read errors page of the settings: the files Hermes could not read, in groups by reason, and
//! beside them what the file under the cursor is and what can be done about it. Pure view over
//! [`FilingStatus`].

use iced::widget::{column, container, row};
use iced::{alignment, Element, Length};
use ncrs_config::palette::Palette;
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::format::{
    self, ellipsize_end, ellipsize_middle, shown_path, size_shown, stamp_inline_of,
};
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::page_text::{bold_line, caps_label};
use ncrs_ui_kit::setting_rows::{FileGroupHead, FileLine, Group, SettingRow};
use ncrs_ui_kit::theme::{font_size, outlined, size, spacing};
use std::path::{Path, PathBuf};

use crate::filing_status::FilingStatus;
use crate::message::{FilingStatusMessage, Message};
use crate::read_errors::{ReadErrorFile, ReadErrorGroup};

/// The searched place of the PDF library in the notice: the middle goes, the file name at the
/// end stays.
const SEARCHED_PATH_CHARS: usize = 70;
/// The width the button of an action in the detail keeps, so the notes beside them line up.
const ACTION_BUTTON_WIDTH: f32 = 200.0;
/// What a list line keeps of a long name or folder; the full text is in the detail.
const NAME_CHARS: usize = 36;
const FOLDER_CHARS: usize = 40;
const KEY_ENTER: &str = "\u{21b5}";
const KEY_AGAIN: &str = "R";

fn send(message: FilingStatusMessage) -> Message {
    Message::FilingStatus(message)
}

/// The groups of the list and, for each keyed row in order, the file it stands on.
pub struct Board<'a> {
    pub groups: Vec<Group<'a, Message>>,
    pub entries: Vec<Option<ReadErrorFile>>,
}

impl std::fmt::Debug for Board<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Board")
            .field("entries", &self.entries)
            .finish_non_exhaustive()
    }
}

/// What the page shows of the app besides the status.
#[derive(Debug, Clone, Copy)]
pub struct Facts {
    pub lang: Language,
    pub pdf_library_missing: bool,
    /// The models of the second text recognition are on the disk.
    pub ocr_models_present: bool,
    pub system_reads_scans: bool,
}

fn group_title(group: ReadErrorGroup) -> Msg {
    match group {
        ReadErrorGroup::Crashed => Msg::ReadErrorsGroupCrashed,
        ReadErrorGroup::NoText => Msg::ReadErrorsGroupNoText,
        ReadErrorGroup::PasswordProtected => Msg::ReadErrorsGroupPasswordProtected,
        ReadErrorGroup::NoIndex => Msg::ReadErrorsGroupNoIndex,
        ReadErrorGroup::CannotBeChecked => Msg::ReadErrorsGroupCannotBeChecked,
        ReadErrorGroup::NoDocument => Msg::ReadErrorsGroupNoDocument,
        ReadErrorGroup::Stopped => Msg::ReadErrorsGroupStopped,
        ReadErrorGroup::Other => Msg::ReadErrorsGroupOther,
        ReadErrorGroup::Excluded => Msg::ReadErrorsGroupExcluded,
    }
}

fn group_sentence(group: ReadErrorGroup) -> Msg {
    match group {
        ReadErrorGroup::Crashed => Msg::ReadErrorsSentenceCrashed,
        ReadErrorGroup::NoText => Msg::ReadErrorsSentenceNoText,
        ReadErrorGroup::PasswordProtected => Msg::ReadErrorsSentencePasswordProtected,
        ReadErrorGroup::NoIndex => Msg::ReadErrorsSentenceNoIndex,
        ReadErrorGroup::CannotBeChecked => Msg::ReadErrorsSentenceCannotBeChecked,
        ReadErrorGroup::NoDocument => Msg::ReadErrorsSentenceNoDocument,
        ReadErrorGroup::Stopped => Msg::ReadErrorsSentenceStopped,
        ReadErrorGroup::Other => Msg::ReadErrorsSentenceOther,
        ReadErrorGroup::Excluded => Msg::ReadErrorsSentenceExcluded,
    }
}

/// The grey sentence under the reason: what to do about it, where there is something.
fn group_next_step(group: ReadErrorGroup, facts: &Facts) -> Option<String> {
    let lang = facts.lang;
    let plain = |msg: Msg| Some(lang.text(msg).to_owned());
    match group {
        ReadErrorGroup::Crashed | ReadErrorGroup::PasswordProtected | ReadErrorGroup::Excluded => {
            None
        }
        ReadErrorGroup::NoText if facts.ocr_models_present => None,
        ReadErrorGroup::NoText => Some(format!(
            "{} {}",
            lang.text(if facts.system_reads_scans {
                Msg::SettingsIndexRowOcrFallbackNote
            } else {
                Msg::SettingsIndexRowOcrFallbackNoteOther
            }),
            lang.text(Msg::ReadErrorsNextNoText)
        )),
        ReadErrorGroup::NoIndex => plain(Msg::ReadErrorsNextNoIndex),
        ReadErrorGroup::CannotBeChecked | ReadErrorGroup::Stopped => {
            plain(Msg::ReadErrorsNextRetry)
        }
        ReadErrorGroup::NoDocument => plain(Msg::ReadErrorsNextNoDocument),
        ReadErrorGroup::Other => plain(Msg::ReadErrorsNextOther),
    }
}

fn group_detail_sentence(group: ReadErrorGroup) -> Msg {
    match group {
        ReadErrorGroup::Crashed => Msg::ReadErrorsDetailCrashed,
        ReadErrorGroup::NoText => Msg::ReadErrorsDetailNoText,
        ReadErrorGroup::PasswordProtected => Msg::ReadErrorsSentencePasswordProtected,
        ReadErrorGroup::NoIndex => Msg::ReadErrorsDetailNoIndex,
        ReadErrorGroup::CannotBeChecked => Msg::ReadErrorsDetailCannotBeChecked,
        ReadErrorGroup::NoDocument => Msg::ReadErrorsDetailNoDocument,
        ReadErrorGroup::Stopped => Msg::ReadErrorsDetailStopped,
        ReadErrorGroup::Other => Msg::ReadErrorsDetailOther,
        ReadErrorGroup::Excluded => Msg::ReadErrorsDetailExcluded,
    }
}

fn group_button<M: Clone>(
    group: ReadErrorGroup,
    files: &[&ReadErrorFile],
    facts: &Facts,
    wrap: impl Fn(FilingStatusMessage) -> M,
) -> Option<(String, M)> {
    let lang = facts.lang;
    let count = files.len().to_string();
    if group == ReadErrorGroup::NoText && !facts.ocr_models_present {
        return Some((
            lang.text(if facts.system_reads_scans {
                Msg::ReadErrorsLoadOcr
            } else {
                Msg::ReadErrorsLoadOcrOther
            })
            .to_owned(),
            wrap(FilingStatusMessage::LoadOcrModels),
        ));
    }
    if group.offers_exclusion() {
        let label = match files.len() {
            1 => lang.text(Msg::ReadErrorsExclude).to_owned(),
            2 => lang.text(Msg::ReadErrorsExcludeBoth).to_owned(),
            _ => fill_template(
                lang.text(Msg::ReadErrorsExcludeGroup),
                &[("{count}", &count)],
            ),
        };
        let paths = files.iter().map(|listed| listed.file.clone()).collect();
        return Some((label, wrap(FilingStatusMessage::ExcludeFiles(paths))));
    }
    group.retry_helps().then(|| {
        let label = match files.len() {
            1 => lang.text(Msg::FilingStatusProcessAgain).to_owned(),
            2 => lang.text(Msg::ReadErrorsReadAgainBoth).to_owned(),
            _ => fill_template(
                lang.text(Msg::ReadErrorsGroupReadAgain),
                &[("{count}", &count)],
            ),
        };
        (label, wrap(FilingStatusMessage::ProcessGroupAgain(group)))
    })
}

/// The folder of a stored file; for a mail attachment that is no file yet, the mail it came with.
fn place_of(file: &Path, status: &FilingStatus, home: &Path, lang: Language) -> String {
    if is_stored_file(file) {
        return file
            .parent()
            .map_or_else(String::new, |folder| shown_path(folder, home));
    }
    match status.mail_sender_of(file) {
        Some(sender) => fill_template(
            lang.text(Msg::ReadErrorsPlaceMailFrom),
            &[("{sender}", sender)],
        ),
        None => lang.text(Msg::ReadErrorsPlaceMailAttachment).to_owned(),
    }
}

fn file_name_of(file: &Path) -> String {
    file.file_name().map_or_else(
        || file.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// The rows of the page: the summary with the button for all, the column titles, and every group
/// with its sentence and, when it is open, its files.
pub fn board<'a>(
    status: &FilingStatus,
    facts: &Facts,
    home: &Path,
    palette: &Palette,
) -> Board<'a> {
    let lang = facts.lang;
    let files = status.read_error_files();
    let failed: Vec<&ReadErrorFile> = files
        .iter()
        .filter(|listed| listed.group != ReadErrorGroup::Excluded)
        .collect();
    if files.is_empty() {
        let none = if facts.pdf_library_missing {
            Msg::FilingStatusErrorsNonePdfMissing
        } else {
            Msg::FilingStatusErrorsNone
        };
        return Board {
            groups: vec![Group {
                intro: None,
                title: String::new(),
                rows: vec![SettingRow::adding(
                    Some(lang.text(none).to_owned()),
                    None,
                    Vec::new(),
                )],
            }],
            entries: Vec::new(),
        };
    }
    let mut rows: Vec<SettingRow<'a, Message>> = Vec::new();
    let mut entries: Vec<Option<ReadErrorFile>> = Vec::new();
    let mut summary_rows: Vec<SettingRow<'a, Message>> = Vec::new();
    if !failed.is_empty() {
        let in_read_all = failed
            .iter()
            .filter(|listed| listed.group.is_in_read_all())
            .count();
        let counted = fill_template(
            lang.text(if failed.len() == 1 {
                Msg::ReadErrorsSummaryOne
            } else {
                Msg::ReadErrorsSummaryOther
            }),
            &[("{count}", &failed.len().to_string())],
        );
        let mut rest = lang.text(Msg::ReadErrorsSummarySorted).to_owned();
        if in_read_all > 0 {
            rest.push_str(&fill_template(
                lang.text(Msg::ReadErrorsSummaryRetry),
                &[("{count}", &in_read_all.to_string())],
            ));
        }
        let button = (in_read_all > 1).then(|| {
            (
                fill_template(
                    lang.text(Msg::ReadErrorsReadAll),
                    &[("{count}", &in_read_all.to_string())],
                ),
                send(FilingStatusMessage::ProcessAllAgain),
            )
        });
        let keyed = button.is_some();
        summary_rows.push(SettingRow::file_summary(counted, rest, button, palette));
        if keyed {
            entries.push(None);
        }
    }
    rows.push(SettingRow::file_list_head(
        [
            lang.text(Msg::ReadErrorsColumnFile).to_owned(),
            lang.text(Msg::ReadErrorsColumnFolder).to_owned(),
            lang.text(Msg::ReadErrorsColumnSince).to_owned(),
            lang.text(Msg::ReadErrorsColumnTries).to_owned(),
        ],
        palette,
    ));
    let mut first_group = true;
    for group in ReadErrorGroup::ALL {
        let members: Vec<&ReadErrorFile> = files
            .iter()
            .filter(|listed| listed.group == group)
            .collect();
        if members.is_empty() {
            continue;
        }
        let by_default = first_group && !status.read_errors().folded_by_user();
        first_group = false;
        let is_open = by_default || status.read_errors().is_open(group);
        rows.push(SettingRow::file_group_head(
            FileGroupHead {
                is_open,
                title: lang.text(group_title(group)).to_owned(),
                count: members.len().to_string(),
                button: group_button(group, &members, facts, send),
                toggle: send(FilingStatusMessage::ToggleGroup(group)),
                open: send(FilingStatusMessage::OpenGroup(group)),
                close: send(FilingStatusMessage::CloseGroup(group)),
            },
            palette,
        ));
        entries.push(None);
        rows.push(SettingRow::file_group_note(
            lang.text(group_sentence(group)).to_owned(),
            group_next_step(group, facts),
            palette,
        ));
        if !is_open {
            continue;
        }
        for listed in members {
            rows.push(SettingRow::file_line(
                FileLine {
                    name: ellipsize_end(&file_name_of(&listed.file), NAME_CHARS),
                    folder: ellipsize_middle(
                        &place_of(&listed.file, status, home, lang),
                        FOLDER_CHARS,
                    ),
                    since: stamp_inline_of(listed.at, status.taken_at(), lang),
                    tries: if listed.attempts > 0 {
                        listed.attempts.to_string()
                    } else {
                        String::new()
                    },
                    marked: status.read_errors().is_marked(&listed.file),
                },
                send(FilingStatusMessage::ErrorActivated(listed.file.clone())),
                send(FilingStatusMessage::Mark(listed.file.clone())),
                palette,
            ));
            entries.push(Some(listed.clone()));
        }
    }
    let mut groups = Vec::new();
    if !summary_rows.is_empty() {
        groups.push(Group {
            intro: None,
            title: String::new(),
            rows: summary_rows,
        });
    }
    groups.push(Group {
        intro: None,
        title: String::new(),
        rows,
    });
    Board { groups, entries }
}

/// The files an action of the pane is for: all marked ones when the file is one of them.
pub fn targets_of(status: &FilingStatus, file: &Path) -> Vec<PathBuf> {
    let marked = status.read_errors().marked();
    if !marked.contains(file) {
        return vec![file.to_path_buf()];
    }
    status
        .read_error_files()
        .into_iter()
        .filter(|listed| marked.contains(&listed.file))
        .map(|listed| listed.file)
        .collect()
}

fn with_count(label: &str, count: usize) -> String {
    if count > 1 {
        format!("{label} ({count})")
    } else {
        label.to_owned()
    }
}

fn action<'a>(
    button: Element<'a, Message>,
    note: Msg,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    row![
        container(button).width(Length::Fixed(ACTION_BUTTON_WIDTH)),
        kit::paragraph(lang.text(note), palette),
    ]
    .spacing(spacing::L)
    .align_y(alignment::Vertical::Top)
    .into()
}

/// The pane beside the list for the file under the cursor.
pub fn detail<'a>(
    status: &FilingStatus,
    entry: Option<&ReadErrorFile>,
    facts: &Facts,
    home: &Path,
    palette: &Palette,
) -> Element<'a, Message> {
    let lang = facts.lang;
    let Some(listed) = entry else {
        return container(kit::dim(lang.text(Msg::ReadErrorsDetailHint), palette))
            .width(Length::Fixed(size::LIST_DETAIL))
            .into();
    };
    let head_word = if listed.group == ReadErrorGroup::Excluded {
        Msg::ReadErrorsDetailExcludedHead
    } else {
        Msg::ReadErrorsDetailHead
    };
    let mut place = place_of(&listed.file, status, home, lang);
    if let Some(bytes) = listed.size {
        let size = size_shown(bytes, lang);
        place = if place.is_empty() {
            size
        } else {
            format!("{place} \u{b7} {size}")
        };
    }
    let mut body = column![
        caps_label(lang.text(head_word), palette.dim_text),
        bold_line(file_name_of(&listed.file), font_size::BODY, palette.text),
    ]
    .spacing(spacing::L);
    if !place.is_empty() {
        body = body.push(kit::dim(place, palette));
    }
    body = body.push(kit::paragraph(
        lang.text(group_detail_sentence(listed.group)),
        palette,
    ));
    if listed.attempts > 0 {
        let when = stamp_inline_of(listed.at, status.taken_at(), lang);
        body = body.push(if listed.attempts == 1 {
            kit::paragraph(
                fill_template(lang.text(Msg::ReadErrorsTriesOnce), &[("{when}", &when)]),
                palette,
            )
        } else {
            let template = fill_template(lang.text(Msg::ReadErrorsTries), &[("{when}", &when)]);
            let (before, after) = template.split_once("{count}").unwrap_or((&template, ""));
            kit::paragraph_with_bold(
                before.to_owned(),
                listed.attempts.to_string(),
                after.to_owned(),
                palette,
            )
        });
    }
    body = body.push(caps_label(
        lang.text(Msg::ReadErrorsDoHead),
        palette.dim_text,
    ));
    let targets = targets_of(status, &listed.file);
    let file = listed.file.clone();
    if is_stored_file(&file) {
        body = body.push(action(
            kit::key_button(
                lang.text(Msg::FilingStatusShowFile),
                KEY_ENTER,
                Some(send(FilingStatusMessage::ErrorActivated(file.clone()))),
                Tone::Secondary,
                palette,
            ),
            Msg::ReadErrorsNoteShow,
            lang,
            palette,
        ));
    }
    if status.mail_sender_of(&file).is_some() {
        body = body.push(action(
            kit::button(
                lang.text(Msg::FilingStatusShowMail),
                Some(send(FilingStatusMessage::ErrorMailActivated(file.clone()))),
                Tone::Secondary,
                palette,
            ),
            Msg::ReadErrorsNoteMail,
            lang,
            palette,
        ));
    }
    if listed.group.retry_helps() {
        body = body.push(action(
            kit::key_button(
                &with_count(lang.text(Msg::FilingStatusProcessAgain), targets.len()),
                KEY_AGAIN,
                Some(send(FilingStatusMessage::ProcessFilesAgain(
                    targets.clone(),
                ))),
                Tone::Secondary,
                palette,
            ),
            Msg::ReadErrorsNoteAgain,
            lang,
            palette,
        ));
    }
    if listed.group == ReadErrorGroup::Excluded {
        body = body.push(action(
            kit::button(
                lang.text(Msg::ReadErrorsInclude),
                Some(send(FilingStatusMessage::IncludeFile(file.clone()))),
                Tone::Secondary,
                palette,
            ),
            Msg::ReadErrorsNoteInclude,
            lang,
            palette,
        ));
    } else {
        body = body.push(action(
            kit::button(
                &with_count(lang.text(Msg::ReadErrorsExclude), targets.len()),
                Some(send(FilingStatusMessage::ExcludeFiles(targets))),
                Tone::Secondary,
                palette,
            ),
            Msg::ReadErrorsNoteExclude,
            lang,
            palette,
        ));
    }
    if let Some(reason) = &listed.message {
        let folded = status.read_errors().technical_folded();
        body = body.push(kit::fold_head(
            lang.text(Msg::ReadErrorsTechnicalHead).to_owned(),
            !folded,
            send(FilingStatusMessage::ToggleTechnical),
            palette,
        ));
        if !folded {
            body = body.push(
                row![
                    container(kit::paragraph(
                        format!("{}: {reason}", file.display()),
                        palette
                    ))
                    .width(Length::Fill),
                    kit::key_button(
                        lang.text(Msg::ReadErrorsCopy),
                        format::copy_key_label(),
                        Some(send(FilingStatusMessage::CopyReason(file))),
                        Tone::Secondary,
                        palette,
                    ),
                ]
                .spacing(spacing::L)
                .align_y(alignment::Vertical::Top),
            );
        }
    }
    container(body)
        .padding(spacing::XL)
        .width(Length::Fixed(size::LIST_DETAIL))
        .style(outlined(palette))
        .into()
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
            fill_template(
                lang.text(Msg::FilingStatusPdfSearched),
                &[(
                    "{path}",
                    &ellipsize_middle(&searched.display().to_string(), SEARCHED_PATH_CHARS),
                )],
            ),
        ),
        palette,
    )
}

/// An attachment that was never stored as a file has only its name, no folder to show.
pub fn is_stored_file(file: &Path) -> bool {
    file.is_absolute()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::is_stored_file;

    #[test]
    fn a_bare_attachment_name_is_no_file_to_show() {
        assert!(is_stored_file(&std::env::temp_dir().join("scan.pdf")));
        assert!(!is_stored_file(Path::new("Befund.pdf")));
    }
}

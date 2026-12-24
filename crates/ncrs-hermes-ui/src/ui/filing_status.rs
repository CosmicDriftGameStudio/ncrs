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
use ncrs_ui_kit::page::list_model::Stop;
use ncrs_ui_kit::page::list_page::{MenuItem, PageMessage};
use ncrs_ui_kit::page_text::{bold_line, caps_label};
use ncrs_ui_kit::setting_rows::{FileGroupHead, FileLine, SettingRow};
use ncrs_ui_kit::theme::{font_size, outlined, size, spacing};
use std::path::{Path, PathBuf};

use crate::filing_status::FilingStatus;
use crate::message::{FilingStatusMessage, Message};
use crate::page_list::{entry, heard, Board, BoardLine, Item, Line, PageList};
use crate::read_errors::{ReadErrorFile, ReadErrorGroup};

/// The searched place of the PDF library in the notice: the middle goes, the file name at the
/// end stays.
const SEARCHED_PATH_CHARS: usize = 70;
/// The width the button of an action in the detail keeps, so the notes beside them line up.
const ACTION_BUTTON_WIDTH: f32 = 200.0;
/// What a list line keeps of a long name or folder; the full text is in the detail.
const NAME_CHARS: usize = 36;
const FOLDER_CHARS: usize = 40;
const KEY_AGAIN: &str = "R";

fn send(message: FilingStatusMessage) -> Message {
    Message::FilingStatus(message)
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

fn group_button(
    group: ReadErrorGroup,
    files: &[&ReadErrorFile],
    facts: &Facts,
) -> Option<(String, Message)> {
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
            send(FilingStatusMessage::LoadOcrModels),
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
        return Some((label, send(FilingStatusMessage::ExcludeFiles(paths))));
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
        (label, send(FilingStatusMessage::ProcessGroupAgain(group)))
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
    list: &PageList,
    facts: &Facts,
    home: &Path,
    palette: &Palette,
) -> Board<'a> {
    let lang = facts.lang;
    let mut board = Board::default();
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
        let row = SettingRow::adding(Some(lang.text(none).to_owned()), None, Vec::new());
        board.push(None, String::new(), vec![Item::plain(row)]);
        return board;
    }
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
        let line = button.as_ref().map(|(_, read_all)| {
            BoardLine::row(Line::ErrorSummary, 0).enter(Some(read_all.clone()))
        });
        let row = SettingRow::file_summary(counted, rest, button, palette);
        board.push(None, String::new(), vec![Item { row, line }]);
    }
    let mut items = vec![Item::plain(SettingRow::file_list_head(
        [
            lang.text(Msg::ReadErrorsColumnFile).to_owned(),
            lang.text(Msg::ReadErrorsColumnFolder).to_owned(),
            lang.text(Msg::ReadErrorsColumnSince).to_owned(),
            lang.text(Msg::ReadErrorsColumnTries).to_owned(),
        ],
        palette,
    ))];
    let first = status.first_group(&files);
    // Counted once for the page: per row it would make every key press quadratic.
    let marked = marked_files(&files, list).len();
    for group in ReadErrorGroup::ALL {
        let members: Vec<&ReadErrorFile> = files
            .iter()
            .filter(|listed| listed.group == group)
            .collect();
        if members.is_empty() {
            continue;
        }
        let line = Line::ErrorGroup(group);
        let is_open = list.list().is_open(&line, first == Some(group));
        let button = group_button(group, &members, facts);
        let menu = button
            .clone()
            .map(|(label, message)| entry(label, "", Some(message)));
        let fold = heard(PageMessage::Folded(line.clone()));
        let row = SettingRow::file_group_head(
            FileGroupHead {
                is_open,
                title: lang.text(group_title(group)).to_owned(),
                count: members.len().to_string(),
                button,
                toggle: fold,
            },
            palette,
        );
        let head = BoardLine::head(line, 0, is_open).menu(vec![menu.into_iter().collect()]);
        items.push(Item::of(row, head));
        items.push(Item::plain(SettingRow::file_group_note(
            lang.text(group_sentence(group)).to_owned(),
            group_next_step(group, facts),
            palette,
        )));
        if !is_open {
            continue;
        }
        for listed in members {
            let file_line = BoardLine::markable(Line::ErrorFile(listed.file.clone()), 1);
            let is_marked = list.list().is_on(&file_line.stop) == Some(true);
            let together = if is_marked { marked } else { 1 };
            let file_row = SettingRow::file_line(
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
                    marked: is_marked,
                },
                heard(PageMessage::Pressed(file_line.stop.key.clone())),
                heard(PageMessage::Ticked(file_line.stop.key.clone())),
                palette,
            );
            let actions = file_actions(status, together, listed, lang);
            let shown = actions.iter().find(|action| action.shows);
            let reachable = file_line
                .enter(shown.map(|action| action.message.clone()))
                .menu(file_menu(&actions, listed));
            items.push(Item::of(file_row, reachable));
        }
    }
    board.push(None, String::new(), items);
    board
}

/// One thing that can be done about a file: a button of the pane and an entry of the menu.
struct FileAction {
    label: String,
    key: &'static str,
    message: Message,
    note: Msg,
    /// It shows the file or its mail, as Enter does.
    shows: bool,
}

/// `together` is how many files an action takes: all marked ones when this file is one of them.
fn file_actions(
    status: &FilingStatus,
    together: usize,
    listed: &ReadErrorFile,
    lang: Language,
) -> Vec<FileAction> {
    let file = &listed.file;
    // Several are named and not listed: every row would carry a copy of all of them.
    let several = together > 1;
    let action = |label: String, key, message, note, shows| FileAction {
        label,
        key,
        message: send(message),
        note,
        shows,
    };
    let mut actions = Vec::new();
    if is_stored_file(file) {
        actions.push(action(
            lang.text(Msg::FilingStatusShowFile).to_owned(),
            kit::ENTER_KEY,
            FilingStatusMessage::ErrorActivated(file.clone()),
            Msg::ReadErrorsNoteShow,
            true,
        ));
    }
    if status.mail_sender_of(file).is_some() {
        actions.push(action(
            lang.text(Msg::FilingStatusShowMail).to_owned(),
            "",
            FilingStatusMessage::ErrorMailActivated(file.clone()),
            Msg::ReadErrorsNoteMail,
            true,
        ));
    }
    if listed.group.retry_helps() {
        actions.push(action(
            with_count(lang.text(Msg::FilingStatusProcessAgain), together),
            KEY_AGAIN,
            if several {
                FilingStatusMessage::ProcessMarkedAgain
            } else {
                FilingStatusMessage::ProcessFilesAgain(vec![file.clone()])
            },
            Msg::ReadErrorsNoteAgain,
            false,
        ));
    }
    actions.push(if listed.group == ReadErrorGroup::Excluded {
        action(
            lang.text(Msg::ReadErrorsInclude).to_owned(),
            "",
            FilingStatusMessage::IncludeFile(file.clone()),
            Msg::ReadErrorsNoteInclude,
            false,
        )
    } else {
        action(
            with_count(lang.text(Msg::ReadErrorsExclude), together),
            "",
            if several {
                FilingStatusMessage::ExcludeMarked
            } else {
                FilingStatusMessage::ExcludeFiles(vec![file.clone()])
            },
            Msg::ReadErrorsNoteExclude,
            false,
        )
    });
    actions
}

/// Leaving the file out, or taking it back in, stands apart from what only looks at it.
fn file_menu(actions: &[FileAction], listed: &ReadErrorFile) -> Vec<Vec<MenuItem<Message>>> {
    let shown = |action: &FileAction| {
        entry(
            action.label.clone(),
            action.key,
            Some(action.message.clone()),
        )
    };
    let Some((leave_out, others)) = actions.split_last() else {
        return Vec::new();
    };
    let copy = listed.message.is_some().then(|| {
        let copied = send(FilingStatusMessage::CopyReason(listed.file.clone()));
        entry(Msg::ReadErrorsCopy, format::copy_key_label(), Some(copied))
    });
    vec![
        others.iter().map(shown).chain(copy).collect(),
        vec![shown(leave_out)],
    ]
}

fn is_marked(list: &PageList, file: &Path) -> bool {
    let stop = Stop::row(Line::ErrorFile(file.to_path_buf()), 1, Some(false));
    list.list().is_on(&stop) == Some(true)
}

/// The marked files of the page, in its order.
pub fn marked_files(files: &[ReadErrorFile], list: &PageList) -> Vec<PathBuf> {
    let paths = files.iter().map(|listed| &listed.file);
    paths
        .filter(|path| is_marked(list, path))
        .cloned()
        .collect()
}

/// The files an action of the pane is for: all marked ones when the file is one of them.
pub fn targets_of(status: &FilingStatus, list: &PageList, file: &Path) -> Vec<PathBuf> {
    if !is_marked(list, file) {
        return vec![file.to_path_buf()];
    }
    marked_files(&status.read_error_files(), list)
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
    (status, list): (&FilingStatus, &PageList),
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
    let together = if is_marked(list, &listed.file) {
        marked_files(&status.read_error_files(), list).len()
    } else {
        1
    };
    for offered in file_actions(status, together, listed, lang) {
        let send = Some(offered.message);
        let button = if offered.key.is_empty() {
            kit::button(&offered.label, send, Tone::Secondary, palette)
        } else {
            kit::key_button(&offered.label, offered.key, send, Tone::Secondary, palette)
        };
        body = body.push(action(button, offered.note, lang, palette));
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
                        format!("{}: {reason}", listed.file.display()),
                        palette
                    ))
                    .width(Length::Fill),
                    kit::key_button(
                        lang.text(Msg::ReadErrorsCopy),
                        format::copy_key_label(),
                        Some(send(FilingStatusMessage::CopyReason(listed.file.clone(),))),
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

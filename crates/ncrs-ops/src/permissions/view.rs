//! The permissions dialog.

use iced::widget::{column, row};
use iced::{Element, Size};

use ncrs_fs::permissions::{ForFiles, ForFolders};
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::frame::{DialogSize, Frame, KeyHints};
use ncrs_ui_kit::info_card::info_card;
use ncrs_ui_kit::kit::{self, Check, Tone};
use ncrs_ui_kit::palette::Palette;
use ncrs_ui_kit::permission_grid::{self, Grid, Titled};
use ncrs_ui_kit::theme::spacing;

use super::summary::SummaryText;
use super::{PermissionsDialog, READ_ONLY, SETGID, SETUID, STICKY};
use crate::delete::{CANCEL_FOCUS, CONFIRM_FOCUS};
use crate::message::{OpsMessage, PermissionsMessage};

/// The id of the octal field.
pub const OCTAL_FIELD_ID: &str = "permissions-octal";

fn send(message: PermissionsMessage) -> OpsMessage {
    OpsMessage::Permissions(message)
}

/// `focus` is the button Enter would press.
pub fn view<'a>(
    dialog: &PermissionsDialog,
    focus: usize,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Element<'a, OpsMessage> {
    let summary = dialog.summary(lang);
    let mut body = column![].spacing(spacing::LINE_GAP);
    body = if dialog.is_windows() {
        body.push(permission_grid::labelled_box(
            lang.text(Msg::PermissionsWindowsReadOnly),
            dialog.state(READ_ONLY),
            send(PermissionsMessage::Toggle(READ_ONLY)),
            palette,
        ))
        .push(kit::dim(lang.text(Msg::PermissionsWindowsNote), palette))
    } else {
        let flat_summary = summary.as_ref().filter(|_| !dialog.is_recursive());
        rights(body, dialog, flat_summary, lang, palette)
    };
    if dialog.has_folder() {
        body = body.push(contents(dialog, lang, palette));
    }
    if let Some(text) = summary.as_ref().filter(|_| dialog.is_recursive()) {
        body = body.push(summary_box(text, dialog, lang, palette));
    }

    let confirm_message = dialog
        .octal_is_valid()
        .then(|| send(PermissionsMessage::Confirm));
    let confirm_label = dialog.apply_label(lang);
    let cancel_message = Some(send(PermissionsMessage::Cancel));
    let cancel_label = lang.text(Msg::DialogCancel);
    let cancel = if focus == CANCEL_FOCUS {
        kit::enter_button(cancel_label, cancel_message, Tone::Primary, palette)
    } else {
        kit::button(cancel_label, cancel_message, Tone::Secondary, palette)
    };
    let confirm = if focus == CONFIRM_FOCUS {
        kit::enter_button(&confirm_label, confirm_message, Tone::Primary, palette)
    } else {
        kit::button(&confirm_label, confirm_message, Tone::Secondary, palette)
    };

    Frame::new(
        dialog.title(lang),
        body,
        DialogSize::Wide,
        window,
        lang,
        palette,
    )
    .buttons(vec![cancel, confirm])
    .on_close(send(PermissionsMessage::Cancel))
    .hints(KeyHints {
        enter: !dialog.is_recursive(),
        tab: true,
    })
    .into_element()
}

/// The summary of what Apply does, in a box.
fn summary_box<'a>(
    text: &SummaryText,
    dialog: &PermissionsDialog,
    lang: Language,
    palette: &Palette,
) -> Element<'a, OpsMessage> {
    let mut lines: Vec<Element<'a, OpsMessage>> = text
        .lines
        .iter()
        .map(|line| kit::dim(line.clone(), palette))
        .collect();
    if let Some(foreign) = &text.foreign {
        lines.push(kit::warning_line(foreign.clone(), palette));
    }
    if let Some(places) = &text.places {
        lines.push(kit::disclosure(
            lang.text(Msg::PermissionsSummaryWhich),
            dialog.foreign_open(),
            send(PermissionsMessage::ToggleForeign),
            palette,
        ));
        if dialog.foreign_open() {
            lines.push(kit::dim(places.clone(), palette));
        }
    }
    if text.irreversible {
        lines.push(kit::paragraph(
            lang.text(Msg::PermissionsSummaryIrreversible),
            palette,
        ));
    }
    info_card(&text.head, None, lines, palette)
}

/// The grid, the ready-made choices, the octal line, the summary and the
/// folded extra bits.
fn rights<'a>(
    mut body: iced::widget::Column<'a, OpsMessage>,
    dialog: &PermissionsDialog,
    summary: Option<&SummaryText>,
    lang: Language,
    palette: &Palette,
) -> iced::widget::Column<'a, OpsMessage> {
    let state = |row: usize, column: usize| dialog.state(row * 3 + column);
    let owner_hint = dialog.owner_hint(lang);
    let group_hint = dialog.group_hint(lang);
    let execute_hint = if dialog.has_folder() {
        Msg::PermissionsExecuteHintFolder
    } else {
        Msg::PermissionsExecuteHint
    };
    let shown = Grid {
        headings: [
            Titled {
                text: lang.text(Msg::PermissionsRead),
                hint: lang.text(Msg::PermissionsReadHint),
            },
            Titled {
                text: lang.text(Msg::PermissionsWrite),
                hint: lang.text(Msg::PermissionsWriteHint),
            },
            Titled {
                text: lang.text(Msg::PermissionsExecute),
                hint: lang.text(execute_hint),
            },
        ],
        labels: [
            Titled {
                text: lang.text(Msg::PermissionsRowOwner),
                hint: &owner_hint,
            },
            Titled {
                text: lang.text(Msg::PermissionsRowGroup),
                hint: &group_hint,
            },
            Titled {
                text: lang.text(Msg::PermissionsRowOthers),
                hint: lang.text(Msg::PermissionsOthersHint),
            },
        ],
        states: [0, 1, 2].map(|row| [0, 1, 2].map(|column| state(row, column))),
    };
    let grid = permission_grid::grid(
        &shown,
        |row, column| send(PermissionsMessage::Toggle(row * 3 + column)),
        palette,
    );
    body = body.push(grid);
    let count = dialog.paths().len().to_string();
    if dialog.has_mixed_box() {
        body = body.push(kit::dim(
            fill_template(
                lang.text(Msg::PermissionsDashAndClickNote),
                &[("{count}", &count)],
            ),
            palette,
        ));
    }
    let presets = dialog.presets();
    if !presets.is_empty() {
        let mut buttons = row![].spacing(spacing::LINE_GAP);
        for (label, mode) in presets {
            buttons = buttons.push(kit::button(
                &fill_template(lang.text(*label), &[("{mode}", &format!("{mode:03o}"))]),
                Some(send(PermissionsMessage::Preset(*mode))),
                Tone::Secondary,
                palette,
            ));
        }
        body = body.push(permission_grid::labelled_row(
            lang.text(Msg::PermissionsTypical),
            buttons.into(),
            palette,
        ));
    }
    let octal_text = dialog.octal_text();
    let symbolic = dialog.symbolic().unwrap_or_default();
    let mixed_note = fill_template(
        lang.text(Msg::PermissionsOctalNoteMixed),
        &[("{count}", &count)],
    );
    body = body.push(permission_grid::octal_row(
        &permission_grid::OctalTexts {
            label: Titled {
                text: lang.text(Msg::PermissionsOctal),
                hint: lang.text(Msg::PermissionsOctalHint),
            },
            value: &octal_text,
            placeholder: lang.text(Msg::PermissionsDiffers),
            symbolic: &symbolic,
            note: if dialog.has_mixed_box() {
                &mixed_note
            } else {
                ""
            },
        },
        OCTAL_FIELD_ID,
        |text| send(PermissionsMessage::OctalInput(text)),
        send(PermissionsMessage::Submit),
        palette,
    ));
    if let Some(text) = summary {
        body = body.push(summary_box(text, dialog, lang, palette));
    }

    body = body.push(kit::disclosure(
        lang.text(Msg::PermissionsAdvanced),
        dialog.advanced_open(),
        send(PermissionsMessage::ToggleAdvanced),
        palette,
    ));
    if dialog.advanced_open() {
        let special = |label: Msg, note: Msg, index: usize| {
            row![
                permission_grid::labelled_box(
                    lang.text(label),
                    dialog.state(index),
                    send(PermissionsMessage::Toggle(index)),
                    palette,
                ),
                kit::dim(lang.text(note), palette),
            ]
            .spacing(spacing::XL)
        };
        body = body
            .push(kit::dim(lang.text(Msg::PermissionsAdvancedNote), palette))
            .push(special(
                Msg::PermissionsSetuid,
                Msg::PermissionsSetuidNote,
                SETUID,
            ))
            .push(special(
                Msg::PermissionsSetgid,
                Msg::PermissionsSetgidNote,
                SETGID,
            ))
            .push(special(
                Msg::PermissionsSticky,
                Msg::PermissionsStickyNote,
                STICKY,
            ));
    }
    body
}

/// The switch for the contents of the folders and, when it is on, what
/// happens to the files and the folders in them.
fn contents<'a>(
    dialog: &PermissionsDialog,
    lang: Language,
    palette: &Palette,
) -> Element<'a, OpsMessage> {
    let check = if dialog.contents() {
        Check::On
    } else {
        Check::Off
    };
    let mut block = column![
        kit::divider(palette),
        permission_grid::labelled_box(
            lang.text(Msg::PermissionsApplyToContents),
            check,
            send(PermissionsMessage::ToggleContents),
            palette,
        )
    ]
    .spacing(spacing::LINE_GAP);
    if dialog.contents() {
        let files = [
            (Msg::PermissionsChoiceAsAbove, ForFiles::AsAbove),
            (
                Msg::PermissionsChoiceWithoutExecute,
                ForFiles::WithoutExecute,
            ),
            (Msg::PermissionsChoiceUnchanged, ForFiles::Unchanged),
        ];
        let file_options: Vec<(&str, OpsMessage)> = files
            .iter()
            .map(|(label, choice)| {
                (
                    lang.text(*label),
                    send(PermissionsMessage::SetForFiles(*choice)),
                )
            })
            .collect();
        let file_selected = files
            .iter()
            .position(|(_, choice)| *choice == dialog.for_files())
            .unwrap_or_default();
        let folders = [
            (Msg::PermissionsChoiceAsAbove, ForFolders::AsAbove),
            (Msg::PermissionsChoiceUnchanged, ForFolders::Unchanged),
        ];
        let folder_options: Vec<(&str, OpsMessage)> = folders
            .iter()
            .map(|(label, choice)| {
                (
                    lang.text(*label),
                    send(PermissionsMessage::SetForFolders(*choice)),
                )
            })
            .collect();
        let folder_selected = folders
            .iter()
            .position(|(_, choice)| *choice == dialog.for_folders())
            .unwrap_or_default();
        let (folders_effect, folders_warn) = dialog.folders_effect(lang);
        let folders_note: Element<'a, OpsMessage> = if folders_warn {
            kit::warning_line(folders_effect, palette)
        } else {
            kit::dim(folders_effect, palette)
        };
        block = block
            .push(kit::dim(dialog.contents_line(lang), palette))
            .push(permission_grid::labelled_row(
                lang.text(Msg::PermissionsRowFiles),
                column![
                    kit::segmented(&file_options, file_selected, true, palette),
                    kit::dim(dialog.files_effect(lang), palette),
                ]
                .spacing(spacing::LINE_GAP)
                .into(),
                palette,
            ))
            .push(permission_grid::labelled_row(
                lang.text(Msg::PermissionsRowFolders),
                column![
                    kit::segmented(&folder_options, folder_selected, true, palette),
                    folders_note,
                ]
                .spacing(spacing::LINE_GAP)
                .into(),
                palette,
            ));
    }
    block.into()
}

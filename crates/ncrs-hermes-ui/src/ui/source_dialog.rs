//! The dialog of a source, and of the one-off filing of a folder. Both are the
//! same draft; the once dialog does not watch and saves nothing, it shows the
//! plan.

use std::path::Path;

use iced::widget::{Column, Row};
use iced::{alignment, Element, Size};
use ncrs_config::config::Filing;
use ncrs_config::palette::Palette;
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_intake::{LocationTransfer, OnNoText, OnSeveralTargets};
use ncrs_ui_kit::format::{self, shown_path};
use ncrs_ui_kit::frame::{DialogSize, Frame, KeyHints};
use ncrs_ui_kit::hermes_kit::{self as page_kit, TargetCheck, GAP_S, GAP_XS};
use ncrs_ui_kit::key_intercept::key_intercept_pressed;
use ncrs_ui_kit::kit::{self, Check, Tone};

use crate::message::Message;
use crate::sorting_page::SortingMessage;
use crate::source_dialog::{
    SourceDialog, SourceDialogKind, SourceField, SourceMedium, SourceProblem,
};
use crate::target_dialog::{target_name, TargetsMessage};

pub const FOLDER_FIELD_ID: &str = "source-dialog-folder";
pub const INCLUDE_FIELD_ID: &str = "source-dialog-include";
pub const EXCLUDE_FIELD_ID: &str = "source-dialog-exclude";
pub const MAIL_FOLDER_FIELD_ID: &str = "source-dialog-mail-folder";

fn send(message: SortingMessage) -> Message {
    Message::Sorting(message)
}

pub fn view<'a>(
    dialog: &SourceDialog,
    filing: &Filing,
    home: &Path,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let problems = dialog.problems(filing);
    let once = dialog.kind == SourceDialogKind::Once;
    let submit = send(SortingMessage::Enter);
    let mut body = Column::new().spacing(GAP_S);

    let mailbox = dialog.medium == SourceMedium::Mailbox;
    if !once {
        body = body.push(choice_row(
            lang.text(Msg::SortingFieldMedium),
            [
                (
                    Msg::SortingMediumFolder,
                    SortingMessage::SetMedium(SourceMedium::Folder),
                ),
                (
                    Msg::SortingMediumMailbox,
                    SortingMessage::SetMedium(SourceMedium::Mailbox),
                ),
            ],
            usize::from(mailbox),
            dialog.focus == SourceField::Medium,
            lang,
            palette,
        ));
    }
    if mailbox {
        body = mailbox_rows(body, dialog, &problems, submit.clone(), lang, palette);
    } else {
        let folder_field = Row::new()
            .spacing(GAP_S)
            .align_y(alignment::Vertical::Center)
            .push(noticed(
                SourceField::Folder,
                page_kit::text_field(
                    "",
                    &dialog.folder,
                    FOLDER_FIELD_ID,
                    Some(|typed| send(SortingMessage::FolderText(typed))),
                    submit.clone(),
                    palette,
                ),
            ))
            .push(kit::button(
                lang.text(Msg::SettingsChoose),
                Some(send(SortingMessage::PickFolder)),
                Tone::Secondary,
                palette,
            ));
        body = body.push(page_kit::form_row(
            lang.text(Msg::SortingFieldFolder),
            folder_field.into(),
            problem_line(&problems, lang, palette, |problem| {
                matches!(
                    problem,
                    SourceProblem::FolderMissing | SourceProblem::InsideTarget
                )
            }),
            palette,
        ));
    }
    let glob_problem = |at: SourceField| {
        problem_line(
            &problems,
            lang,
            palette,
            move |problem| matches!(problem, SourceProblem::Glob { field, .. } if *field == at),
        )
    };
    body = body.push(page_kit::form_row(
        lang.text(Msg::SortingFieldInclude),
        noticed(
            SourceField::Include,
            page_kit::mono_text_field(
                lang.text(Msg::SortingIncludePlaceholder),
                &dialog.include,
                INCLUDE_FIELD_ID,
                Some(|typed| send(SortingMessage::Include(typed))),
                submit.clone(),
                palette,
            ),
        ),
        glob_problem(SourceField::Include).or_else(|| attachment_hint(dialog, lang, palette)),
        palette,
    ));
    body = body.push(page_kit::form_row(
        lang.text(Msg::SortingFieldExclude),
        noticed(
            SourceField::Exclude,
            page_kit::mono_text_field(
                "",
                &dialog.exclude,
                EXCLUDE_FIELD_ID,
                Some(|typed| send(SortingMessage::Exclude(typed))),
                submit,
                palette,
            ),
        ),
        glob_problem(SourceField::Exclude).or_else(|| attachment_hint(dialog, lang, palette)),
        palette,
    ));
    body = body.push(page_kit::form_row(
        lang.text(Msg::SortingFieldTargets),
        targets_list(dialog, filing, home, lang, palette),
        problem_line(&problems, lang, palette, |problem| {
            matches!(problem, SourceProblem::NoTarget)
        }),
        palette,
    ));
    body = body.push(page_kit::form_row(
        lang.text(Msg::SortingFieldWhen),
        kit::focusable_segmented(
            &[
                (
                    lang.text(Msg::SortingWhenWatch),
                    send(SortingMessage::SetWatch(true)),
                ),
                (
                    lang.text(Msg::SortingWhenOnce),
                    send(SortingMessage::SetWatch(false)),
                ),
            ],
            usize::from(!dialog.watch),
            !once,
            dialog.focus == SourceField::When,
            palette,
        ),
        when_hints(dialog, filing, lang, palette),
        palette,
    ));
    if mailbox {
        return finish(body, dialog, filing, home, window, lang, palette);
    }
    body = body.push(choice_row(
        lang.text(Msg::SortingFieldFiles),
        [
            (
                Msg::SortingFilesCopy,
                SortingMessage::SetTransfer(LocationTransfer::Copy),
            ),
            (
                Msg::SortingFilesMove,
                SortingMessage::SetTransfer(LocationTransfer::Move),
            ),
        ],
        usize::from(dialog.transfer == LocationTransfer::Move),
        dialog.focus == SourceField::Files,
        lang,
        palette,
    ));
    body = body.push(choice_row(
        lang.text(Msg::SortingFieldNoText),
        [
            (
                Msg::SortingNoTextAsk,
                SortingMessage::SetNoText(OnNoText::Ask),
            ),
            (
                Msg::SortingNoTextSkip,
                SortingMessage::SetNoText(OnNoText::Skip),
            ),
        ],
        usize::from(dialog.no_text == OnNoText::Skip),
        dialog.focus == SourceField::NoText,
        lang,
        palette,
    ));
    body = body.push(choice_row(
        lang.text(Msg::SortingFieldSeveral),
        [
            (
                Msg::SortingSeveralAsk,
                SortingMessage::SetSeveral(OnSeveralTargets::Ask),
            ),
            (
                Msg::SortingSeveralCopyAll,
                SortingMessage::SetSeveral(OnSeveralTargets::CopyToAll),
            ),
        ],
        usize::from(dialog.several == OnSeveralTargets::CopyToAll),
        dialog.focus == SourceField::Several,
        lang,
        palette,
    ));
    finish(body, dialog, filing, home, window, lang, palette)
}

fn mailbox_rows<'a>(
    body: Column<'a, Message>,
    dialog: &SourceDialog,
    problems: &[SourceProblem],
    submit: Message,
    lang: Language,
    palette: &Palette,
) -> Column<'a, Message> {
    let accounts: Vec<(&str, Message)> = dialog
        .accounts
        .iter()
        .map(|account| {
            (
                account.name.as_str(),
                send(SortingMessage::SetMailAccount(account.id.clone())),
            )
        })
        .collect();
    let chosen = dialog
        .accounts
        .iter()
        .position(|account| Some(&account.id) == dialog.mail_account.as_ref());
    let account_field: Element<'a, Message> = if accounts.is_empty() {
        page_kit::hint(lang.text(Msg::SortingNoAccounts).to_owned(), palette)
    } else {
        kit::focusable_segmented(
            &accounts,
            chosen.unwrap_or(usize::MAX),
            true,
            dialog.focus == SourceField::Account,
            palette,
        )
    };
    let listed = dialog.chosen_folders();
    let folder_field: Element<'a, Message> = if listed.is_empty() {
        noticed(
            SourceField::MailFolder,
            page_kit::text_field(
                "",
                &dialog.mail_folder,
                MAIL_FOLDER_FIELD_ID,
                Some(|typed| send(SortingMessage::MailFolder(typed))),
                submit,
                palette,
            ),
        )
    } else {
        let folders: Vec<(&str, Message)> = listed
            .iter()
            .map(|name| {
                (
                    name.as_str(),
                    send(SortingMessage::MailFolder(name.clone())),
                )
            })
            .collect();
        let at = listed
            .iter()
            .position(|name| *name == dialog.mail_folder)
            .unwrap_or(usize::MAX);
        kit::focusable_segmented(
            &folders,
            at,
            true,
            dialog.focus == SourceField::MailFolder,
            palette,
        )
    };
    body.push(page_kit::form_row(
        lang.text(Msg::SortingFieldAccount),
        account_field,
        problem_line(problems, lang, palette, |problem| {
            matches!(problem, SourceProblem::NoAccount)
        }),
        palette,
    ))
    .push(page_kit::form_row(
        lang.text(Msg::SortingFieldMailFolder),
        folder_field,
        problem_line(problems, lang, palette, |problem| {
            matches!(problem, SourceProblem::NoMailFolder)
        }),
        palette,
    ))
}

fn finish<'a>(
    body: Column<'a, Message>,
    dialog: &SourceDialog,
    filing: &Filing,
    home: &Path,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let once = dialog.kind == SourceDialogKind::Once;
    let cancel = kit::button(
        lang.text(Msg::DialogCancel),
        Some(send(SortingMessage::Cancel)),
        Tone::Secondary,
        palette,
    );
    let ready = dialog.can_be_saved(filing);
    let button = |label: Msg, message: SortingMessage, tone: Tone| {
        kit::button(
            lang.text(label),
            ready.then(|| send(message)),
            tone,
            palette,
        )
    };
    let title = if once {
        Msg::SortingOnceTitle
    } else {
        Msg::SortingSourceTitle
    };
    let mut buttons = vec![cancel];
    if once {
        buttons.push(button(
            Msg::SortingShowPlan,
            SortingMessage::ShowPlan,
            Tone::Primary,
        ));
    } else if dialog.starts_watching() {
        buttons.push(button(
            Msg::SavedQueriesSave,
            SortingMessage::Save,
            Tone::Secondary,
        ));
        buttons.push(button(
            Msg::SortingSaveAndPlan,
            SortingMessage::SaveAndPlan,
            Tone::Primary,
        ));
    } else {
        buttons.push(button(
            Msg::SavedQueriesSave,
            SortingMessage::Save,
            Tone::Primary,
        ));
    }
    let frame = Frame::new(
        lang.text(title),
        body,
        DialogSize::Wide,
        window,
        lang,
        palette,
    );
    let folder = dialog.path(home);
    let subject = if dialog.medium == SourceMedium::Mailbox {
        dialog
            .chosen_account()
            .map(|account| format!("{} / {}", account.name, dialog.mail_folder))
    } else if once {
        folder_below_its_parent(&folder)
    } else {
        folder_name(&folder)
    };
    let titled_frame = match subject {
        Some(subject_name) => frame.subtitle(subject_name),
        None => frame,
    };
    titled_frame
        .buttons(buttons)
        .on_close(send(SortingMessage::Cancel))
        .hints(KeyHints {
            enter: true,
            tab: true,
        })
        .into_element()
}

fn attachment_hint<'a>(
    dialog: &SourceDialog,
    lang: Language,
    palette: &Palette,
) -> Option<Element<'a, Message>> {
    (dialog.medium == SourceMedium::Mailbox)
        .then(|| page_kit::hint(lang.text(Msg::SortingHintAttachmentNames), palette))
}

fn when_hints<'a>(
    dialog: &SourceDialog,
    filing: &Filing,
    lang: Language,
    palette: &Palette,
) -> Option<Element<'a, Message>> {
    let stay_text = lang.text(if dialog.medium == SourceMedium::Mailbox {
        Msg::SortingHintExistingStayMail
    } else {
        Msg::SortingHintExistingStay
    });
    let holds_target = dialog.is_not_read_by_itself(filing);
    let existing_stay = (dialog.starts_watching() && !holds_target)
        .then(|| kit::paragraph(stay_text.to_owned(), palette));
    let not_read = holds_target
        .then(|| kit::warning_line(lang.text(Msg::SortingHintHoldsTarget).to_owned(), palette));
    let hints: Vec<_> = existing_stay.into_iter().chain(not_read).collect();
    (!hints.is_empty()).then(|| kit::stack(hints).into())
}

/// The field tells the dialog when the mouse goes into it.
fn noticed<'a>(field: SourceField, input: Element<'a, Message>) -> Element<'a, Message> {
    key_intercept_pressed(
        input,
        |_, _, _| None,
        move || send(SortingMessage::Focus(field)),
    )
}

fn folder_name(folder: &Path) -> Option<String> {
    folder
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
}

/// "USB stick/Old": a folder filed one time is not in the list of the sources,
/// so its name alone says little.
fn folder_below_its_parent(folder: &Path) -> Option<String> {
    let name = folder_name(folder)?;
    let parent = folder.parent().and_then(folder_name);
    Some(match parent {
        Some(above) => format!("{above}{}{name}", std::path::MAIN_SEPARATOR),
        None => name,
    })
}

fn choice_row<'a>(
    label: &str,
    options: [(Msg, SortingMessage); 2],
    selected: usize,
    focused: bool,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let labelled: Vec<(&str, Message)> = options
        .into_iter()
        .map(|(text, message)| (lang.text(text), send(message)))
        .collect();
    page_kit::form_row(
        label,
        kit::focusable_segmented(&labelled, selected, true, focused, palette),
        None,
        palette,
    )
}

fn targets_list<'a>(
    dialog: &SourceDialog,
    filing: &Filing,
    home: &Path,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let mut list = Column::new().spacing(GAP_XS);
    for (at, setting) in filing.targets.iter().enumerate() {
        let target = &setting.target;
        let state = if dialog.targets.contains(&target.id) {
            Check::On
        } else {
            Check::Off
        };
        list = list.push(page_kit::target_check_row(
            TargetCheck {
                state,
                on_toggle: Some(send(SortingMessage::ToggleTarget(target.id.clone()))),
                index: at,
                number: &format::target_number(at, lang),
                name: &target_name(target),
                path: &shown_path(&target.path, home),
                marked: dialog.focus == SourceField::Target(at),
            },
            palette,
        ));
    }
    if filing.targets.is_empty() {
        list = list.push(page_kit::hint(
            lang.text(Msg::SortingTargetNeeded).to_owned(),
            palette,
        ));
    }
    list.push(kit::button(
        lang.text(Msg::SortingAddTarget),
        Some(Message::Targets(TargetsMessage::Add)),
        Tone::filled_if(dialog.focus == SourceField::AddTarget),
        palette,
    ))
    .into()
}

fn problem_line<'a>(
    problems: &[SourceProblem],
    lang: Language,
    palette: &Palette,
    belongs: impl Fn(&SourceProblem) -> bool,
) -> Option<Element<'a, Message>> {
    let problem = problems.iter().find(|problem| belongs(problem))?;
    let text = match problem {
        SourceProblem::FolderMissing => lang.text(Msg::SortingProblemFolderMissing).to_owned(),
        SourceProblem::InsideTarget => lang.text(Msg::SortingProblemInsideTarget).to_owned(),
        SourceProblem::NoTarget => lang.text(Msg::SortingProblemNoTarget).to_owned(),
        SourceProblem::NoAccount => lang.text(Msg::SortingProblemNoAccount).to_owned(),
        SourceProblem::NoMailFolder => lang.text(Msg::SortingProblemNoMailFolder).to_owned(),
        SourceProblem::Glob { pattern, .. } => fill_template(
            lang.text(Msg::SortingGlobProblem),
            &[("{pattern}", pattern)],
        ),
    };
    Some(match problem {
        // Nothing is wrong with a draft that is just not finished.
        SourceProblem::NoTarget => page_kit::hint(text, palette),
        _ => page_kit::error_line(text, palette),
    })
}

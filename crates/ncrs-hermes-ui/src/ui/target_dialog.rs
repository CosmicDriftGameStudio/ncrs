//! The dialog of a target and the questions about a target.

use std::path::Path;

use iced::widget::Row;
use iced::{alignment, Element, Size};
use ncrs_config::config::Filing;
use ncrs_config::palette::Palette;
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::confirm::{confirm_dialog, ConfirmFocus};
use ncrs_ui_kit::frame::{DialogSize, EnterKey, Frame, KeyHints};
use ncrs_ui_kit::hermes_kit::{self as page_kit, GAP_S};
use ncrs_ui_kit::kit::{self, Tone};

use crate::message::Message;
use crate::target_dialog::{
    target_name, TargetDialog, TargetProblem, TargetQuestion, TargetsMessage,
};
use crate::ui::question;

pub const NAME_FIELD_ID: &str = "target-dialog-name";
pub const FOLDER_FIELD_ID: &str = "target-dialog-folder";

fn send(message: TargetsMessage) -> Message {
    Message::Targets(message)
}

pub fn view<'a>(
    dialog: &TargetDialog,
    filing: &Filing,
    home: &Path,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let problems = dialog.problems(filing, home);
    let submit = send(TargetsMessage::Save);
    let name = page_kit::form_row(
        lang.text(Msg::SortingFieldTargetName),
        page_kit::text_field(
            "",
            &dialog.name,
            NAME_FIELD_ID,
            Some(|typed| send(TargetsMessage::Name(typed))),
            submit.clone(),
            palette,
        ),
        None,
        palette,
    );
    let folder_field = Row::new()
        .spacing(GAP_S)
        .align_y(alignment::Vertical::Center)
        .push(page_kit::text_field(
            "",
            &dialog.folder,
            FOLDER_FIELD_ID,
            Some(|typed| send(TargetsMessage::Folder(typed))),
            submit,
            palette,
        ))
        .push(kit::button(
            lang.text(Msg::SettingsChoose),
            Some(send(TargetsMessage::PickFolder)),
            Tone::Secondary,
            palette,
        ));
    let folder = page_kit::form_row(
        lang.text(Msg::SortingFieldFolder),
        folder_field.into(),
        problems
            .first()
            .map(|problem| page_kit::error_line(problem_text(problem, lang), palette)),
        palette,
    );
    let title = if dialog.replacing.is_some() {
        Msg::SortingTargetDialogEdit
    } else {
        Msg::SortingTargetDialogNew
    };
    Frame::new(
        lang.text(title),
        iced::widget::column![name, folder].spacing(GAP_S),
        DialogSize::Wide,
        window,
        lang,
        palette,
    )
    .ask(
        Msg::DialogCancel,
        send(TargetsMessage::Cancel),
        (
            lang.text(Msg::SavedQueriesSave),
            dialog
                .can_save(filing, home)
                .then(|| send(TargetsMessage::Save)),
            Tone::Primary,
        ),
        EnterKey::None,
    )
    .hints(KeyHints { tab: true })
    .into_element()
}

fn problem_text(problem: &TargetProblem, lang: Language) -> String {
    match problem {
        TargetProblem::FolderMissing => lang.text(Msg::SortingProblemFolderMissing).to_owned(),
        TargetProblem::Overlaps(other) => fill_template(
            lang.text(Msg::SortingProblemTargetOverlap),
            &[("{name}", other)],
        ),
    }
}

pub fn question<'a>(
    asked: &TargetQuestion,
    focus: ConfirmFocus,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let named = |question: Msg, name: &str| fill_template(lang.text(question), &[("{name}", name)]);
    let (title, body, yes, answer, tone) = match asked {
        TargetQuestion::Remove(removal) => (
            Msg::SortingRemoveTargetTitle,
            if removal.rules == 0 {
                named(Msg::SortingRemoveTargetQuestionPlain, &removal.name)
            } else {
                fill_template(
                    lang.text(Msg::SortingRemoveTargetQuestion),
                    &[
                        ("{name}", &removal.name),
                        ("{count}", &removal.rules.to_string()),
                    ],
                )
            },
            Msg::SortingRemove,
            TargetsMessage::ConfirmRemove,
            Tone::Danger,
        ),
        TargetQuestion::RemoveSource(removal) => (
            Msg::SortingRemoveSource,
            named(Msg::SortingRemoveSourceQuestion, &removal.name),
            Msg::SortingRemoveSource,
            TargetsMessage::ConfirmRemove,
            Tone::Danger,
        ),
        TargetQuestion::RemoveMailSource(removal) => (
            Msg::SortingRemoveMailSource,
            named(Msg::SortingRemoveMailSourceQuestion, &removal.name),
            Msg::SortingRemoveMailSource,
            TargetsMessage::ConfirmRemove,
            Tone::Danger,
        ),
        // The documents the index knows are all not there.
        TargetQuestion::Confirm(confirmation) => (
            Msg::SortingConfirmTargetTitle,
            format!(
                "{}\n\n{}",
                target_name(&confirmation.target),
                fill_template(
                    lang.text(Msg::SortingConfirmTargetQuestion),
                    &[("{count}", &confirmation.gone.to_string())],
                )
            ),
            Msg::SortingConfirmTargetAnyway,
            TargetsMessage::ConfirmAnyway,
            Tone::Primary,
        ),
    };
    confirm_dialog(
        question::confirm(
            lang.text(title).to_owned(),
            body,
            (Msg::DialogCancel, send(TargetsMessage::CancelQuestion)),
            (yes, send(answer), tone),
            (focus, window, lang),
        ),
        palette,
    )
}

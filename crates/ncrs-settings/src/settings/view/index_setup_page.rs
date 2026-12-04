//! The Index page while no index exists: two numbered steps (choose folders,
//! set up the index) and the settings that already work, folded.

use super::index_page::{
    filing_of, folder_is_disconnected, folder_name, load_row, ocr_section_rows, own_detail_row,
    remove_folder_button, scope_row, titled,
};
use super::*;
use crate::folders::AddAs;
use crate::message::SettingsMessage;
use ncrs_config::config::{FilingLocation, OwnDetail};
use ncrs_i18n::fill_template;
use ncrs_ui_kit::setting_rows::{
    boxed_title, button_row, pressable, step_number, RowButton, RowKey, RowLayout, STEP_INDENT,
    TITLE_SEPARATOR,
};

/// The page shows the setup instead of the state while there is no index.
pub fn has_no_index(view: &SettingsView<'_>) -> bool {
    view.facts.index_missing
        || view
            .protection
            .as_ref()
            .is_some_and(|panel| panel.state.is_empty())
}

/// A line of the setup that only names something and says what it is.
fn choice_line<'a>(title: Msg, text: Msg, view: &SettingsView<'a>) -> SettingRow<'a> {
    SettingRow {
        layout: RowLayout::Choice,
        list_indent: Some(STEP_INDENT),
        ..SettingRow::text(
            view.lang.text(title).to_owned(),
            Some(view.lang.text(text).to_owned()),
            iced::widget::Space::new().into(),
        )
    }
}

/// A sentence under a step, set in as far as the step's title.
fn step_note<'a>(shown: String) -> SettingRow<'a> {
    SettingRow {
        layout: RowLayout::Note,
        list_indent: Some(STEP_INDENT),
        ..SettingRow::adding(Some(shown), None, Vec::new())
    }
}

/// The position of the protection button that sets the index up.
fn setup_button_position(view: &SettingsView<'_>) -> Option<usize> {
    let buttons = &view.protection.as_ref()?.buttons;
    buttons
        .iter()
        .position(|button| button.enabled && button.primary)
        .or_else(|| buttons.iter().position(|button| button.enabled))
}

fn step_one_row<'a>(view: &SettingsView<'a>, folders: usize) -> SettingRow<'a> {
    let lang = view.lang;
    let (note, count) = if folders == 0 {
        (Msg::SettingsIndexFoldersEmpty, None)
    } else {
        (
            Msg::SettingsIndexSetupStepOneNote,
            Some(fill_template(
                lang.text(Msg::SettingsIndexSetupStepOneCount),
                &[("{count}", &folders.to_string())],
            )),
        )
    };
    let mut add_button = RowButton::new(
        lang.text(Msg::SettingsFolderAdd),
        Some(SettingsMessage::AddFolder(AddAs::Indexed)),
        Tone::Secondary,
    );
    if folders == 0 {
        add_button = add_button.with_key("\u{23ce}");
    }
    let add = vec![add_button];
    let build = |marked| button_row(None, &add, marked, view.palette);
    SettingRow {
        problem: view.state.folder_note.clone(),
        label_note: count,
        layout: RowLayout::Step,
        ..SettingRow::text(
            lang.text(Msg::SettingsIndexSetupStepOne).to_owned(),
            Some(lang.text(note).to_owned()),
            build(None),
        )
    }
    .with_buttons(pressable(&add), build)
    .with_leading(step_number("1", false, view.palette))
}

fn step_two_row<'a>(view: &SettingsView<'a>, ready: bool) -> SettingRow<'a> {
    let lang = view.lang;
    let position = setup_button_position(view).filter(|_| ready);
    let mut button = RowButton::new(
        lang.text(Msg::SettingsIndexSetupStepTwoButton),
        position.map(SettingsMessage::Protection),
        if ready {
            Tone::Primary
        } else {
            Tone::Secondary
        },
    );
    if ready {
        button = button.with_key("\u{23ce}");
    }
    let add = vec![button];
    let build = |marked| button_row(None, &add, marked, view.palette);
    let note = if ready {
        lang.text(Msg::SettingsIndexSetupStepTwoNote).to_owned()
    } else {
        lang.text(Msg::SettingsIndexSetupStepTwoLocked).to_owned()
    };
    SettingRow {
        locked: !ready,
        layout: RowLayout::Step,
        ..SettingRow::text(
            lang.text(Msg::SettingsIndexSetupStepTwo).to_owned(),
            Some(note),
            build(None),
        )
    }
    .with_buttons(pressable(&add), build)
    .with_leading(step_number("2", !ready, view.palette))
}

/// A folder of step one on one line: its name, where it is, and the removal at the right.
fn setup_folder_row<'a>(location: &FilingLocation, view: &SettingsView<'a>) -> SettingRow<'a> {
    let lang = view.lang;
    let remove = SettingsMessage::RemoveFolder(location.path.clone());
    SettingRow {
        list_indent: Some(STEP_INDENT),
        warning: folder_is_disconnected(location, view)
            .then(|| lang.text(Msg::SettingsIndexFolderMissing).to_owned()),
        layout: RowLayout::RuledLine,
        ..SettingRow::listed_buttons(
            folder_name(location),
            Some(shown_path(&location.path, view.home)),
            Some(lang.text(Msg::SettingsIndexSetupFolderStatus).to_owned()),
            vec![remove_folder_button(location, view)],
            view.palette,
        )
    }
    .keyed_maybe(Some(RowKey::Removable {
        buttons: vec![remove.clone()],
        remove,
    }))
}

fn setup_rows<'a>(view: &SettingsView<'a>) -> Vec<SettingRow<'a>> {
    let lang = view.lang;
    let locations = &filing_of(view).locations;
    let ready = !locations.is_empty() && setup_button_position(view).is_some();
    let mut rows = vec![step_one_row(view, locations.len())];
    rows.extend(
        locations
            .iter()
            .map(|location| setup_folder_row(location, view)),
    );
    rows.push(SettingRow {
        layout: RowLayout::Bare,
        ..SettingRow::text(String::new(), None, iced::widget::Space::new().into())
    });
    rows.push(step_two_row(view, ready));
    if ready {
        rows.push(choice_line(
            Msg::IndexSetupEncryptedTitle,
            Msg::IndexSetupEncryptedText,
            view,
        ));
        rows.push(choice_line(
            Msg::IndexSetupPlainTitle,
            Msg::IndexSetupPlainText,
            view,
        ));
        rows.push(step_note(lang.text(Msg::IndexSetupFooter).to_owned()));
        rows.push(SettingRow {
            layout: RowLayout::Step,
            list_indent: Some(STEP_INDENT),
            ..SettingRow::text(
                String::new(),
                Some(format!(
                    "{}   {}   \u{b7} {}   \u{b7} {}",
                    lang.text(Msg::SettingsIndexSetupFeaturesLead),
                    lang.text(Msg::IndexSetupFeatureSearchIndex),
                    lang.text(Msg::IndexSetupFeatureSorting),
                    lang.text(Msg::SettingsIndexSetupFeatureMail),
                )),
                iced::widget::Space::new().into(),
            )
        });
    }
    rows
}

fn more_group<'a>(view: &SettingsView<'a>) -> Group<'a> {
    let lang = view.lang;
    let open = view.state.index_more_open;
    let fold_words = lang.text(if open {
        Msg::SettingsIndexMoreKeyClose
    } else {
        Msg::SettingsIndexMoreKeyOpen
    });
    let mut rows = vec![SettingRow::fold_bar(
        open,
        lang.text(Msg::SettingsIndexMoreTitle).to_owned(),
        lang.text(Msg::SettingsIndexMoreSummary).to_owned(),
        vec![
            (
                "\u{21e5}".to_owned(),
                lang.text(Msg::SettingsIndexMoreKeyReach).to_owned(),
            ),
            ("\u{23ce}".to_owned(), fold_words.to_owned()),
        ],
        SettingsMessage::ToggleIndexMore,
        view.palette,
    )];
    if open {
        rows.push(SettingRow {
            layout: RowLayout::Note,
            ..SettingRow::adding(
                Some(lang.text(Msg::SettingsIndexMoreNote).to_owned()),
                None,
                Vec::new(),
            )
        });
    }
    Group {
        intro: None,
        title: String::new(),
        rows,
    }
}

pub fn setup_groups<'a>(view: &SettingsView<'a>) -> Vec<Group<'a>> {
    let lang = view.lang;
    let mut groups = vec![Group {
        intro: Some(format!(
            "{}{TITLE_SEPARATOR}{}",
            lang.text(Msg::SettingsIndexSetupIntro),
            lang.text(Msg::SettingsIndexSetupIntroRest)
        )),
        title: boxed_title(lang.text(Msg::SettingsIndexSetupTitle)),
        rows: setup_rows(view),
    }];
    groups.push(more_group(view));
    if view.state.index_more_open {
        groups.push(titled(
            Msg::SettingsIndexSectionRead,
            None,
            vec![scope_row(view)],
            view,
        ));
        groups.push(titled(
            Msg::SettingsIndexSectionOcr,
            None,
            ocr_section_rows(view),
            view,
        ));
        groups.push(titled(
            Msg::SettingsIndexSectionOwn,
            Some(Msg::SettingsGroupOwnDetailsIntro),
            [OwnDetail::Names, OwnDetail::Ibans, OwnDetail::TaxIds]
                .into_iter()
                .map(|detail| own_detail_row(detail, view))
                .collect(),
            view,
        ));
        groups.push(Group {
            intro: None,
            title: String::new(),
            rows: vec![load_row(view)],
        });
    }
    groups
}

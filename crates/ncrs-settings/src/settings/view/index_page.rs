//! The Index page: what ncrs reads, how it reads it, what it knows about the
//! user, how the index is protected and how far it is.

use iced::widget::{column, row, Row};
use iced::{alignment, Element};

use super::*;
use crate::facts::{MailSyncState, ModelKind};
use crate::folders::AddAs;
use crate::message::{SettingChange, SettingsMessage};
use ncrs_config::config::{same_folder, Filing, FilingLocation, OwnDetail};
use ncrs_intake::LocationMode;
use ncrs_pipeline::Load;
use ncrs_ui_kit::list_kit::segmented_marked;

pub fn index_groups<'a>(view: &SettingsView<'a>) -> Vec<Group<'a>> {
    if super::index_setup_page::has_no_index(view) {
        return super::index_setup_page::setup_groups(view);
    }
    let lang = view.lang;
    let mut groups = vec![
        view.group(Msg::SettingsIndexSectionRead, read_rows(view)),
        view.group(Msg::SettingsIndexSectionOcr, ocr_section_rows(view)),
        Group {
            intro: Some(view.own(Msg::SettingsGroupOwnDetailsIntro)),
            ..view.group(
                Msg::SettingsIndexSectionOwn,
                [OwnDetail::Names, OwnDetail::Ibans, OwnDetail::TaxIds]
                    .into_iter()
                    .map(|detail| own_detail_row(detail, view))
                    .collect(),
            )
        },
    ];
    groups.extend(protection_group(view).map(|group| Group {
        title: lang.text(Msg::SettingsIndexSectionProtection).to_owned(),
        ..group
    }));
    groups.push(view.group(Msg::SettingsIndexSectionState, state_rows(view)));
    groups
}

/// The filing settings as the file says them, else as the module runs them.
pub(in crate::settings::view) fn filing_of<'a>(view: &SettingsView<'a>) -> &'a Filing {
    view.state
        .config()
        .map_or(view.filing, |config| &config.filing)
}

/// What a folder of the index is for filing; such a folder is changed on the
/// filing page only.
fn sorting_role(location: &FilingLocation, filing: &Filing) -> Option<Msg> {
    let is_target = filing
        .targets
        .iter()
        .any(|setting| same_folder(&setting.target.path, &location.path));
    if is_target {
        Some(Msg::SortingRuleTarget)
    } else if location.mode == LocationMode::Inbox {
        Some(Msg::SortingSourceTitle)
    } else {
        None
    }
}

pub(in crate::settings::view) fn folder_name(location: &FilingLocation) -> String {
    location
        .path
        .file_name()
        .unwrap_or(location.path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

pub(in crate::settings::view) fn folder_is_disconnected(
    location: &FilingLocation,
    view: &SettingsView<'_>,
) -> bool {
    view.facts.disconnected.contains(&location.path)
}

/// The line of a folder: its name, where it is with how many documents the
/// index holds from it when `files` says so, and a warning when its drive is
/// not connected. `buttons` act on it.
pub(in crate::settings::view) fn folder_row<'a>(
    location: &FilingLocation,
    status: Option<String>,
    files: Option<usize>,
    buttons: Vec<RowButton<Message>>,
    view: &SettingsView<'a>,
) -> SettingRow<'a> {
    let lang = view.lang;
    let path = shown_path(&location.path, view.home);
    let where_it_is = match files {
        Some(1) => fill_template(
            lang.text(Msg::SettingsIndexFolderOneFile),
            &[("{path}", &path)],
        ),
        Some(count) => fill_template(
            lang.text(Msg::SettingsIndexFolderFiles),
            &[("{path}", &path), ("{count}", &count.to_string())],
        ),
        None => path,
    };
    SettingRow {
        warning: folder_is_disconnected(location, view)
            .then(|| lang.text(Msg::SettingsIndexFolderMissing).to_owned()),
        ..SettingRow::listed_buttons(
            folder_name(location),
            Some(where_it_is),
            status,
            buttons,
            view.palette,
        )
    }
}

pub(in crate::settings::view) fn remove_folder_button(
    location: &FilingLocation,
    view: &SettingsView<'_>,
) -> RowButton<Message> {
    RowButton::new(
        view.lang.text(Msg::SettingsRemove),
        Some(SettingsMessage::RemoveFolder(location.path.clone())),
        Tone::Secondary,
    )
}

/// The button under a folder list, and the note when a change of the list was
/// refused.
pub fn add_folder_row<'a>(
    kind: AddAs,
    empty: Option<Msg>,
    mut buttons: Vec<RowButton<Message>>,
    view: &SettingsView<'a>,
) -> SettingRow<'a> {
    let lang = view.lang;
    buttons.push(RowButton::new(
        lang.text(Msg::SettingsFolderAdd),
        Some(SettingsMessage::AddFolder(kind)),
        Tone::Secondary,
    ));
    SettingRow::adding_buttons(
        empty.map(|msg| lang.text(msg).to_owned()),
        view.state.folder_note.clone(),
        buttons,
        view.palette,
    )
}

pub(in crate::settings::view) fn scope_row<'a>(view: &SettingsView<'a>) -> SettingRow<'a> {
    let lang = view.lang;
    let press = SettingsMessage::Select(SettingsFeature::Index);
    let options = [
        (lang.text(Msg::SettingsIndexScopeAll), None),
        (lang.text(Msg::SettingsIndexScopeOnly), Some(press.clone())),
    ];
    view.row(
        Msg::SettingsIndexRowScope,
        Some(Msg::SettingsIndexScopeOnlyHint),
        Space::new().into(),
    )
    .pressed_as(press, |on_cursor_row| {
        segmented_marked(&options, 1, Some(0), on_cursor_row, view.palette)
    })
}

fn read_rows<'a>(view: &SettingsView<'a>) -> Vec<SettingRow<'a>> {
    let lang = view.lang;
    let filing = filing_of(view);
    let locations = &filing.locations;
    let mut rows = vec![scope_row(view)];
    let (used_for_sorting, only_read): (Vec<_>, Vec<_>) = locations
        .iter()
        .map(|location| (location, sorting_role(location, filing)))
        .partition(|(_, role)| role.is_some());
    rows.extend(used_for_sorting.iter().map(|(location, role)| {
        folder_row(
            location,
            role.map(|msg| lang.text(msg).to_owned()),
            view.facts.folder_files.get(&location.path).copied(),
            Vec::new(),
            view,
        )
    }));
    rows.extend(only_read.iter().map(|(location, _)| {
        folder_row(
            location,
            None,
            view.facts.folder_files.get(&location.path).copied(),
            vec![remove_folder_button(location, view)],
            view,
        )
    }));
    let sorting_buttons = if used_for_sorting.is_empty() {
        Vec::new()
    } else {
        vec![RowButton::new(
            lang.text(Msg::SettingsIndexSortingOpen),
            Some(SettingsMessage::Select(SettingsFeature::Hermes)),
            Tone::Secondary,
        )]
    };
    let note = if locations.is_empty() {
        Some(Msg::SettingsIndexFoldersEmpty)
    } else {
        (!used_for_sorting.is_empty()).then_some(Msg::SettingsIndexSortingNote)
    };
    rows.push(add_folder_row(AddAs::Indexed, note, sorting_buttons, view));
    if !crate::accounts::saved_accounts(view.state).is_empty() {
        rows.push(SettingRow::adding_buttons(
            Some(lang.text(Msg::SettingsIndexMailNote).to_owned()),
            None,
            vec![RowButton::new(
                lang.text(Msg::SettingsIndexMailOpen),
                Some(SettingsMessage::Select(SettingsFeature::Servers)),
                Tone::Secondary,
            )],
            view.palette,
        ));
    }
    rows
}

/// The button that loads a model.
pub fn load_button(on_press: Message, lang: Language) -> RowButton<Message> {
    RowButton::new(
        lang.text(Msg::SettingsModelsDownload),
        Some(on_press),
        Tone::Secondary,
    )
}

pub fn remove_model_button(kind: ModelKind, lang: Language) -> RowButton<Message> {
    RowButton::new(
        lang.text(Msg::SettingsRemove),
        Some(SettingsMessage::AskRemoveModel(kind)),
        Tone::Secondary,
    )
}

pub(in crate::settings::view) fn ocr_section_rows<'a>(
    view: &SettingsView<'a>,
) -> Vec<SettingRow<'a>> {
    let lang = view.lang;
    let palette = view.palette;
    let mut rows = Vec::new();
    if view.facts.system_reads_scans {
        rows.push(simple_row(
            Msg::SettingsIndexRowOcrSystem,
            Some(Msg::SettingsIndexRowOcrSystemNote),
            status_text(
                lang.text(Msg::SettingsIndexStateReady).to_owned(),
                palette.success,
            ),
            lang,
        ));
    }
    let is_there = view.state.ocr_models_present;
    let button = if is_there {
        remove_model_button(ModelKind::Ocr, lang)
    } else {
        load_button(SettingsMessage::OpenOcrModels, lang)
    };
    let state = |colors: &Palette| {
        let (word, color) = if is_there {
            (Msg::SettingsIndexStateReady, colors.success)
        } else {
            (Msg::SettingsModelsMissing, colors.text)
        };
        Some(status_text(lang.text(word).to_owned(), color))
    };
    let (fallback_label, fallback_note) = if view.facts.system_reads_scans {
        (
            Msg::SettingsIndexRowOcrFallback,
            Msg::SettingsIndexRowOcrFallbackNote,
        )
    } else {
        (
            Msg::SettingsIndexRowOcrFallbackOther,
            Msg::SettingsIndexRowOcrFallbackNoteOther,
        )
    };
    rows.push(
        simple_row(
            fallback_label,
            Some(fallback_note),
            Space::new().into(),
            lang,
        )
        .buttoned(state, vec![button], palette),
    );
    if is_there {
        rows.push(listed(view.action_row(
            view.own(Msg::SettingsIndexRowOcrTextless),
            Some(view.own(Msg::SettingsIndexRowOcrTextlessNote)),
            lang.text(Msg::SettingsIndexReadTextless),
            Tone::Secondary,
            SettingsMessage::ReadTextless,
        )));
    }
    rows
}

/// The list of one own detail as chips with a cross, the field for the next
/// entry and the button that adds what is typed.
pub fn own_detail_row<'a>(detail: OwnDetail, view: &SettingsView<'a>) -> SettingRow<'a> {
    let lang = view.lang;
    let field = SettingField::Own(detail);
    let (label, placeholder, id) = match detail {
        OwnDetail::Names => (
            Msg::SettingsRowOwnNames,
            Msg::SettingsOwnNamesPlaceholder,
            OWN_NAMES_FIELD_ID,
        ),
        OwnDetail::Ibans => (
            Msg::SettingsRowOwnIbans,
            Msg::SettingsOwnIbansPlaceholder,
            OWN_IBANS_FIELD_ID,
        ),
        OwnDetail::TaxIds => (
            Msg::SettingsRowOwnTaxIds,
            Msg::SettingsOwnTaxIdsPlaceholder,
            OWN_TAX_IDS_FIELD_ID,
        ),
    };
    let entries = view.state.own_entries(detail);
    let build = |colors: &Palette| -> Element<'a, Message> {
        let chips: Vec<Element<'a, Message>> = entries
            .iter()
            .map(|entry| {
                let remaining = entries
                    .iter()
                    .filter(|other| *other != entry)
                    .cloned()
                    .collect();
                kit::removable_chip(
                    entry,
                    change(SettingChange::OwnDetails {
                        detail,
                        entries: remaining,
                    }),
                    colors,
                )
            })
            .collect();
        let input = row![
            setting_field(field, id, lang.text(placeholder), true, view),
            kit::button(
                lang.text(Msg::SettingsIndexOwnAdd),
                Some(SettingsMessage::AddOwnDetail(detail)),
                Tone::Secondary,
                colors,
            ),
        ]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center);
        if chips.is_empty() {
            input.into()
        } else {
            column![Row::with_children(chips).spacing(spacing::XS).wrap(), input]
                .spacing(spacing::XS)
                .into()
        }
    };
    SettingRow {
        key: Some(RowKey::Text(id)),
        problem: field_problem(field, view),
        in_command_list: true,
        ..SettingRow::text(
            lang.text(label).to_owned(),
            matches!(detail, OwnDetail::Names)
                .then(|| lang.text(Msg::SettingsIndexOwnNote).to_owned()),
            Space::new().into(),
        )
        .drawn_by(build, view.palette)
    }
}

pub(in crate::settings::view) fn load_row<'a>(view: &SettingsView<'a>) -> SettingRow<'a> {
    let lang = view.lang;
    let loads = [
        (Msg::SettingsIndexLoadGentle, Load::Gentle),
        (Msg::SettingsIndexLoadBalanced, Load::Balanced),
        (Msg::SettingsIndexLoadFull, Load::Full),
    ];
    let options: Vec<(&str, Message)> = loads
        .iter()
        .map(|&(label, load)| (lang.text(label), change(SettingChange::Load(load))))
        .collect();
    let chosen = loads
        .iter()
        .position(|&(_, load)| load == view.filing.load)
        .unwrap_or(loads.len());
    simple_row(
        Msg::SettingsIndexRowLoad,
        Some(Msg::SettingsIndexRowLoadNote),
        Space::new().into(),
        lang,
    )
    .segments(&options, chosen, view.palette)
}

fn state_rows<'a>(view: &SettingsView<'a>) -> Vec<SettingRow<'a>> {
    let lang = view.lang;
    let facts = &view.facts;
    let mails: u64 = facts
        .mail
        .accounts
        .iter()
        .map(|account| account.mails)
        .sum();
    let counts = if mails > 0 {
        fill_template(
            lang.text(Msg::SettingsIndexStateCountsWithMails),
            &[
                (
                    "{documents}",
                    &ncrs_ui_kit::format::grouped(facts.documents + mails, lang),
                ),
                (
                    "{understood}",
                    &ncrs_ui_kit::format::grouped(facts.understood, lang),
                ),
                ("{mails}", &ncrs_ui_kit::format::grouped(mails, lang)),
            ],
        )
    } else {
        fill_template(
            lang.text(Msg::SettingsIndexStateCounts),
            &[
                ("{documents}", &facts.documents.to_string()),
                ("{understood}", &facts.understood.to_string()),
            ],
        )
    };
    let mail_is_being_read = facts
        .mail
        .accounts
        .iter()
        .any(|account| matches!(account.sync, MailSyncState::Reading { .. }));
    let mut rows = vec![
        view.action_row(
            counts,
            (facts.work_left || mail_is_being_read).then(|| view.own(Msg::SettingsIndexStateNote)),
            lang.text(if facts.paused {
                Msg::SettingsIndexResume
            } else {
                Msg::SettingsIndexPause
            }),
            Tone::Secondary,
            SettingsMessage::TogglePause,
        ),
        load_row(view),
    ];
    if facts.unreadable > 0 {
        let text = match facts.unreadable {
            1 => lang.text(Msg::SettingsIndexErrorsOne).to_owned(),
            count => fill_template(
                lang.text(Msg::SettingsIndexErrors),
                &[("{count}", &count.to_string())],
            ),
        };
        rows.push(view.action_row(
            text,
            None,
            lang.text(Msg::SettingsIndexErrorsShow),
            Tone::Secondary,
            SettingsMessage::Select(SettingsFeature::ReadErrors),
        ));
    }
    rows
}

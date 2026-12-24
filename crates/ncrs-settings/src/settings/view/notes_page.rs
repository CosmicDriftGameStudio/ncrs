//! The Notes page: where the notes are kept, the copy in a second folder and the encryption.

use ncrs_core::notes_sync::{NotesSettings, NotesSyncDirection, NotesSyncWhen, NOTES_LOCK_MINUTES};

use ncrs_ui_kit::hermes_kit::{field_dropdown, MenuItem};
use ncrs_ui_kit::layout::SETTINGS_WIDE_CONTROL_WIDTH;
use ncrs_ui_kit::theme::size;

use super::*;
use crate::message::NotesEdit;

const SYNC_FOLDER_FIELD_ID: &str = "settings-notes-sync-folder";
const RESTORE_FIELD_ID: &str = "settings-notes-restore";

fn edit(notes_edit: NotesEdit) -> Message {
    SettingsMessage::Notes(notes_edit)
}

pub fn notes_groups<'a>(view: &SettingsView<'a>) -> Vec<Group<'a>> {
    let current = view
        .state
        .config()
        .map(|config| config.notes.settings())
        .unwrap_or_default();
    vec![
        view.group(Msg::SettingsNotesTitleFolder, vec![folder_row(view)]),
        view.group(Msg::SettingsNotesTitleSync, sync_rows(view, &current)),
        view.group(
            Msg::SettingsNotesTitleEncryption,
            encryption_rows(view, &current),
        ),
    ]
}

fn folder_row<'a>(view: &SettingsView<'a>) -> SettingRow<'a> {
    let folder = view
        .state
        .config()
        .and_then(|config| config.notes.folder.clone())
        .unwrap_or_else(|| view.home.join("Notes"));
    let mut row = view.value_row(
        Msg::SettingsRowNotesFolder,
        Some(Msg::SettingsRowNotesFolderNote),
        shown_path(&folder, view.home),
        view.palette.text,
    );
    row.config_key = Some("notes.folder".to_owned());
    row
}

/// `current` as `edit` leaves it.
fn with(current: &NotesSettings, edit: impl FnOnce(&mut NotesSettings)) -> Message {
    let mut next = current.clone();
    edit(&mut next);
    change(SettingChange::Notes(next))
}

fn sync_rows<'a>(view: &SettingsView<'a>, current: &NotesSettings) -> Vec<SettingRow<'a>> {
    let lang = view.lang;
    let typed = view
        .state
        .notes
        .sync_folder_draft
        .clone()
        .unwrap_or_else(|| {
            current
                .sync_folder
                .as_ref()
                .map(|folder| folder.to_string_lossy().into_owned())
                .unwrap_or_default()
        });
    let folder = view.row(
        Msg::SettingsRowNotesSyncFolder,
        Some(Msg::SettingsRowNotesSyncFolderNote),
        kit::mono_text_field(
            lang.text(Msg::SettingsNotesSyncFolderPlaceholder),
            &typed,
            SYNC_FOLDER_FIELD_ID,
            Some(|text| edit(NotesEdit::SyncFolderText(text))),
            edit(NotesEdit::SyncFolderSubmit),
            view.palette,
        ),
    );
    let direction = view.choice_row(
        Msg::SettingsRowNotesDirection,
        Some(Msg::SettingsRowNotesDirectionNote),
        &[NotesSyncDirection::OneWay, NotesSyncDirection::BothWays],
        current.direction,
        |direction| {
            view.own(match direction {
                NotesSyncDirection::OneWay => Msg::SettingsNotesOneWay,
                NotesSyncDirection::BothWays => Msg::SettingsNotesBothWays,
            })
        },
        |direction| with(current, |next| next.direction = direction),
    );
    let mut times = vec![NotesSyncWhen::AfterSave, NotesSyncWhen::AtStart];
    times.extend(NotesSyncWhen::INTERVALS.map(NotesSyncWhen::EveryMinutes));
    let selected = times
        .iter()
        .position(|time| *time == current.when)
        .unwrap_or_default();
    let items: Vec<MenuItem<Message>> = times
        .into_iter()
        .map(|time| {
            let name = match time {
                NotesSyncWhen::AfterSave => view.own(Msg::SettingsNotesAfterSave),
                NotesSyncWhen::AtStart => view.own(Msg::SettingsNotesAtStart),
                NotesSyncWhen::EveryMinutes(minutes) => fill_template(
                    lang.text(Msg::SettingsNotesEveryMinutes),
                    &[("{minutes}", &minutes.to_string())],
                ),
            };
            MenuItem::new(name, with(current, |next| next.when = time))
        })
        .collect();
    let when = view
        .row(
            Msg::SettingsRowNotesWhen,
            None,
            field_dropdown(size::CONTROL_WIDTH, &items, selected, view.palette),
        )
        .keyed(dropdown_key(&items, selected));
    let notes = &view.state.notes;
    let last = match (&notes.last_sync, notes.syncing) {
        (_, true) => lang.text(Msg::SettingsNotesSyncing).to_owned(),
        (Some(line), false) => line.clone(),
        (None, false) => lang.text(Msg::SettingsNotesNeverSynced).to_owned(),
    };
    let can_sync = current.sync_folder.is_some() && !notes.syncing;
    let sync_now = kit::button(
        lang.text(Msg::SettingsNotesSyncNow),
        can_sync.then(|| edit(NotesEdit::SyncNow)),
        Tone::Secondary,
        view.palette,
    );
    let last_row = view.row(
        Msg::SettingsRowNotesLastSync,
        None,
        row![status_text(last, view.palette.dim_text), sync_now]
            .spacing(spacing::M)
            .align_y(iced::alignment::Vertical::Center)
            .into(),
    );
    vec![folder, listed(direction), listed(when), last_row]
}

fn encryption_rows<'a>(view: &SettingsView<'a>, current: &NotesSettings) -> Vec<SettingRow<'a>> {
    let lang = view.lang;
    let palette = view.palette;
    let encrypt_all = view.switch_row(
        Msg::SettingsRowNotesEncryptAll,
        Some(Msg::SettingsRowNotesEncryptAllNote),
        current.encrypt_all,
        with(current, |next| next.encrypt_all = !current.encrypt_all),
    );
    let lock = view.choice_row(
        Msg::SettingsRowNotesLock,
        None,
        &NOTES_LOCK_MINUTES,
        current.lock_minutes,
        |minutes| {
            if minutes == 0 {
                view.own(Msg::SettingsNotesLockNever)
            } else {
                fill_template(
                    lang.text(Msg::SettingsNotesLockMinutes),
                    &[("{minutes}", &minutes.to_string())],
                )
            }
        },
        |minutes| with(current, |next| next.lock_minutes = minutes),
    );

    let notes = &view.state.notes;
    let (shown, label, message) = match &notes.recovery {
        Some(key) => (
            key.clone(),
            Msg::SettingsNotesHideKey,
            edit(NotesEdit::HideRecovery),
        ),
        None => (
            lang.text(Msg::SettingsNotesKeyHidden).to_owned(),
            Msg::SettingsNotesShowKey,
            edit(NotesEdit::ShowRecovery),
        ),
    };
    let recovery = view.row(
        Msg::SettingsRowNotesRecovery,
        Some(Msg::SettingsRowNotesRecoveryNote),
        button_row(
            Some(wrapped_value_text(shown, font_size::FILE, palette.text)),
            &[RowButton::new(
                lang.text(label),
                Some(message),
                Tone::Secondary,
            )],
            None,
            palette,
        ),
    );
    let restore = view.row(
        Msg::SettingsRowNotesRestore,
        Some(Msg::SettingsRowNotesRestoreNote),
        kit::mono_text_field(
            lang.text(Msg::SettingsNotesRestorePlaceholder),
            &notes.restore_draft,
            RESTORE_FIELD_ID,
            Some(|text| edit(NotesEdit::RestoreText(text))),
            edit(NotesEdit::RestoreSubmit),
            palette,
        ),
    );
    let wide_lock = SettingRow {
        control_width: Some(SETTINGS_WIDE_CONTROL_WIDTH),
        ..listed(lock)
    };
    vec![encrypt_all, wide_lock, recovery, restore]
}

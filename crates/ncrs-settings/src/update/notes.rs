//! The Notes page: the sync folder as typed, the recovery key, and what is
//! asked of the notes tab.

use std::path::PathBuf;

use iced::Task;

use super::page::{in_page, in_settings};
use crate::action::Action;
use crate::ctx::Ctx;
use crate::message::{Message, NotesEdit, SettingChange};
use crate::state::Settings;

pub fn update(
    settings: &mut Settings,
    edit: NotesEdit,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) -> Task<Message> {
    match edit {
        NotesEdit::SyncFolderText(text) => in_page(settings, |state| {
            state.notes.sync_folder_draft = Some(text);
        }),
        NotesEdit::SyncFolderSubmit => in_settings(settings, ctx, |state| {
            let draft = state.notes.sync_folder_draft.take()?;
            let mut next = state.config()?.notes.settings();
            let typed = draft.trim();
            next.sync_folder = (!typed.is_empty()).then(|| PathBuf::from(typed));
            Some(SettingChange::Notes(next))
        }),
        NotesEdit::ShowRecovery => {
            actions.push(Action::NotesRecovery);
            Task::none()
        }
        NotesEdit::HideRecovery => in_page(settings, |state| {
            state.notes.recovery = None;
        }),
        NotesEdit::RestoreText(text) => in_page(settings, |state| {
            state.notes.restore_draft = text;
        }),
        NotesEdit::RestoreSubmit => {
            if let Some(state) = settings.page.as_mut() {
                let typed = std::mem::take(&mut state.notes.restore_draft);
                if !typed.trim().is_empty() {
                    actions.push(Action::NotesRestore(typed));
                }
            }
            Task::none()
        }
        NotesEdit::SyncNow => {
            actions.push(Action::NotesSyncNow);
            Task::none()
        }
    }
}

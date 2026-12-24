//! The Index and AI pages: the folder list and the models.

use std::path::{Path, PathBuf};

use iced::Task;
use ncrs_config::config::FilingLocation;
use ncrs_config::repos::ReposSettings;
use ncrs_config::space::SpaceSettings;
use ncrs_config::SettingsFeature;
use ncrs_i18n::{fill_template, Msg};

use super::page::{in_page, in_settings};
use super::{models, on_open};
use crate::action::Action;
use crate::ctx::Ctx;
use crate::facts::ModelKind;
use crate::focus::Area;
use crate::folders::{self, AddAs};
use crate::message::{AiModelMessage, Message, SettingChange, SettingsMessage};
use crate::model_removal::remove_model_files;
use crate::question::Asking;
use crate::settings::view::{space_list_target, space_without, ListTarget};
use crate::settings::{SettingsState, SpaceSelection};
use crate::state::Settings;

pub fn update(
    settings: &mut Settings,
    message: SettingsMessage,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) -> Task<Message> {
    match message {
        SettingsMessage::AddFolder(kind) => actions.push(Action::PickFolder(kind)),
        SettingsMessage::SpaceListKey(key) => return space_list_key(settings, key, ctx, actions),
        SettingsMessage::SelectSpaceFolder { kind, position } => {
            return in_page(settings, |state| {
                state.space_selected = Some(SpaceSelection { kind, position })
            })
        }
        SettingsMessage::RemoveSelectedSpaceFolder(kind) => {
            let of_list = settings
                .page
                .as_ref()
                .and_then(|state| state.space_selected)
                .filter(|chosen| chosen.kind == kind);
            if let Some(selected) = of_list {
                return remove_space_folder(settings, ctx, selected);
            }
        }
        SettingsMessage::FolderPicked { path: None, .. } => {}
        SettingsMessage::FolderPicked {
            kind,
            path: Some(path),
        } if ctx.sandbox_active => actions.push(Action::GrantFolder { kind, path }),
        SettingsMessage::FolderPicked {
            kind: kind @ (AddAs::RepoSource | AddAs::RepoSkip),
            path: Some(path),
        }
        | SettingsMessage::FolderGranted {
            kind: kind @ (AddAs::RepoSource | AddAs::RepoSkip),
            path,
            result: Ok(()),
        } => {
            return change_repos(settings, ctx, |current| {
                repos_with_folder(current, kind, canonical(path))
            })
        }
        SettingsMessage::FolderPicked {
            kind: kind @ (AddAs::SpaceRegenerable | AddAs::SpaceNeverTouch),
            path: Some(path),
        }
        | SettingsMessage::FolderGranted {
            kind: kind @ (AddAs::SpaceRegenerable | AddAs::SpaceNeverTouch),
            path,
            result: Ok(()),
        } => {
            return change_space(settings, ctx, |current| {
                folders::space_with_folder(current, kind, canonical(path))
            })
        }
        SettingsMessage::ScanRepos => actions.push(Action::ScanRepos),
        SettingsMessage::FolderPicked {
            kind: AddAs::Favourite,
            path: Some(path),
        }
        | SettingsMessage::FolderGranted {
            kind: AddAs::Favourite,
            path,
            result: Ok(()),
        } => actions.push(Action::AddFavourite(canonical(path))),
        SettingsMessage::FolderPicked {
            kind: AddAs::Indexed,
            path: Some(path),
        }
        | SettingsMessage::FolderGranted {
            kind: AddAs::Indexed,
            path,
            result: Ok(()),
        } => return change_locations(settings, ctx, |list| folders::added(list, canonical(path))),
        SettingsMessage::FolderGranted {
            path,
            result: Err(reason),
            ..
        } => {
            settings.failure = Some(fill_template(
                ctx.lang.text(Msg::GrantFailed),
                &[("{folder}", &path.to_string_lossy()), ("{reason}", &reason)],
            ));
        }
        SettingsMessage::RemoveFolder(path) => {
            return change_locations(settings, ctx, |list| folders::removed(list, &path));
        }
        SettingsMessage::AddOwnDetail(detail) => {
            return in_settings(settings, ctx, |state| {
                state.submit(crate::message::SettingField::Own(detail))
            })
        }
        SettingsMessage::FactsLoaded(loaded) => {
            let was_failing = settings
                .page
                .as_ref()
                .and_then(|state| state.loaded.as_ref())
                .is_some_and(|before| before.error.is_some());
            if let (Some(reason), false) = (&loaded.error, was_failing) {
                actions.push(Action::ShowNotice(fill_template(
                    ctx.lang.text(Msg::SettingsFactsReadFailed),
                    &[("{reason}", reason)],
                )));
            }
            return in_page(settings, |state| {
                state.loaded = Some(loaded);
                state.facts_in_flight = false;
            });
        }
        SettingsMessage::MailFactsLoaded(facts) => {
            return in_page(settings, |state| state.mail_facts = Some(facts));
        }
        SettingsMessage::TogglePause => actions.push(Action::TogglePause),
        SettingsMessage::ToggleIndexMore => {
            return in_page(settings, |state| {
                state.index_more_open = !state.index_more_open;
            })
        }
        SettingsMessage::OpenAiModel => {
            return models::update_ai(settings, AiModelMessage::Open, ctx, actions);
        }
        SettingsMessage::AskRemoveModel(kind) => {
            let folder = models_dir(kind, ctx);
            return in_page(settings, |state| {
                state.ask(Asking::RemoveModel { kind, folder });
            });
        }
        SettingsMessage::ModelRemoved { kind, result } => {
            return model_removed(settings, kind, result, ctx, actions);
        }
        _ => {}
    }
    Task::none()
}

/// The folder as the rules compare it; one that cannot be resolved is kept as
/// the dialog gave it.
fn canonical(path: PathBuf) -> PathBuf {
    ncrs_intake::canonical_path(&path).unwrap_or(path)
}

/// Writes the list `edit` makes of the list in the file. Nothing when the
/// file does not load: then nothing can be written.
fn change_locations(
    settings: &mut Settings,
    ctx: &Ctx<'_>,
    edit: impl FnOnce(&[FilingLocation]) -> Vec<FilingLocation>,
) -> Task<Message> {
    in_settings(settings, ctx, |state| {
        let current = &state.config()?.filing.locations;
        Some(SettingChange::Locations(edit(current)))
    })
}

fn change_repos(
    settings: &mut Settings,
    ctx: &Ctx<'_>,
    edit: impl FnOnce(&ReposSettings) -> ReposSettings,
) -> Task<Message> {
    in_settings(settings, ctx, |state| {
        Some(SettingChange::Repos(edit(&state.config()?.repos)))
    })
}

/// `path` as a search folder, or its name as a name the search skips; what is
/// there already stays as it is.
fn repos_with_folder(current: &ReposSettings, kind: AddAs, path: PathBuf) -> ReposSettings {
    let mut next = current.clone();
    match kind {
        AddAs::RepoSource if !next.sources.contains(&path) => next.sources.push(path),
        AddAs::RepoSkip => {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .filter(|name| !next.skip.contains(name));
            next.skip.extend(name);
        }
        AddAs::RepoSource
        | AddAs::Indexed
        | AddAs::Favourite
        | AddAs::SpaceRegenerable
        | AddAs::SpaceNeverTouch
        | AddAs::SpaceHome => {}
    }
    next
}

fn target_under_focus(state: &SettingsState, home: &Path) -> Option<ListTarget> {
    if state.feature != SettingsFeature::Space || state.focus.area != Area::Rows {
        return None;
    }
    space_list_target(
        state.focus.row,
        &state.config()?.space,
        &state.space_drives,
        state.sandboxed,
        home,
    )
}

/// ⌘N and ⌫ on the Platz page: add to the folder list under the cursor, or remove the folder there.
fn space_list_key(
    settings: &mut Settings,
    key: crate::message::SpaceListKey,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) -> Task<Message> {
    use crate::message::SpaceListKey;

    let Some(state) = settings.page.as_ref() else {
        return Task::none();
    };
    if state.focus.field || !state.query.is_empty() {
        return Task::none();
    }
    let Some(target) = target_under_focus(state, ctx.home) else {
        return Task::none();
    };
    match (key, target.folder) {
        (SpaceListKey::Add, _) => {
            actions.push(Action::PickFolder(target.kind));
            Task::none()
        }
        (SpaceListKey::Remove, Some(position)) => remove_space_folder(
            settings,
            ctx,
            SpaceSelection {
                kind: target.kind,
                position,
            },
        ),
        (SpaceListKey::Remove, None) => Task::none(),
    }
}

/// Writes the settings without the selected entry; the selection goes, as the places move up.
fn remove_space_folder(
    settings: &mut Settings,
    ctx: &Ctx<'_>,
    selected: SpaceSelection,
) -> Task<Message> {
    on_open(&mut settings.page, |state| state.space_selected = None);
    change_space(settings, ctx, |before| {
        space_without(before, selected.kind, selected.position, ctx.home)
    })
}

/// `current` with the names of `drives` added to the drives it knows.
pub(in crate::update) fn with_drives_remembered(
    current: &SpaceSettings,
    drives: &[crate::message::DriveRow],
) -> SpaceSettings {
    let mut next = current.clone();
    for drive in drives {
        if !next.known_drives.contains(&drive.name) {
            next.known_drives.push(drive.name.clone());
        }
    }
    next
}

/// Keeps the folder under the keyboard focus as the selection, so that the "Remove" button, which
/// takes the focus itself when it is clicked, still knows it.
pub(in crate::update) fn track_space_selection(state: &mut SettingsState, home: &Path) {
    if let Some(ListTarget {
        kind,
        folder: Some(position),
    }) = target_under_focus(state, home)
    {
        state.space_selected = Some(SpaceSelection { kind, position });
    }
}

fn change_space(
    settings: &mut Settings,
    ctx: &Ctx<'_>,
    edit: impl FnOnce(&SpaceSettings) -> SpaceSettings,
) -> Task<Message> {
    in_settings(settings, ctx, |state| {
        Some(SettingChange::Space(edit(&state.config()?.space)))
    })
}

fn models_dir(kind: ModelKind, ctx: &Ctx<'_>) -> Option<PathBuf> {
    match kind {
        ModelKind::Ocr => ctx.ocr_models_dir.clone(),
        ModelKind::Ai => ctx.ai_models_dir.clone(),
    }
}

pub fn remove_model(kind: ModelKind, ctx: &Ctx<'_>) -> Task<Message> {
    let Some(dir) = models_dir(kind, ctx) else {
        return Task::none();
    };
    Task::perform(
        async move { tokio::task::spawn_blocking(move || remove_model_files(kind, &dir)).await },
        move |joined| {
            Message::Settings(SettingsMessage::ModelRemoved {
                kind,
                result: joined.unwrap_or_else(|join| Err(join.to_string())),
            })
        },
    )
}

fn model_removed(
    settings: &mut Settings,
    kind: ModelKind,
    result: Result<(), String>,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) -> Task<Message> {
    match result {
        Ok(()) => match kind {
            ModelKind::Ocr => {
                on_open(&mut settings.page, |state| state.ocr_models_present = false);
            }
            ModelKind::Ai => {
                on_open(&mut settings.page, |state| state.ai_model_present = false);
                actions.push(Action::RefreshAiModel);
            }
        },
        Err(reason) => actions.push(Action::ShowNotice(fill_template(
            ctx.lang.text(Msg::SettingsModelRemoveFailed),
            &[("{reason}", &reason)],
        ))),
    }
    Task::none()
}

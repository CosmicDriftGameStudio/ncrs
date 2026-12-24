use std::path::{Path, PathBuf};

use iced::Task;
use ncrs_ai::LOCAL_MODEL;

use crate::action::Action;
use crate::ai_model::view::CANCEL_FOCUS as AI_CANCEL_FOCUS;
use crate::ai_model::{
    model_is_installed, AiModelCard, DownloadError as AiDownloadError, InstallOutcome,
};
use crate::ctx::Ctx;
use crate::facts::ModelKind;
use crate::message::{AiModelMessage, Message, OcrModelsMessage, SettingChange};
use crate::ocr_models::view::CANCEL_FOCUS as OCR_CANCEL_FOCUS;
use crate::ocr_models::{DownloadError, OcrModelsCard};
use crate::open_vsx::FetchError;
use crate::question::Asking;
use crate::state::Settings;
use crate::write::write_setting;

pub fn update_ocr(
    settings: &mut Settings,
    message: OcrModelsMessage,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) -> Task<Message> {
    match message {
        OcrModelsMessage::Open => open_ocr(settings, ctx, actions),
        OcrModelsMessage::Close => close_ocr(settings),
        OcrModelsMessage::Download => start_ocr_download(settings, ctx),
        OcrModelsMessage::Progress => Task::none(),
        OcrModelsMessage::SetDetails(open) => {
            if let Some(card) = settings.ocr_models.as_mut() {
                card.set_details(open);
            }
            Task::none()
        }
        OcrModelsMessage::CopyPath => settings
            .ocr_models
            .as_ref()
            .and_then(OcrModelsCard::target)
            .map_or_else(Task::none, |dir| {
                iced::clipboard::write(dir.to_string_lossy().into_owned())
            }),
        OcrModelsMessage::ShowInPanel => {
            let shown = settings
                .ocr_models
                .take()
                .and_then(|card| card.first_model_file());
            actions.extend(shown.map(Action::ShowModelInPanel));
            Task::none()
        }
        OcrModelsMessage::Delete => {
            let dir = settings
                .ocr_models
                .as_ref()
                .and_then(|card| card.target().map(Path::to_path_buf));
            if ask_to_remove(settings, ModelKind::Ocr, dir) {
                settings.ocr_models = None;
            }
            Task::none()
        }
        OcrModelsMessage::Downloaded { generation, result } => {
            ocr_downloaded(settings, generation, result, actions)
        }
    }
}

/// Only asks. Nothing is sent before the download button is pressed.
fn open_ocr(settings: &mut Settings, ctx: &Ctx<'_>, actions: &mut Vec<Action>) -> Task<Message> {
    if ctx.dialog_open {
        return Task::none();
    }
    actions.push(Action::CloseContextMenu);
    settings.ocr_models_generation = settings.ocr_models_generation.wrapping_add(1);
    actions.push(Action::SetDialogFocus(OCR_CANCEL_FOCUS));
    let target = ctx.ocr_models_dir.clone();
    settings.ocr_models = Some(if ocr_models_present(ctx.ocr_models_dir.as_deref()) {
        OcrModelsCard::installed(target)
    } else {
        OcrModelsCard::new(target)
    });
    Task::none()
}

/// Whether the folder of the OCR models has files in it.
pub fn ocr_models_present(models_dir: Option<&Path>) -> bool {
    models_dir.is_some_and(|dir| dir.read_dir().is_ok_and(|mut files| files.next().is_some()))
}

/// Not while the files are written: closing would leave a download nobody
/// reports on.
fn close_ocr(settings: &mut Settings) -> Task<Message> {
    if settings.ocr_models_download_runs() {
        return Task::none();
    }
    settings.ocr_models = None;
    Task::none()
}

fn start_ocr_download(settings: &mut Settings, ctx: &Ctx<'_>) -> Task<Message> {
    let Some(target) = settings.ocr_models.as_mut().and_then(OcrModelsCard::start) else {
        return Task::none();
    };
    let received = settings.ocr_models.as_ref().map(OcrModelsCard::received);
    let generation = settings.ocr_models_generation;
    let download = ctx.services.download_ocr_models;
    Task::perform(
        tokio::task::spawn_blocking(move || download(&target, &received.unwrap_or_default())),
        move |joined| {
            let result = joined.unwrap_or_else(|join| {
                Err(DownloadError::Network(FetchError::Network(
                    join.to_string(),
                )))
            });
            Message::OcrModels(OcrModelsMessage::Downloaded { generation, result })
        },
    )
}

fn ocr_downloaded(
    settings: &mut Settings,
    generation: u64,
    result: Result<(), DownloadError>,
    actions: &mut Vec<Action>,
) -> Task<Message> {
    if generation != settings.ocr_models_generation {
        return Task::none();
    }
    let Some(card) = settings.ocr_models.as_mut() else {
        return Task::none();
    };
    if !card.finish(result) {
        return Task::none();
    }
    if let Some(page) = settings.page.as_mut() {
        page.ocr_models_present = true;
    }
    actions.push(Action::ReadTextlessAgain);
    Task::none()
}

pub fn update_ai(
    settings: &mut Settings,
    message: AiModelMessage,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) -> Task<Message> {
    match message {
        AiModelMessage::Progress => Task::none(),
        AiModelMessage::TurnOn => {
            settings.ai_model = None;
            write_setting(settings, SettingChange::HermesSwitch(true), ctx)
        }
        AiModelMessage::SetDetails(open) => {
            if let Some(card) = settings.ai_model.as_mut() {
                card.set_details(open);
            }
            Task::none()
        }
        AiModelMessage::CopyPath => settings
            .ai_model
            .as_ref()
            .and_then(AiModelCard::target)
            .map_or_else(Task::none, |dir| {
                iced::clipboard::write(dir.to_string_lossy().into_owned())
            }),
        AiModelMessage::CopyChecksum => iced::clipboard::write(LOCAL_MODEL.sha256.to_owned()),
        AiModelMessage::ShowInPanel => {
            let shown = settings.ai_model.take().and_then(|card| card.model_file());
            actions.extend(shown.map(Action::ShowModelInPanel));
            Task::none()
        }
        AiModelMessage::Delete => {
            let dir = settings
                .ai_model
                .as_ref()
                .and_then(|card| card.target().map(Path::to_path_buf));
            if ask_to_remove(settings, ModelKind::Ai, dir) {
                settings.ai_model = None;
            }
            Task::none()
        }
        AiModelMessage::Open => open_ai(settings, ctx, actions),
        AiModelMessage::Close => close_ai(settings),
        AiModelMessage::Download => start_ai_download(settings, ctx),
        AiModelMessage::Stop => {
            if let Some(card) = settings.ai_model.as_mut() {
                card.stop();
            }
            Task::none()
        }
        AiModelMessage::Downloaded { generation, result } => {
            ai_downloaded(settings, generation, result, ctx, actions)
        }
    }
}

/// The question before the files are deleted lives on the open settings page;
/// without one the card stays and nothing is asked.
fn ask_to_remove(settings: &mut Settings, kind: ModelKind, folder: Option<PathBuf>) -> bool {
    let Some(state) = settings.page.as_mut() else {
        return false;
    };
    state.ask(Asking::RemoveModel { kind, folder });
    true
}

fn open_ai(settings: &mut Settings, ctx: &Ctx<'_>, actions: &mut Vec<Action>) -> Task<Message> {
    if ctx.dialog_open {
        return Task::none();
    }
    actions.push(Action::CloseContextMenu);
    settings.ai_model_generation = settings.ai_model_generation.wrapping_add(1);
    actions.push(Action::SetDialogFocus(AI_CANCEL_FOCUS));
    let target = ctx.ai_models_dir.clone();
    let has_partial = target
        .as_deref()
        .is_some_and(|dir| ncrs_ai::has_partial_download(dir, &ncrs_ai::LOCAL_MODEL));
    settings.ai_model = Some(if target.as_deref().is_some_and(model_is_installed) {
        AiModelCard::installed(target).offering_turn_on(!ctx.hermes_on)
    } else {
        AiModelCard::new(target, has_partial)
    });
    Task::none()
}

/// Not while the file is written: stopping comes first, then closing.
fn close_ai(settings: &mut Settings) -> Task<Message> {
    if settings.ai_model_download_runs() {
        return Task::none();
    }
    settings.ai_model = None;
    Task::none()
}

pub fn press_ai_model_button(
    settings: &mut Settings,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) -> Task<Message> {
    if settings.ai_model_download_runs() {
        return update_ai(settings, AiModelMessage::Stop, ctx, actions);
    }
    start_ai_download(settings, ctx)
}

fn start_ai_download(settings: &mut Settings, ctx: &Ctx<'_>) -> Task<Message> {
    let Some(job) = settings.ai_model.as_mut().and_then(AiModelCard::start) else {
        return Task::none();
    };
    let generation = settings.ai_model_generation;
    let download = ctx.services.download_ai_model;
    Task::perform(
        tokio::task::spawn_blocking(move || download(&job)),
        move |joined| {
            let result = joined.unwrap_or_else(|join| {
                Err(AiDownloadError::Network(FetchError::Network(
                    join.to_string(),
                )))
            });
            Message::AiModel(AiModelMessage::Downloaded { generation, result })
        },
    )
}

fn ai_downloaded(
    settings: &mut Settings,
    generation: u64,
    result: Result<(), AiDownloadError>,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) -> Task<Message> {
    if generation != settings.ai_model_generation {
        return Task::none();
    }
    let Some(card) = settings.ai_model.as_mut() else {
        return Task::none();
    };
    if !card.finish(result) {
        return Task::none();
    }
    if let Some(page) = settings.page.as_mut() {
        page.ai_model_present = true;
    }
    actions.push(Action::SetDialogFocus(AI_CANCEL_FOCUS));
    actions.push(Action::RefreshAiModel);
    // The switch is the user's: a download does not flip it.
    let outcome = if ctx.hermes_on {
        InstallOutcome::InUse
    } else {
        InstallOutcome::StillOff
    };
    if let Some(open_card) = settings.ai_model.as_mut() {
        open_card.set_outcome(outcome);
    }
    Task::none()
}

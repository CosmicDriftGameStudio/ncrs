//! The own server of the AI page (key, test, save, agreement) and the Usage page's log.

use iced::Task;
use ncrs_ai::{ConsentPurpose, Secret};
use ncrs_config::config::check_ai_endpoint;
use ncrs_i18n::{fill_template, Msg};

use super::page::{in_page, in_settings};
use crate::ai_server::{AiCheckJob, AiCheckResult};
use crate::ctx::Ctx;
use crate::message::{Message, SettingField, SettingsMessage};
use crate::settings::{AiCheck, FieldProblem, SettingsState, USAGE_PERIODS};
use crate::state::Settings;

pub fn update(settings: &mut Settings, message: SettingsMessage, ctx: &Ctx<'_>) -> Task<Message> {
    match message {
        SettingsMessage::AiKey(key) => in_page(settings, |state| state.type_key(key)),
        SettingsMessage::ConfirmAiConsent(purpose) => {
            in_settings(settings, ctx, |state| state.agree_to_server(purpose))
        }
        SettingsMessage::WithdrawAiConsent(purpose) => {
            in_settings(settings, ctx, |state| state.withdraw_from_server(purpose))
        }
        SettingsMessage::WithdrawAllAiConsent => in_settings(settings, ctx, |state| {
            let any_given = ConsentPurpose::ALL
                .into_iter()
                .any(|purpose| state.server_agreed(purpose) == Some(true));
            any_given
                .then(|| state.withdraw_all_from_server())
                .flatten()
        }),
        SettingsMessage::SetConsentDetails { purpose, open } => in_page(settings, |state| {
            state.set_consent_details(purpose, open);
        }),
        SettingsMessage::TestAiServer => test_server(settings, ctx),
        SettingsMessage::AiChecked { endpoint, result } => {
            in_page(settings, |state| state.checked(&endpoint, result))
        }
        SettingsMessage::SaveServer => in_settings(settings, ctx, SettingsState::save_server),
        SettingsMessage::AiKeyStored(Ok(())) => Task::none(),
        SettingsMessage::AiKeyStored(Err(reason)) => {
            settings.failure = Some(fill_template(
                ctx.lang.text(Msg::SettingsAiKeyNotStored),
                &[("{reason}", &reason)],
            ));
            Task::none()
        }
        SettingsMessage::UsagePeriod(days) => in_page(settings, |state| {
            state.usage_days = days;
            state.usage_day = None;
        }),
        SettingsMessage::UsageSelectDay(step) => {
            in_page(settings, |state| state.select_usage_day(step))
        }
        SettingsMessage::UsageToggleDayTable => in_page(settings, |state| {
            state.usage_day_table_open = !state.usage_day_table_open;
        }),
        SettingsMessage::UsageToggleSort => in_page(settings, |state| {
            state.usage_tokens_ascending = !state.usage_tokens_ascending;
        }),
        SettingsMessage::UsageLoaded(sums, problem) => in_page(settings, |state| {
            state.usage = Some(sums);
            state.usage_problem = problem;
        }),
        _ => Task::none(),
    }
}

fn test_server(settings: &mut Settings, ctx: &Ctx<'_>) -> Task<Message> {
    let Some(state) = settings.page.as_mut() else {
        return Task::none();
    };
    let endpoint = state.typed_endpoint();
    let endpoint_problem = if endpoint.is_empty() {
        Some(FieldProblem::Needed)
    } else {
        check_ai_endpoint(&endpoint)
            .err()
            .map(FieldProblem::Endpoint)
    };
    if let Some(problem) = endpoint_problem {
        state.problems.insert(SettingField::AiEndpoint, problem);
        return Task::none();
    }
    if state.ai_check == AiCheck::Asking {
        return Task::none();
    }
    state.ai_check = AiCheck::Asking;
    let job = AiCheckJob {
        endpoint: endpoint.clone(),
        typed_key: state.ai_key.clone(),
        sandboxed: state.sandboxed,
    };
    let check = ctx.services.check_ai_server;
    Task::perform(
        tokio::task::spawn_blocking(move || check(&job)),
        move |joined| {
            let result = joined.unwrap_or(AiCheckResult::NoAnswer);
            Message::Settings(SettingsMessage::AiChecked { endpoint, result })
        },
    )
}

/// Keeps the key typed in the dialog once the address it belongs to is
/// written, so a key never sits in the keychain for an address that was
/// refused.
pub fn keep_key(endpoint: String, key: Secret, sandboxed: bool, ctx: &Ctx<'_>) -> Task<Message> {
    let store = ctx.services.store_ai_key;
    Task::perform(
        tokio::task::spawn_blocking(move || store(&endpoint, sandboxed, &key)),
        |joined| {
            let result = joined.unwrap_or_else(|join| Err(join.to_string()));
            Message::Settings(SettingsMessage::AiKeyStored(result))
        },
    )
}

/// Reads the usage log when the Usage page is opened.
pub fn load_usage(ctx: &Ctx<'_>) -> Task<Message> {
    let log = ctx.usage_log.clone();
    Task::perform(
        tokio::task::spawn_blocking(move || {
            ncrs_ai::usage_summaries(log.as_deref(), &USAGE_PERIODS)
        }),
        |joined| {
            let (sums, problem) = joined.unwrap_or_default();
            Message::Settings(SettingsMessage::UsageLoaded(sums, problem))
        },
    )
}

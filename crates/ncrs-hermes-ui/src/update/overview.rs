use iced::Task;
use ncrs_filing::filing::{FilingMessage, FilingModule};

use crate::action::Action;
use crate::ctx::Ctx;
use crate::message::{HermesOverviewMessage, Message};
use crate::state::Hermes;
use crate::ui::hermes_overview::START_OVER_CANCEL_FOCUS;

/// What the buttons for the protection of the index ask for.
pub fn update(
    hermes: &mut Hermes,
    message: HermesOverviewMessage,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) -> Task<Message> {
    match message {
        HermesOverviewMessage::SetLoad(load) => actions.push(Action::SetLoad(load)),
        HermesOverviewMessage::EnterRecoveryKey => {
            return super::lifecycle::update_filing(
                hermes,
                FilingMessage::AskKeyAgain,
                ctx,
                actions,
            );
        }
        HermesOverviewMessage::EncryptNow => {
            actions.push(Action::ChangeProtection(FilingModule::begin_encrypting));
        }
        HermesOverviewMessage::AskStartOver => {
            let can_ask = hermes
                .filing
                .as_ref()
                .is_some_and(FilingModule::can_start_over)
                && !ctx.jobs_busy
                && !hermes
                    .filing
                    .as_ref()
                    .is_some_and(FilingModule::index_work_running)
                && !ctx.hermes_is_restarting;
            if can_ask {
                actions.push(Action::OpenStartOverDialog(START_OVER_CANCEL_FOCUS));
            }
        }
        HermesOverviewMessage::CancelStartOver => actions.push(Action::CloseStartOverDialog),
        HermesOverviewMessage::ConfirmStartOver => {
            if ctx.start_over_dialog_open {
                actions.push(Action::CloseStartOverDialog);
                actions.push(Action::ChangeProtection(FilingModule::begin_starting_over));
                // The old index is gone; the new one is made after the choice.
                hermes
                    .index_setup
                    .get_or_insert_with(crate::index_setup::IndexSetup::new);
            }
        }
        HermesOverviewMessage::TryAgain => actions.push(Action::RestartHermesModule),
        HermesOverviewMessage::OpenIndexSetup => {
            return super::index_setup::open(hermes, ctx, actions);
        }
        HermesOverviewMessage::IndexSetup(inner) => {
            return super::index_setup::update(hermes, inner, ctx, actions);
        }
    }
    Task::none()
}

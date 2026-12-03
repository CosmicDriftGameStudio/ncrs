//! The activity page: reads the latest runs, folds them open, takes a run
//! back and asks what becomes of the rules of an automatic mail run that was
//! taken back.

use iced::Task;
use ncrs_core::INDEX_NOT_OPEN;
use ncrs_filing::filing::{undo_activity_mail, undo_activity_run, ActivityUndo, FilingModule};
use ncrs_filing::sorting::MailServer;
use ncrs_i18n::Msg;
use ncrs_index::{RuleStage, UNCHANGED_OKS_FOR_AUTOMATIC};

use super::status::open_waiting;
use crate::action::Action;
use crate::activity_page::ActivityPage;
use crate::ctx::Ctx;
use crate::message::{ActivityMessage, HermesPage, Message, RulesMessage};
use crate::state::Hermes;

/// Enter on the activity page has something to do: a question is up, or items wait for the user
/// ("Plan zeigen"). Otherwise the key stays with the button that has the focus.
pub fn enter_has_work(hermes: &Hermes) -> bool {
    hermes
        .activity
        .as_ref()
        .is_some_and(ActivityPage::dialog_is_open)
        || hermes.automatic.is_asking()
        || hermes.filing_status.waiting() > 0
}

pub fn open(hermes: &mut Hermes, ctx: &Ctx<'_>, actions: &mut Vec<Action>) -> Task<Message> {
    if hermes.activity.is_some() {
        return Task::none();
    }
    actions.push(Action::CloseContextMenu);
    hermes.activity_generation = hermes.activity_generation.wrapping_add(1);
    let accounts = ctx
        .mail_accounts
        .iter()
        .map(|account| (account.id.clone(), account.name.clone()))
        .collect();
    hermes.activity = Some(ActivityPage::new().with_accounts(accounts));
    let task = read(hermes);
    if task.is_none() {
        if let Some(page) = hermes.activity.as_mut() {
            page.failed(INDEX_NOT_OPEN.to_owned());
        }
    }
    task.unwrap_or_else(Task::none)
}

/// Reads the runs again, for the page that is up.
pub(in crate::update) fn read(hermes: &Hermes) -> Option<Task<Message>> {
    let generation = hermes.activity_generation;
    let limit = hermes.activity.as_ref().map_or(0, ActivityPage::limit);
    let reader = hermes
        .filing
        .as_ref()
        .and_then(FilingModule::activity_reader)?;
    let stages_reader = hermes
        .filing
        .as_ref()
        .and_then(FilingModule::activity_reader)?;
    let oldest_reader = hermes
        .filing
        .as_ref()
        .and_then(FilingModule::activity_reader)?;
    Some(Task::batch([
        Task::perform(
            tokio::task::spawn_blocking(move || oldest_reader.read_oldest_run_at()),
            move |joined| {
                Message::Activity(ActivityMessage::OldestRunLoaded {
                    generation,
                    result: joined.unwrap_or_else(|err| Err(err.to_string())),
                })
            },
        ),
        Task::perform(
            tokio::task::spawn_blocking(move || reader.read(limit)),
            move |joined| {
                Message::Activity(ActivityMessage::Loaded {
                    generation,
                    result: joined.unwrap_or_else(|err| Err(err.to_string())),
                })
            },
        ),
        Task::perform(
            tokio::task::spawn_blocking(move || stages_reader.read_rule_stages()),
            move |joined| {
                Message::Activity(ActivityMessage::StagesLoaded {
                    generation,
                    result: joined.unwrap_or_else(|err| Err(err.to_string())),
                })
            },
        ),
    ]))
}

pub fn update(
    hermes: &mut Hermes,
    message: ActivityMessage,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) -> Task<Message> {
    match message {
        ActivityMessage::Loaded { generation, result } => {
            if generation == hermes.activity_generation {
                if let Some(page) = hermes.activity.as_mut() {
                    match result {
                        Ok(batches) => page.loaded(batches),
                        Err(detail) => page.failed(detail),
                    }
                }
            }
        }
        ActivityMessage::ShowFile(path) => actions.push(Action::RevealFile(path)),
        ActivityMessage::ShowMail(mail) => actions.push(Action::ShowMail(mail)),
        ActivityMessage::OpenWaiting => open_waiting(hermes, actions),
        ActivityMessage::OpenAccounts => actions.push(Action::OpenAccounts),
        ActivityMessage::OpenReadErrors => actions.push(Action::ShowPage(HermesPage::Inspection)),
        ActivityMessage::ToggleRun(run) => {
            if let Some(page) = hermes.activity.as_mut() {
                page.toggle(run);
            }
        }
        ActivityMessage::AskUndo(run) => {
            if let Some(page) = hermes.activity.as_mut() {
                page.ask_undo(run);
            }
        }
        ActivityMessage::AskUndoMail { run, mail } => {
            if let Some(page) = hermes.activity.as_mut() {
                page.ask_undo_mail(run, mail);
            }
        }
        ActivityMessage::OldestRunLoaded { generation, result } => {
            if generation == hermes.activity_generation {
                if let (Some(page), Ok(oldest)) = (hermes.activity.as_mut(), result) {
                    page.set_older_runs_until(oldest);
                }
            }
        }
        ActivityMessage::StagesLoaded { generation, result } => {
            if generation == hermes.activity_generation {
                if let (Some(page), Ok(stages)) = (hermes.activity.as_mut(), result) {
                    page.set_stages(stages);
                }
            }
        }
        ActivityMessage::CancelUndo => {
            if let Some(page) = hermes.activity.as_mut() {
                page.cancel_undo();
            }
        }
        ActivityMessage::ConfirmUndo => return confirm_undo(hermes, ctx, actions),
        ActivityMessage::Enter => {
            let open_page = hermes.activity.as_ref();
            let asking = open_page
                .is_some_and(|shown| shown.asked_batch().is_some() || shown.asked_mail().is_some());
            let has_question = open_page.is_some_and(|shown| shown.question().is_some());
            return if asking {
                confirm_undo(hermes, ctx, actions)
            } else if has_question {
                return_rule_to_ok(hermes, actions)
            } else if let Some(ask) = hermes.automatic.current() {
                let enough = ask.oks >= UNCHANGED_OKS_FOR_AUTOMATIC;
                super::rules::update(hermes, RulesMessage::AutomaticAnswer(enough), ctx, actions)
            } else {
                open_waiting(hermes, actions);
                Task::none()
            };
        }
        ActivityMessage::Undone { generation, result } => {
            return undone(hermes, generation, result, actions);
        }
        ActivityMessage::ReturnRuleToOk => return return_rule_to_ok(hermes, actions),
        ActivityMessage::ChangeRule => {
            let asked = hermes
                .activity
                .as_mut()
                .and_then(ActivityPage::take_question);
            if let Some(question) = asked {
                hermes.rule_to_edit = Some(question.rule);
                actions.push(Action::ShowPage(HermesPage::Sorting));
            }
        }
        ActivityMessage::LeaveRule => {
            if let Some(page) = hermes.activity.as_mut() {
                page.take_question();
            }
        }
        ActivityMessage::ShowAll => {
            if let Some(page) = hermes.activity.as_mut() {
                page.show_all();
            }
            return read(hermes).unwrap_or_else(Task::none);
        }
        ActivityMessage::SetRuleWithOk(rule) => return set_rule_with_ok(hermes, rule, actions),
        ActivityMessage::RuleStageSet(result) => match result {
            Ok(()) => {
                actions.push(Action::RulesChanged);
                return read(hermes).unwrap_or_else(Task::none);
            }
            Err(detail) => actions.push(Action::ShowError(detail)),
        },
    }
    Task::none()
}

fn confirm_undo(hermes: &mut Hermes, ctx: &Ctx<'_>, actions: &mut Vec<Action>) -> Task<Message> {
    let Some(page) = hermes.activity.as_mut() else {
        return Task::none();
    };
    let asked_mail = page
        .asked_mail()
        .map(|(batch, mail)| (batch.run, mail.mail));
    let is_mail_run =
        asked_mail.is_some() || page.asked_batch().is_some_and(|batch| batch.mail.is_some());
    let server = ctx.mail_server.clone();
    if is_mail_run && server.is_none() {
        page.cancel_undo();
        actions.push(Action::ShowError(
            ctx.lang.text(Msg::ActivityUndoNoMailServer).to_owned(),
        ));
        return Task::none();
    }
    let Some(access) = hermes
        .filing
        .as_ref()
        .and_then(|module| module.sorting_access(std::sync::Arc::clone(&ctx.trash.0)))
    else {
        page.cancel_undo();
        actions.push(Action::ShowError(INDEX_NOT_OPEN.to_owned()));
        return Task::none();
    };
    let generation = hermes.activity_generation;
    let done = move |joined: Result<Result<ActivityUndo, String>, tokio::task::JoinError>| {
        Message::Activity(ActivityMessage::Undone {
            generation,
            result: joined.unwrap_or_else(|err| Err(err.to_string())),
        })
    };
    if asked_mail.is_some() {
        let Some((run, mail)) = page.begin_undo_mail() else {
            return Task::none();
        };
        return Task::perform(
            tokio::task::spawn_blocking(move || match server.as_deref() {
                Some(found) => undo_activity_mail(&access, found, run, mail),
                None => Err(INDEX_NOT_OPEN.to_owned()),
            }),
            done,
        );
    }
    let Some(run) = page.begin_undo() else {
        return Task::none();
    };
    Task::perform(
        tokio::task::spawn_blocking(move || {
            let server_ref: Option<&dyn MailServer> = if is_mail_run {
                server.as_deref().map(|found| -> &dyn MailServer { found })
            } else {
                None
            };
            undo_activity_run(&access, server_ref, run)
        }),
        done,
    )
}

fn undone(
    hermes: &mut Hermes,
    generation: u64,
    result: Result<ncrs_filing::filing::ActivityUndo, String>,
    actions: &mut Vec<Action>,
) -> Task<Message> {
    if generation != hermes.activity_generation {
        return Task::none();
    }
    let Some(page) = hermes.activity.as_mut() else {
        return Task::none();
    };
    match result {
        Ok(report) => {
            page.undone(&report);
            actions.extend([Action::ReloadPanels, Action::RequestHermesCounts]);
            read(hermes).unwrap_or_else(Task::none)
        }
        Err(detail) => {
            page.undo_failed();
            actions.push(Action::ShowError(detail));
            Task::none()
        }
    }
}

/// "Zurück auf „mit OK“" on the question about a rule.
fn return_rule_to_ok(hermes: &mut Hermes, actions: &mut Vec<Action>) -> Task<Message> {
    let Some(question) = hermes
        .activity
        .as_mut()
        .and_then(ActivityPage::take_question)
    else {
        return Task::none();
    };
    set_rule_with_ok(hermes, question.rule, actions)
}

/// The "mit OK" side of the stage of a rule: the rule asks for OK again, and its count starts anew.
fn set_rule_with_ok(
    hermes: &mut Hermes,
    rule: ncrs_index::RuleId,
    actions: &mut Vec<Action>,
) -> Task<Message> {
    let Some(access) = hermes.filing.as_ref().and_then(FilingModule::rules_access) else {
        actions.push(Action::ShowError(INDEX_NOT_OPEN.to_owned()));
        return Task::none();
    };
    Task::perform(
        tokio::task::spawn_blocking(move || access.set_rule_stage(rule, RuleStage::WithOk)),
        |joined| {
            Message::Activity(ActivityMessage::RuleStageSet(
                joined.unwrap_or_else(|join| Err(join.to_string())),
            ))
        },
    )
}

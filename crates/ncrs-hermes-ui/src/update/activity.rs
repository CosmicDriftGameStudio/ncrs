//! The activity page: reads the latest runs, folds them open, takes a run
//! back and asks what becomes of the rules of an automatic mail run that was
//! taken back.

use std::path::PathBuf;

use iced::Task;
use ncrs_core::INDEX_NOT_OPEN;
use ncrs_filing::filing::{
    decide_stayed, keep_all_stayed, undo_activity_mail, undo_activity_run, ActivityBatch,
    ActivityUndo, FilingModule, PutBack, StayDecision,
};
use ncrs_filing::sorting::MailServer;
use ncrs_i18n::Msg;
use ncrs_index::RuleStage;

use super::status::open_waiting;
use crate::action::Action;
use crate::activity_page::{ActivityPage, FileFacts, PutBackAsk, Reveal};
use crate::ctx::Ctx;
use crate::message::{ActivityMessage, HermesPage, Message, RulesMessage};
use crate::state::Hermes;

/// Enter on the activity page has something to do: a question is up. Otherwise the key stays with
/// the row that has the cursor.
pub fn enter_has_work(hermes: &Hermes) -> bool {
    hermes
        .activity
        .as_ref()
        .is_some_and(ActivityPage::enter_cancels)
        || hermes.automatic.is_asking()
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

fn runs_arrived(hermes: &mut Hermes, result: Result<Vec<ActivityBatch>, String>) {
    let Some(page) = hermes.activity.as_mut() else {
        return;
    };
    match result {
        Ok(batches) => {
            page.loaded(batches);
            if let Some(run) = hermes.undo_to_ask.take() {
                page.ask_undo(run);
            }
        }
        Err(detail) => {
            hermes.undo_to_ask = None;
            page.failed(detail);
        }
    }
}

/// While the runs are still being read the question waits for them.
fn ask_undo_run(hermes: &mut Hermes, run: ncrs_index::BatchId) {
    match hermes.activity.as_mut() {
        Some(page) if !page.is_loading() => page.ask_undo(run),
        _ => hermes.undo_to_ask = Some(run),
    }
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
                runs_arrived(hermes, result);
            }
        }
        ActivityMessage::ShowFile(path) => actions.push(Action::RevealFile(path)),
        ActivityMessage::ShowMail(mail) => actions.push(Action::ShowMail(mail)),
        ActivityMessage::OpenWaiting => open_waiting(hermes, actions),
        ActivityMessage::OpenAccounts => actions.push(Action::OpenAccounts),
        ActivityMessage::OpenReadErrors => actions.push(Action::ShowPage(HermesPage::Inspection)),
        ActivityMessage::ToggleDay(day) => {
            if let Some(page) = hermes.activity.as_mut() {
                page.toggle_day(day);
            }
        }
        ActivityMessage::FoldDay(day) => {
            if let Some(page) = hermes.activity.as_mut() {
                page.set_day_open(day, false);
            }
        }
        ActivityMessage::UnfoldDay(day) => {
            if let Some(page) = hermes.activity.as_mut() {
                page.set_day_open(day, true);
            }
        }
        ActivityMessage::Pick => {}
        ActivityMessage::FocusDetail => {
            if let Some(page) = hermes.activity.as_mut() {
                page.set_detail_focus(Some(0));
            }
        }
        ActivityMessage::SetDetailFocus(focus) => {
            if let Some(page) = hermes.activity.as_mut() {
                page.set_detail_focus(focus);
            }
        }
        ActivityMessage::FocusFilter => {
            return iced::widget::operation::focus(crate::ui::activity::FILTER_FIELD_ID);
        }
        ActivityMessage::ShowRunInJournal(run) => {
            if let Some(page) = hermes.activity.as_mut() {
                page.reveal(Reveal::Run(run));
            }
        }
        ActivityMessage::ShowQuestionInJournal => {
            if let Some(page) = hermes.activity.as_mut() {
                page.reveal(Reveal::Question);
            }
        }
        ActivityMessage::SwitchView(view) => {
            if let Some(page) = hermes.activity.as_mut() {
                page.switch_view(view);
            }
        }
        ActivityMessage::Filter(text) => {
            if let Some(page) = hermes.activity.as_mut() {
                page.set_filter(text);
            }
        }
        ActivityMessage::AskPutBack { run, path } => {
            if let Some(page) = hermes.activity.as_mut() {
                ask_put_back(page, run, path);
            }
        }
        ActivityMessage::CancelPutBack => {
            if let Some(page) = hermes.activity.as_mut() {
                page.cancel_put_back();
            }
        }
        ActivityMessage::PutBack(how) => {
            let asked = hermes.activity.as_mut().and_then(|page| {
                let ask = page.put_back_ask().cloned();
                page.cancel_put_back();
                ask
            });
            if let Some(ask) = asked {
                return settle(
                    hermes,
                    ctx,
                    actions,
                    ask.run,
                    Settle::One(ask.path, StayDecision::PutBack(how)),
                );
            }
        }
        ActivityMessage::PutBackNow { run, path } => {
            return settle(
                hermes,
                ctx,
                actions,
                run,
                Settle::One(path, StayDecision::PutBack(PutBack::ReplaceExisting)),
            );
        }
        ActivityMessage::KeepStayed { run, path } => {
            return settle(
                hermes,
                ctx,
                actions,
                run,
                Settle::One(path, StayDecision::Keep),
            );
        }
        ActivityMessage::KeepAllStayed(run) => {
            return settle(hermes, ctx, actions, run, Settle::All);
        }
        ActivityMessage::StayDecided { generation, result } => {
            if generation == hermes.activity_generation {
                match result {
                    Ok(None) => {
                        actions.extend([Action::ReloadPanels, Action::RequestHermesCounts]);
                        return read(hermes).unwrap_or_else(Task::none);
                    }
                    Ok(Some(reason)) | Err(reason) => actions.push(Action::ShowError(reason)),
                }
            }
        }
        ActivityMessage::AskUndo(run) => {
            ask_undo_run(hermes, run);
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
        // Enter takes the default of the question that is up, and in every one of them it is "Abbrechen".
        ActivityMessage::Enter => {
            let cancelled = hermes
                .activity
                .as_mut()
                .is_some_and(|page| page.cancel_put_back() || page.cancel_undo());
            if !cancelled && hermes.automatic.current().is_some() {
                return super::rules::update(
                    hermes,
                    RulesMessage::AutomaticAnswer(false),
                    ctx,
                    actions,
                );
            }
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
        ActivityMessage::EditRule(rule) => {
            hermes.rule_to_edit = Some(rule);
            actions.push(Action::ShowPage(HermesPage::Sorting));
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
            actions.extend(page.undoing_run().map(Action::RunUndone));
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

/// What settling the files that stayed does.
enum Settle {
    One(PathBuf, StayDecision),
    All,
}

/// "Trotzdem zurücklegen…": the question opens with what is known about both files.
fn ask_put_back(page: &mut ActivityPage, run: ncrs_index::BatchId, path: PathBuf) {
    let Some(old_place) = page
        .batch(run)
        .and_then(|batch| batch.moves.iter().find(|(_, to)| *to == path))
        .map(|(from, _)| from.clone())
    else {
        return;
    };
    page.ask_put_back(PutBackAsk {
        run,
        restored: FileFacts::of(&path),
        existing: FileFacts::of(&old_place),
        path,
        old_place,
    });
}

/// Settles files of a run that an undo left behind, off the UI thread.
fn settle(
    hermes: &mut Hermes,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
    run: ncrs_index::BatchId,
    what: Settle,
) -> Task<Message> {
    let Some(access) = hermes
        .filing
        .as_ref()
        .and_then(|module| module.sorting_access(std::sync::Arc::clone(&ctx.trash.0)))
    else {
        actions.push(Action::ShowError(INDEX_NOT_OPEN.to_owned()));
        return Task::none();
    };
    let generation = hermes.activity_generation;
    Task::perform(
        tokio::task::spawn_blocking(move || match what {
            Settle::One(path, decision) => decide_stayed(&access, run, &path, decision),
            Settle::All => keep_all_stayed(&access, run).map(|_| None),
        }),
        move |joined| {
            Message::Activity(ActivityMessage::StayDecided {
                generation,
                result: joined.unwrap_or_else(|err| Err(err.to_string())),
            })
        },
    )
}

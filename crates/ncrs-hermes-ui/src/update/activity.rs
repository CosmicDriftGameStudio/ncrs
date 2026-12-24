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
use ncrs_ui_kit::page::keys::PageKey;

use super::status::open_waiting;
use crate::action::Action;
use crate::activity_page::{ActivityPage, FileFacts, PutBackAsk, PUT_BACK_BUTTONS};
use crate::ctx::Ctx;
use crate::message::{ActivityMessage, HermesPage, Message};
use crate::page_list::Line;
use crate::state::Hermes;
use crate::update::{blocking, on_page};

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
    read(hermes).unwrap_or_else(|| {
        on_page(&mut hermes.activity, |page| {
            page.failed(INDEX_NOT_OPEN.to_owned())
        });
        Task::none()
    })
}

/// Reads the runs again, for the page that is up.
pub(in crate::update) fn read(hermes: &Hermes) -> Option<Task<Message>> {
    let generation = hermes.activity_generation;
    let limit = hermes.activity.as_ref().map_or(0, ActivityPage::limit);
    let module = hermes.filing.as_ref()?;
    let reader = module.activity_reader()?;
    let stages_reader = module.activity_reader()?;
    let oldest_reader = module.activity_reader()?;
    Some(Task::batch([
        blocking(
            move || oldest_reader.read_oldest_run_at(),
            move |result| {
                Message::Activity(ActivityMessage::OldestRunLoaded { generation, result })
            },
        ),
        blocking(
            move || reader.read(limit),
            move |result| Message::Activity(ActivityMessage::Loaded { generation, result }),
        ),
        blocking(
            move || stages_reader.read_rule_stages(),
            move |result| Message::Activity(ActivityMessage::StagesLoaded { generation, result }),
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
                hermes.reveal = Some(Line::Run(run));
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
        Some(page) if !page.is_loading() => {
            page.ask_undo(run);
            hermes.reveal = Some(Line::Run(run));
        }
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
        ActivityMessage::Loaded { generation, .. }
        | ActivityMessage::StagesLoaded { generation, .. }
        | ActivityMessage::OldestRunLoaded { generation, .. }
        | ActivityMessage::StayDecided { generation, .. }
        | ActivityMessage::Undone { generation, .. }
            if generation != hermes.activity_generation => {}
        ActivityMessage::Loaded { result, .. } => runs_arrived(hermes, result),
        ActivityMessage::ShowFile(path) => actions.push(Action::RevealFile(path)),
        ActivityMessage::ShowMail(mail) => actions.push(Action::ShowMail(mail)),
        ActivityMessage::OpenWaiting => open_waiting(hermes, actions),
        ActivityMessage::OpenAccounts => actions.push(Action::OpenAccounts),
        ActivityMessage::OpenReadErrors => actions.push(Action::ShowPage(HermesPage::Inspection)),
        ActivityMessage::Pick => {}
        ActivityMessage::FocusDetail => {
            on_page(&mut hermes.activity, |page| page.set_detail_focus(Some(0)))
        }
        ActivityMessage::ShowRunInJournal(run) => hermes.reveal = Some(Line::Run(run)),
        ActivityMessage::ShowQuestionInJournal => hermes.reveal = Some(Line::RuleQuestion),
        ActivityMessage::SwitchView(view) => {
            return super::list::switch_view(hermes, view, ctx);
        }
        ActivityMessage::AskPutBack { run, path } => {
            on_page(&mut hermes.activity, |page| ask_put_back(page, run, path));
        }
        ActivityMessage::CancelPutBack => {
            on_page(&mut hermes.activity, ActivityPage::cancel_put_back)
        }
        ActivityMessage::PutBackKey(key) => {
            if let Some(answer) = hermes
                .activity
                .as_mut()
                .and_then(|page| put_back_key(page, key))
            {
                return update(hermes, answer, ctx, actions);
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
        ActivityMessage::StayDecided { result, .. } => match result {
            Ok(None) => {
                actions.extend([Action::ReloadPanels, Action::RequestHermesCounts]);
                return read(hermes).unwrap_or_else(Task::none);
            }
            Ok(Some(reason)) | Err(reason) => actions.push(Action::ShowError(reason)),
        },
        ActivityMessage::AskUndo(run) => ask_undo_run(hermes, run),
        ActivityMessage::AskUndoMail { run, mail } => {
            on_page(&mut hermes.activity, |page| page.ask_undo_mail(run, mail));
        }
        ActivityMessage::OldestRunLoaded { result, .. } => {
            if let (Some(page), Ok(oldest)) = (hermes.activity.as_mut(), result) {
                page.set_older_runs_until(oldest);
            }
        }
        ActivityMessage::StagesLoaded { result, .. } => {
            if let (Some(page), Ok(stages)) = (hermes.activity.as_mut(), result) {
                page.set_stages(stages);
            }
        }
        ActivityMessage::CancelUndo => on_page(&mut hermes.activity, ActivityPage::cancel_undo),
        ActivityMessage::ConfirmUndo => return confirm_undo(hermes, ctx, actions),
        ActivityMessage::Undone { result, .. } => return undone(hermes, result, actions),
        ActivityMessage::ReturnRuleToOk => {
            if let Some(rule) = take_asked_rule(hermes) {
                return set_rule_with_ok(hermes, rule, actions);
            }
        }
        ActivityMessage::ChangeRule => {
            if let Some(rule) = take_asked_rule(hermes) {
                return update(hermes, ActivityMessage::EditRule(rule), ctx, actions);
            }
        }
        ActivityMessage::EditRule(rule) => {
            hermes.rule_to_edit = Some(rule);
            actions.push(Action::ShowPage(HermesPage::Sorting));
        }
        ActivityMessage::LeaveRule => {
            take_asked_rule(hermes);
        }
        ActivityMessage::ShowAll => {
            on_page(&mut hermes.activity, ActivityPage::show_all);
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
    let opened = hermes.sorting_access(&ctx.trash.0);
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
    let Some(access) = opened else {
        page.cancel_undo();
        actions.push(Action::ShowError(INDEX_NOT_OPEN.to_owned()));
        return Task::none();
    };
    let generation = hermes.activity_generation;
    let done = move |result| Message::Activity(ActivityMessage::Undone { generation, result });
    if asked_mail.is_some() {
        let Some((run, mail)) = page.begin_undo_mail() else {
            return Task::none();
        };
        return blocking(
            move || match server.as_deref() {
                Some(found) => undo_activity_mail(&access, found, run, mail),
                None => Err(INDEX_NOT_OPEN.to_owned()),
            },
            done,
        );
    }
    let Some(run) = page.begin_undo() else {
        return Task::none();
    };
    blocking(
        move || {
            let mail_server = server.as_deref().filter(|_| is_mail_run);
            undo_activity_run(
                &access,
                mail_server.map(|found| found as &dyn MailServer),
                run,
            )
        },
        done,
    )
}

fn undone(
    hermes: &mut Hermes,
    result: Result<ActivityUndo, String>,
    actions: &mut Vec<Action>,
) -> Task<Message> {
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

/// Closes the question about a rule and says which rule it was about.
fn take_asked_rule(hermes: &mut Hermes) -> Option<ncrs_index::RuleId> {
    let question = hermes.activity.as_mut()?.take_question()?;
    Some(question.rule)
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
    blocking(
        move || access.set_rule_stage(rule, RuleStage::WithOk),
        |joined| Message::Activity(ActivityMessage::RuleStageSet(joined)),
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
        focused: 0,
    });
}

/// The arrows and Tab walk round the three answers, Enter presses the one with the ring.
fn put_back_key(page: &mut ActivityPage, key: PageKey) -> Option<ActivityMessage> {
    let ask = page.put_back_ask_mut()?;
    let back = match key {
        PageKey::Escape => return Some(ActivityMessage::CancelPutBack),
        PageKey::Enter => {
            return Some(match ask.focused {
                0 => ActivityMessage::CancelPutBack,
                1 => ActivityMessage::PutBack(PutBack::NextTo),
                _ => ActivityMessage::PutBack(PutBack::ReplaceExisting),
            })
        }
        PageKey::Side { right, .. } => !right,
        PageKey::NextStop { back } => back,
        _ => return None,
    };
    let step = if back { PUT_BACK_BUTTONS - 1 } else { 1 };
    ask.focused = (ask.focused + step) % PUT_BACK_BUTTONS;
    None
}

/// Settles files of a run that an undo left behind, off the UI thread.
fn settle(
    hermes: &mut Hermes,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
    run: ncrs_index::BatchId,
    what: Settle,
) -> Task<Message> {
    let Some(access) = hermes.sorting_access(&ctx.trash.0) else {
        actions.push(Action::ShowError(INDEX_NOT_OPEN.to_owned()));
        return Task::none();
    };
    let generation = hermes.activity_generation;
    blocking(
        move || match what {
            Settle::One(path, decision) => decide_stayed(&access, run, &path, decision),
            Settle::All => keep_all_stayed(&access, run).map(|_| None),
        },
        move |result| Message::Activity(ActivityMessage::StayDecided { generation, result }),
    )
}

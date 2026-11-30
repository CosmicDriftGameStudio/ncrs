//! The dialogs in which Hermes proposes rules: the work runs in the
//! background, nothing is saved before the user takes it.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use iced::Task;
use ncrs_core::INDEX_NOT_OPEN;
use ncrs_filing::filing::Phase;
use ncrs_filing::sorting::{self, MailSuggestion, SuggestError, Suggested};
use ncrs_index::{ConditionKind, MailSuggestionKey, Rule, RuleId, RuleOrigin, RuleStage, TargetId};
use ncrs_intake::SortSource;

use super::Outcome;
use crate::action::Action;
use crate::ctx::Ctx;
use crate::message::{Message, RulesMessage};
use crate::rule_form::{MailProposal, RuleForm, RuleFormTarget};
use crate::rules_page::RulesPage;
use crate::state::Hermes;
use crate::suggest::{
    DeleteAnswer, Editing, Found, MailTab, MailTake, Suggest, SuggestFor, SuggestMessage,
};

fn send(message: SuggestMessage) -> Message {
    Message::Suggest(message)
}

/// "Schema vorschlagen" and "Regeln vorschlagen" on a target; the pattern
/// `wish` comes first.
pub fn open_scheme(
    hermes: &mut Hermes,
    target: TargetId,
    wish: Option<String>,
    ctx: &Ctx<'_>,
) -> Outcome {
    open(
        hermes,
        Suggest {
            wish,
            ..Suggest::new(SuggestFor::Target(target), 0)
        },
        ctx,
    )
}

/// "Regel vorschlagen" on a file of a source that no rule takes.
pub fn open_rule(hermes: &mut Hermes, source: SortSource, path: PathBuf, ctx: &Ctx<'_>) -> Outcome {
    open(
        hermes,
        Suggest::new(SuggestFor::File { source, path }, 0),
        ctx,
    )
}

/// "Hermes: Regeln vorschlagen" while mail sources exist: the rules the mail
/// filed before tells.
pub fn open_mail(hermes: &mut Hermes, ctx: &Ctx<'_>) -> Outcome {
    if hermes.filing_config.mail_sources.is_empty() {
        return (Task::none(), Vec::new());
    }
    open(
        hermes,
        Suggest {
            account_names: ctx
                .mail_accounts
                .iter()
                .map(|account| (account.id.clone(), account.name.clone()))
                .collect(),
            ..Suggest::new(SuggestFor::Mail, 0)
        },
        ctx,
    )
}

fn open(hermes: &mut Hermes, dialog: Suggest, ctx: &Ctx<'_>) -> Outcome {
    if let Some(old) = hermes.suggest.take() {
        old.stop();
    }
    hermes.suggest = Some(dialog);
    (start(hermes, ctx), Vec::new())
}

/// The index may be open now, which a dialog over a target just added waits
/// for.
pub fn resume(hermes: &mut Hermes, ctx: &Ctx<'_>) -> Task<Message> {
    let waits = hermes
        .suggest
        .as_ref()
        .is_some_and(|state| state.waits_for_index);
    if waits {
        start(hermes, ctx)
    } else {
        Task::none()
    }
}

/// The first target makes the module start anew.
fn index_is_opening(hermes: &Hermes) -> bool {
    hermes.filing_restart.is_some()
        || hermes
            .filing
            .as_ref()
            .is_some_and(|module| matches!(module.phase(), Phase::Starting))
}

/// The model of the setting, when Hermes is on and one can be had; the
/// proposals come from the folders and files alone without it.
fn model_of(
    hermes: &Hermes,
) -> impl FnOnce() -> Option<Arc<dyn ncrs_ai::ChatModel>> + Send + 'static {
    let setting = hermes.filing_config.ai.clone();
    let load = hermes.filing_config.load;
    let index_path = hermes.index_path.clone();
    let on = hermes.filing_config.hermes_on();
    move || {
        if !on {
            return None;
        }
        ncrs_filing::filing::chat_model(&setting, load, &index_path?).ok()
    }
}

fn start(hermes: &mut Hermes, ctx: &Ctx<'_>) -> Task<Message> {
    let Some(state) = hermes.suggest.as_ref() else {
        return Task::none();
    };
    let (subject, again, generation) = (state.subject.clone(), state.again, state.generation);
    let wish = state.wish.clone();
    let stop: Arc<AtomicBool> = Arc::clone(&state.stop);
    let access = hermes
        .filing
        .as_ref()
        .and_then(|module| module.sorting_access(Arc::clone(&ctx.trash.0)));
    let opening = access.is_none() && index_is_opening(hermes);
    if let Some(starting) = hermes.suggest.as_mut() {
        starting.waits_for_index = opening;
        if access.is_none() && !opening {
            starting.failed(SuggestError::Index(INDEX_NOT_OPEN.to_owned()));
        }
    }
    let Some(sorting_access) = access else {
        return Task::none();
    };
    let model_of = model_of(hermes);
    let mail_sources: Vec<_> = hermes
        .filing_config
        .mail_sources
        .iter()
        .map(|setting| setting.source.clone())
        .collect();
    let learning_off: Vec<String> = ctx
        .mail_accounts
        .iter()
        .filter(|account| !account.learn)
        .map(|account| account.id.clone())
        .collect();
    Task::perform(
        tokio::task::spawn_blocking(move || {
            let model = model_of();
            let asked = model.as_deref();
            let found = match subject {
                SuggestFor::Target(target) => sorting::suggest_scheme(
                    &sorting_access,
                    asked,
                    &target,
                    wish.as_deref(),
                    again,
                    Some(&stop),
                )
                .map(Found::Target),
                SuggestFor::Mail => sorting::suggest_mail_rules(
                    &sorting_access,
                    asked,
                    &mail_sources,
                    &learning_off,
                    chrono::Utc::now(),
                    Some(&stop),
                )
                .map(|found| Found::Mail(Box::new(found))),
                SuggestFor::File { source, path } => {
                    sorting::suggest_rule_for(&sorting_access, asked, &source, &path, Some(&stop))
                        .map(|found| Found::File(Box::new(found)))
                }
            };
            found.map(Box::new)
        }),
        move |joined| {
            send(SuggestMessage::Loaded {
                generation,
                result: joined.unwrap_or_else(|join| Err(SuggestError::Index(join.to_string()))),
            })
        },
    )
}

pub fn update(hermes: &mut Hermes, message: SuggestMessage, ctx: &Ctx<'_>) -> Outcome {
    let mut actions = Vec::new();
    let task = handle(hermes, message, ctx, &mut actions);
    (task, actions)
}

fn handle(
    hermes: &mut Hermes,
    message: SuggestMessage,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) -> Task<Message> {
    match message {
        SuggestMessage::Loaded { generation, result } => {
            let Some(state) = hermes
                .suggest
                .as_mut()
                .filter(|s| s.generation == generation)
            else {
                return Task::none();
            };
            match result {
                Ok(found) => state.loaded(*found),
                Err(error) => state.failed(error),
            }
            Task::none()
        }
        SuggestMessage::Toggle(at) => {
            if let Some(state) = hermes.suggest.as_mut() {
                state.toggle(at);
            }
            Task::none()
        }
        SuggestMessage::Select(at) => {
            if let Some(state) = hermes.suggest.as_mut() {
                state.cursor = at.min(state.visible_len().saturating_sub(1));
            }
            Task::none()
        }
        SuggestMessage::CursorUp => move_cursor(hermes, -1),
        SuggestMessage::CursorDown => move_cursor(hermes, 1),
        SuggestMessage::ToggleCursor => {
            if let Some(state) = hermes.suggest.as_mut() {
                state.toggle(state.cursor);
            }
            Task::none()
        }
        SuggestMessage::Again => {
            if let Some(state) = hermes.suggest.as_mut() {
                state.restart();
            }
            start(hermes, ctx)
        }
        SuggestMessage::Edit(at) => edit(hermes, at),
        SuggestMessage::Reject(at) => reject(hermes, at, ctx),
        SuggestMessage::Rejected { generation, result } => {
            if let (Some(state), Err(detail)) = (
                hermes
                    .suggest
                    .as_mut()
                    .filter(|s| s.generation == generation),
                result,
            ) {
                state.problem = Some(detail);
            }
            Task::none()
        }
        SuggestMessage::Adopt => {
            let asking = hermes
                .suggest
                .as_ref()
                .is_some_and(|state| state.confirming_delete);
            if asking {
                adopt_after_answer(hermes, DeleteAnswer::All, ctx)
            } else {
                adopt(hermes, ctx)
            }
        }
        SuggestMessage::DeleteAnswer(answer) => adopt_after_answer(hermes, answer, ctx),
        SuggestMessage::Adopted { generation, result } => {
            let Some(state) = hermes
                .suggest
                .as_mut()
                .filter(|s| s.generation == generation)
            else {
                return Task::none();
            };
            match result {
                Ok(()) => {
                    hermes.suggest = None;
                    hermes.watching.mark_all();
                    actions.push(Action::RulesChanged);
                    reload_rules(hermes)
                }
                Err(detail) => {
                    state.saving = false;
                    state.problem = Some(detail);
                    Task::none()
                }
            }
        }
        SuggestMessage::Close => {
            let asking = hermes
                .suggest
                .as_ref()
                .is_some_and(|state| state.confirming_delete);
            if asking {
                adopt_after_answer(hermes, DeleteAnswer::Cancel, ctx)
            } else {
                close(hermes);
                Task::none()
            }
        }
        SuggestMessage::OpenMail => {
            let (task, _) = open_mail(hermes, ctx);
            task
        }
        SuggestMessage::NextTab => {
            if let Some(state) = hermes
                .suggest
                .as_mut()
                .filter(|state| state.mail().is_some())
            {
                show_tab(state, state.mail_tab.next());
            }
            Task::none()
        }
        SuggestMessage::ShowTab(tab) => {
            if let Some(state) = hermes.suggest.as_mut() {
                show_tab(state, tab);
            }
            Task::none()
        }
        SuggestMessage::Restore(at) => decide_dismissed(hermes, at, Decision::Restore, ctx),
        SuggestMessage::Never(at) => decide_dismissed(hermes, at, Decision::Never, ctx),
        SuggestMessage::MailDecided { generation, result } => {
            let Some(state) = hermes
                .suggest
                .as_mut()
                .filter(|s| s.generation == generation)
            else {
                return Task::none();
            };
            match result {
                Ok(()) => {
                    state.restart();
                    start(hermes, ctx)
                }
                Err(detail) => {
                    state.problem = Some(detail);
                    Task::none()
                }
            }
        }
    }
}

fn show_tab(state: &mut Suggest, tab: MailTab) {
    state.mail_tab = tab;
    state.cursor = 0;
}

#[derive(Clone, Copy)]
enum Decision {
    Restore,
    Never,
}

/// "Wieder vorschlagen" and "Nie mehr vorschlagen" on a turned down sender;
/// the list is made anew afterwards.
fn decide_dismissed(
    hermes: &mut Hermes,
    at: usize,
    decision: Decision,
    ctx: &Ctx<'_>,
) -> Task<Message> {
    let Some(state) = hermes.suggest.as_ref() else {
        return Task::none();
    };
    let Some(decided) = state
        .mail()
        .and_then(|found| found.dismissed.get(at))
        .cloned()
    else {
        return Task::none();
    };
    let generation = state.generation;
    let Some(access) = hermes
        .filing
        .as_ref()
        .and_then(|module| module.sorting_access(Arc::clone(&ctx.trash.0)))
    else {
        return Task::none();
    };
    let key: MailSuggestionKey = decided.key;
    Task::perform(
        tokio::task::spawn_blocking(move || {
            match decision {
                Decision::Restore => sorting::suggest_mail_again(&access, &key),
                Decision::Never => sorting::never_suggest_mail(&access, &key, &decided.name),
            }
            .map_err(|error| error.to_string())
        }),
        move |joined| {
            send(SuggestMessage::MailDecided {
                generation,
                result: joined.unwrap_or_else(|join| Err(join.to_string())),
            })
        },
    )
}

fn move_cursor(hermes: &mut Hermes, delta: isize) -> Task<Message> {
    if let Some(state) = hermes.suggest.as_mut() {
        state.move_cursor(delta);
    }
    Task::none()
}

/// Ends the work and takes the dialog down; what was ticked is dropped.
pub fn close(hermes: &mut Hermes) {
    if let Some(state) = hermes.suggest.take() {
        state.stop();
    }
}

/// The proposals the dialog would save: the ticked ones, or the rule of a
/// file.
fn taken(state: &Suggest) -> Vec<Suggested> {
    match state.file_rule() {
        Some(found) => vec![found.rule.clone()],
        None => state.ticked(),
    }
}

/// "Ändern": the proposal opens in the rule form of the rules page over the
/// dialog, unsaved. Saving the form makes the rule and takes the proposal
/// out of the dialog; cancelling leaves the dialog as it was.
fn edit(hermes: &mut Hermes, at: usize) -> Task<Message> {
    let Some(state) = hermes.suggest.as_ref() else {
        return Task::none();
    };
    if state.mail().is_some() {
        return edit_mail(hermes, at);
    }
    let (Some(target), Some(suggested)) = (
        state.target(),
        state
            .file_rule()
            .map(|found| found.rule.clone())
            .or_else(|| state.items().get(at).cloned()),
    ) else {
        return Task::none();
    };
    let rule = Rule {
        id: RuleId::unused_in(&[]),
        position: 1,
        origin: RuleOrigin::Suggestion,
        target,
        spec: suggested.spec,
    };
    let mut form = RuleForm::from_suggestion(&rule);
    form.target = RuleFormTarget::New;
    let fresh = hermes.rules.is_none();
    hermes
        .rules
        .get_or_insert_with(RulesPage::new)
        .open_form(form);
    if let Some(edited_state) = hermes.suggest.as_mut() {
        edited_state.editing = Some(Editing {
            at,
            rules_before: None,
        });
    }
    after_rules(hermes);
    if fresh {
        reload_rules(hermes)
    } else {
        Task::none()
    }
}

/// "Ändern…" on a mail rule: the form starts with its conditions, pattern and
/// the folder the mail moves to, "mit OK".
fn edit_mail(hermes: &mut Hermes, at: usize) -> Task<Message> {
    let Some(suggestion) = hermes
        .suggest
        .as_ref()
        .and_then(|state| state.mail_fresh().get(at).cloned())
    else {
        return Task::none();
    };
    let rule = Rule {
        id: RuleId::unused_in(&[]),
        position: 1,
        origin: RuleOrigin::Suggestion,
        target: suggestion.target.clone(),
        spec: suggestion.spec.clone(),
    };
    let mut form = RuleForm::from_suggestion(&rule);
    form.target = RuleFormTarget::New;
    form.mail_move_to = suggestion.move_to_folder.clone().unwrap_or_default();
    form.mail_move_on = suggestion.move_to_folder.is_some();
    form.stage = RuleStage::WithOk;
    let mut before = suggestion.spec.clone();
    before.conditions.list.retain(|condition| {
        matches!(
            condition.kind,
            ConditionKind::MailFrom | ConditionKind::Account
        )
    });
    form.mail_proposal = Some(MailProposal {
        account_label: hermes.suggest.as_ref().map_or_else(String::new, |state| {
            state.account_name(&suggestion.key.account).to_owned()
        }),
        account: suggestion.key.account.clone(),
        sender_name: suggestion.sender_name.clone(),
        before,
    });
    let fresh = hermes.rules.is_none();
    hermes
        .rules
        .get_or_insert_with(RulesPage::new)
        .open_form(form);
    if let Some(state) = hermes.suggest.as_mut() {
        state.editing = Some(Editing {
            at,
            rules_before: None,
        });
    }
    after_rules(hermes);
    let try_run = super::rules::schedule_rule_try(hermes);
    if fresh {
        Task::batch([reload_rules(hermes), try_run])
    } else {
        try_run
    }
}

/// Run after every message and every close of the rules page: how the form
/// that "Ändern" opened ended. A rule more in the target means it was saved.
pub fn after_rules(hermes: &mut Hermes) {
    settle_edit(hermes);
}

/// [`after_rules`], and a mail proposal whose edited rule was saved is
/// marked taken, so the sender is not proposed again.
pub fn after_rules_marking(hermes: &mut Hermes, ctx: &Ctx<'_>) -> Task<Message> {
    let Some(saved) = settle_edit(hermes) else {
        return Task::none();
    };
    let Some(generation) = hermes.suggest.as_ref().map(|state| state.generation) else {
        return Task::none();
    };
    let Some(access) = hermes
        .filing
        .as_ref()
        .and_then(|module| module.sorting_access(Arc::clone(&ctx.trash.0)))
    else {
        return Task::none();
    };
    Task::perform(
        tokio::task::spawn_blocking(move || {
            sorting::mark_mail_suggestion_taken(&access, &saved).map_err(|error| error.to_string())
        }),
        move |joined| {
            send(SuggestMessage::MailDecided {
                generation,
                result: joined.unwrap_or_else(|join| Err(join.to_string())),
            })
        },
    )
}

/// The mail proposal whose edited rule was saved, taken out of the list.
fn settle_edit(hermes: &mut Hermes) -> Option<MailSuggestion> {
    let state = hermes.suggest.as_mut()?;
    let target = state.target()?;
    let (Some(editing), Some(page)) = (state.editing.as_mut(), hermes.rules.as_ref()) else {
        return None;
    };
    if page.is_busy() {
        return None;
    }
    let count = page.rows_of(&target).count();
    if page.form().is_some() {
        editing.rules_before.get_or_insert(count);
        return None;
    }
    let saved = editing.rules_before.is_some_and(|before| count > before);
    let at = editing.at;
    state.editing = None;
    if !saved {
        return None;
    }
    if state.file_rule().is_some() {
        hermes.suggest = None;
        return None;
    }
    let taken = state.mail_fresh().get(at).cloned();
    state.remove(at);
    taken
}

/// "Verwerfen": the user turns the proposal down; it does not come back.
fn reject(hermes: &mut Hermes, at: usize, ctx: &Ctx<'_>) -> Task<Message> {
    let Some(state) = hermes.suggest.as_mut() else {
        return Task::none();
    };
    if let Some(turned_down) = state.mail_fresh().get(at).cloned() {
        let generation = state.generation;
        state.remove(at);
        let Some(access) = hermes
            .filing
            .as_ref()
            .and_then(|module| module.sorting_access(Arc::clone(&ctx.trash.0)))
        else {
            return Task::none();
        };
        return Task::perform(
            tokio::task::spawn_blocking(move || {
                sorting::dismiss_mail_suggestions(&access, &[turned_down])
                    .map_err(|error| error.to_string())
            }),
            move |joined| {
                send(SuggestMessage::Rejected {
                    generation,
                    result: joined.unwrap_or_else(|join| Err(join.to_string())),
                })
            },
        );
    }
    let (Some(target), Some(suggested)) = (state.target(), state.items().get(at).cloned()) else {
        return Task::none();
    };
    let generation = state.generation;
    state.remove(at);
    let Some(access) = hermes
        .filing
        .as_ref()
        .and_then(|module| module.sorting_access(Arc::clone(&ctx.trash.0)))
    else {
        return Task::none();
    };
    Task::perform(
        tokio::task::spawn_blocking(move || {
            sorting::dismiss(&access, &target, &[suggested]).map_err(|error| error.to_string())
        }),
        move |joined| {
            send(SuggestMessage::Rejected {
                generation,
                result: joined.unwrap_or_else(|join| Err(join.to_string())),
            })
        },
    )
}

fn adopt(hermes: &mut Hermes, ctx: &Ctx<'_>) -> Task<Message> {
    let Some(state) = hermes.suggest.as_mut().filter(|state| !state.saving) else {
        return Task::none();
    };
    if state.mail().is_some() {
        return adopt_mail(hermes, ctx);
    }
    let (Some(target), true) = (state.target(), state.found.is_some()) else {
        return Task::none();
    };
    let take = taken(state);
    if take.is_empty() {
        return Task::none();
    }
    let generation = state.generation;
    let Some(access) = hermes
        .filing
        .as_ref()
        .and_then(|module| module.sorting_access(Arc::clone(&ctx.trash.0)))
    else {
        return Task::none();
    };
    state.saving = true;
    state.problem = None;
    Task::perform(
        tokio::task::spawn_blocking(move || sorting::adopt(&access, &target, &take).map(|_| ())),
        move |joined| {
            send(SuggestMessage::Adopted {
                generation,
                result: joined
                    .map_err(|join| join.to_string())
                    .and_then(|done| done.map_err(|error| error.to_string())),
            })
        },
    )
}

/// "n Regeln übernehmen": the ticked rules of the list of new ones.
fn adopt_mail(hermes: &mut Hermes, ctx: &Ctx<'_>) -> Task<Message> {
    let Some(state) = hermes
        .suggest
        .as_mut()
        .filter(|state| !state.saving && state.mail_tab == MailTab::New)
    else {
        return Task::none();
    };
    match state.mail_take() {
        MailTake::Save(take) => save_mail_rules(hermes, take, ctx),
        MailTake::Nothing | MailTake::AskFirst => Task::none(),
    }
}

/// A button or key of the question about rules that delete mail.
fn adopt_after_answer(hermes: &mut Hermes, answer: DeleteAnswer, ctx: &Ctx<'_>) -> Task<Message> {
    let Some(state) = hermes.suggest.as_mut().filter(|state| !state.saving) else {
        return Task::none();
    };
    match state.mail_take_after(answer) {
        MailTake::Save(take) => save_mail_rules(hermes, take, ctx),
        MailTake::Nothing | MailTake::AskFirst => Task::none(),
    }
}

fn save_mail_rules(hermes: &mut Hermes, take: Vec<MailSuggestion>, ctx: &Ctx<'_>) -> Task<Message> {
    let Some(generation) = hermes.suggest.as_ref().map(|state| state.generation) else {
        return Task::none();
    };
    let Some(access) = hermes
        .filing
        .as_ref()
        .and_then(|module| module.sorting_access(Arc::clone(&ctx.trash.0)))
    else {
        return Task::none();
    };
    if let Some(saving) = hermes.suggest.as_mut() {
        saving.saving = true;
        saving.problem = None;
    }
    Task::perform(
        tokio::task::spawn_blocking(move || {
            sorting::adopt_mail_suggestions(&access, &take).map(|_| ())
        }),
        move |joined| {
            send(SuggestMessage::Adopted {
                generation,
                result: joined
                    .map_err(|join| join.to_string())
                    .and_then(|done| done.map_err(|error| error.to_string())),
            })
        },
    )
}

fn reload_rules(hermes: &Hermes) -> Task<Message> {
    if hermes.rules.is_none() {
        return Task::none();
    }
    Task::done(Message::Rules(RulesMessage::Changed {
        generation: hermes.rules_generation,
        result: Ok(()),
    }))
}

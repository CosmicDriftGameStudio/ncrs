//! The dialogs in which Hermes proposes rules: the work runs in the
//! background, nothing is saved before the user takes it.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use iced::Task;
use ncrs_core::INDEX_NOT_OPEN;
use ncrs_filing::filing::Phase;
use ncrs_filing::sorting::{self, MailSuggestion, SortError, SortingAccess};
use ncrs_index::{
    ConditionKind, MailSuggestionState, Rule, RuleId, RuleOrigin, RuleSpec, RuleStage, TargetId,
};
use ncrs_intake::SortSource;

use super::{on_page, Outcome};
use crate::action::Action;
use crate::ctx::Ctx;
use crate::message::{Message, RulesMessage};
use crate::rule_form::{MailProposal, RuleForm, RuleFormTarget};
use crate::rules_page::RulesPage;
use crate::state::Hermes;
use crate::suggest::{
    DeleteAnswer, Editing, Found, MailTab, MailTake, Suggest, SuggestFor, SuggestMessage,
};
use crate::update::blocking;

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
    let access = hermes.sorting_access(&ctx.trash.0);
    let opening = access.is_none() && index_is_opening(hermes);
    if let Some(starting) = hermes.suggest.as_mut() {
        starting.waits_for_index = opening;
        if access.is_none() && !opening {
            starting.failed(SortError::Failed(INDEX_NOT_OPEN.to_owned()));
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
                result: joined.unwrap_or_else(|join| Err(SortError::Failed(join.to_string()))),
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
            on_page(&mut asked_as(hermes, generation), |state| match result {
                Ok(found) => state.loaded(*found),
                Err(error) => state.failed(error),
            });
        }
        SuggestMessage::Toggle(at) => on_page(&mut hermes.suggest, |state| state.toggle(at)),
        SuggestMessage::Select(at) => on_page(&mut hermes.suggest, |state| {
            state.cursor = at.min(state.visible_len().saturating_sub(1));
        }),
        SuggestMessage::CursorUp => on_page(&mut hermes.suggest, |state| state.move_cursor(-1)),
        SuggestMessage::CursorDown => on_page(&mut hermes.suggest, |state| state.move_cursor(1)),
        SuggestMessage::ToggleCursor => {
            on_page(&mut hermes.suggest, |state| state.toggle(state.cursor));
        }
        SuggestMessage::Again => {
            on_page(&mut hermes.suggest, Suggest::restart);
            return start(hermes, ctx);
        }
        SuggestMessage::Edit(at) => return edit(hermes, at),
        SuggestMessage::Reject(at) => return reject(hermes, at, ctx),
        SuggestMessage::Adopt if asks_about_deleting(hermes) => {
            return adopt_after_answer(hermes, DeleteAnswer::All, ctx);
        }
        SuggestMessage::Adopt => return adopt(hermes, ctx),
        SuggestMessage::DeleteAnswer(answer) => return adopt_after_answer(hermes, answer, ctx),
        SuggestMessage::Adopted { generation, result } => {
            match (asked_as(hermes, generation), result) {
                (Some(_), Ok(())) => {
                    hermes.suggest = None;
                    hermes.watching.mark_all();
                    actions.push(Action::RulesChanged);
                    return reload_rules(hermes);
                }
                (Some(state), Err(detail)) => {
                    state.saving = false;
                    state.problem = Some(detail);
                }
                (None, _) => {}
            }
        }
        SuggestMessage::Close if asks_about_deleting(hermes) => {
            return adopt_after_answer(hermes, DeleteAnswer::Cancel, ctx);
        }
        SuggestMessage::Close => close(hermes),
        SuggestMessage::OpenMail => return open_mail(hermes, ctx).0,
        SuggestMessage::NextTab => on_page(&mut hermes.suggest, |state| {
            if state.mail().is_some() {
                show_tab(state, state.mail_tab.next());
            }
        }),
        SuggestMessage::ShowTab(tab) => {
            on_page(&mut hermes.suggest, |state| show_tab(state, tab));
        }
        SuggestMessage::Restore(at) => return decide_dismissed(hermes, at, None, ctx),
        SuggestMessage::Never(at) => {
            return decide_dismissed(hermes, at, Some(MailSuggestionState::Never), ctx);
        }
        SuggestMessage::MailDecided {
            generation,
            result: Ok(()),
        } => {
            if let Some(state) = asked_as(hermes, generation) {
                state.restart();
                return start(hermes, ctx);
            }
        }
        SuggestMessage::MailDecided {
            generation,
            result: Err(detail),
        } => on_page(&mut asked_as(hermes, generation), |state| {
            state.problem = Some(detail);
        }),
        SuggestMessage::Rejected { generation, result } => {
            on_page(&mut asked_as(hermes, generation), |state| {
                if let Err(detail) = result {
                    state.problem = Some(detail);
                }
            });
        }
    }
    Task::none()
}

/// The dialog, unless the answer belongs to one before it.
fn asked_as(hermes: &mut Hermes, generation: u64) -> Option<&mut Suggest> {
    let open = hermes.suggest.as_mut()?;
    (open.generation == generation).then_some(open)
}

fn asks_about_deleting(hermes: &Hermes) -> bool {
    let open = hermes.suggest.as_ref();
    open.is_some_and(|state| state.confirming_delete)
}

/// What the dialog changes in the index; nothing happens without one.
fn in_index(
    hermes: &Hermes,
    ctx: &Ctx<'_>,
    work: impl FnOnce(&SortingAccess) -> Result<(), SortError> + Send + 'static,
    answer: impl FnOnce(u64, Result<(), String>) -> SuggestMessage + Send + 'static,
) -> Option<Task<Message>> {
    let generation = hermes.suggest.as_ref()?.generation;
    let access = hermes.sorting_access(&ctx.trash.0)?;
    Some(blocking(
        move || work(&access),
        move |result| send(answer(generation, result)),
    ))
}

fn decided(generation: u64, result: Result<(), String>) -> SuggestMessage {
    SuggestMessage::MailDecided { generation, result }
}

fn rejected(generation: u64, result: Result<(), String>) -> SuggestMessage {
    SuggestMessage::Rejected { generation, result }
}

fn show_tab(state: &mut Suggest, tab: MailTab) {
    state.mail_tab = tab;
    state.cursor = 0;
}

/// "Wieder vorschlagen" (no state) and "Nie mehr vorschlagen" on a turned down
/// sender; the list is made anew afterwards.
fn decide_dismissed(
    hermes: &Hermes,
    at: usize,
    state: Option<MailSuggestionState>,
    ctx: &Ctx<'_>,
) -> Task<Message> {
    let open = hermes.suggest.as_ref().and_then(Suggest::mail);
    let Some(sender) = open.and_then(|found| found.dismissed.get(at)).cloned() else {
        return Task::none();
    };
    let work = move |access: &SortingAccess| match state {
        None => sorting::suggest_mail_again(access, &sender.key),
        Some(verdict) => {
            sorting::decide_mail_suggestion(access, &sender.key, &sender.name, verdict)
        }
    };
    in_index(hermes, ctx, work, decided).unwrap_or_else(Task::none)
}

/// Ends the work and takes the dialog down; what was ticked is dropped.
pub fn close(hermes: &mut Hermes) {
    if let Some(state) = hermes.suggest.take() {
        state.stop();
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
    let form = form_of(target, suggested.spec);
    open_form(hermes, at, form)
}

fn form_of(target: TargetId, spec: RuleSpec) -> RuleForm {
    let mut form = RuleForm::from_suggestion(&Rule {
        id: RuleId::unused_in(&[]),
        position: 1,
        origin: RuleOrigin::Suggestion,
        target,
        spec,
    });
    form.target = RuleFormTarget::New;
    form
}

fn open_form(hermes: &mut Hermes, at: usize, form: RuleForm) -> Task<Message> {
    let fresh = hermes.rules.is_none();
    let page = hermes.rules.get_or_insert_with(RulesPage::new);
    page.open_form(form);
    on_page(&mut hermes.suggest, |state| {
        state.editing = Some(Editing {
            at,
            rules_before: None,
        });
    });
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
    let mut form = form_of(suggestion.target.clone(), suggestion.spec.clone());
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
    let opened = open_form(hermes, at, form);
    Task::batch([opened, super::rules::schedule_rule_try(hermes)])
}

/// Run after every message and every close of the rules page: how the form
/// that "Ändern" opened ended. A rule more in the target means it was saved.
pub fn after_rules(hermes: &mut Hermes) {
    settle_edit(hermes);
}

/// [`after_rules`], and a mail proposal whose edited rule was saved is
/// marked taken, so the sender is not proposed again.
pub fn after_rules_marking(hermes: &mut Hermes, ctx: &Ctx<'_>) -> Task<Message> {
    settle_edit(hermes)
        .and_then(|saved| {
            let work = move |access: &SortingAccess| {
                let taken = MailSuggestionState::Taken;
                sorting::decide_mail_suggestion(access, &saved.key, &saved.name, taken)
            };
            in_index(hermes, ctx, work, decided)
        })
        .unwrap_or_else(Task::none)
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
    let started = if let Some(sender) = state.mail_fresh().get(at).cloned() {
        state.remove(at);
        let work = move |access: &SortingAccess| {
            let dismissed = MailSuggestionState::Dismissed;
            sorting::decide_mail_suggestion(access, &sender.key, &sender.name, dismissed)
        };
        in_index(hermes, ctx, work, rejected)
    } else if let (Some(target), Some(suggested)) = (state.target(), state.items().get(at).cloned())
    {
        state.remove(at);
        let work = move |access: &SortingAccess| sorting::dismiss(access, &target, &[suggested]);
        in_index(hermes, ctx, work, rejected)
    } else {
        None
    };
    started.unwrap_or_else(Task::none)
}

fn adopt(hermes: &mut Hermes, ctx: &Ctx<'_>) -> Task<Message> {
    let Some(state) = hermes.suggest.as_mut().filter(|state| !state.saving) else {
        return Task::none();
    };
    if state.mail().is_some() {
        // "n Regeln übernehmen": the ticked rules of the list of new ones.
        let take = match state.mail_tab {
            MailTab::New => state.mail_take(),
            MailTab::Taken | MailTab::Dismissed => MailTake::Nothing,
        };
        return save_mail_rules(hermes, take, ctx);
    }
    let Some(target) = state.target() else {
        return Task::none();
    };
    let take = match state.file_rule() {
        Some(found) => vec![found.rule.clone()],
        None => state.ticked(),
    };
    if take.is_empty() {
        return Task::none();
    }
    save(hermes, ctx, move |access| {
        sorting::adopt(access, &target, &take).map(|_| ())
    })
}

/// A button or key of the question about rules that delete mail.
fn adopt_after_answer(hermes: &mut Hermes, answer: DeleteAnswer, ctx: &Ctx<'_>) -> Task<Message> {
    let Some(state) = hermes.suggest.as_mut().filter(|state| !state.saving) else {
        return Task::none();
    };
    let take = state.mail_take_after(answer);
    save_mail_rules(hermes, take, ctx)
}

fn save_mail_rules(hermes: &mut Hermes, take: MailTake, ctx: &Ctx<'_>) -> Task<Message> {
    let MailTake::Save(rules) = take else {
        return Task::none();
    };
    save(hermes, ctx, move |access| {
        sorting::adopt_mail_suggestions(access, &rules).map(|_| ())
    })
}

fn save(
    hermes: &mut Hermes,
    ctx: &Ctx<'_>,
    work: impl FnOnce(&SortingAccess) -> Result<(), SortError> + Send + 'static,
) -> Task<Message> {
    let answer = |generation, result| SuggestMessage::Adopted { generation, result };
    let Some(saving) = in_index(hermes, ctx, work, answer) else {
        return Task::none();
    };
    on_page(&mut hermes.suggest, |state| {
        state.saving = true;
        state.problem = None;
    });
    saving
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

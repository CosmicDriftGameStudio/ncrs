use std::ffi::OsStr;
use std::path::Path;
use std::sync::Arc;

use iced::widget::operation;
use iced::Task;
use ncrs_core::INDEX_NOT_OPEN;
use ncrs_filing::filing::FilingModule;
use ncrs_filing::rules_work::{
    try_in_target, DocumentForRule, RuleChange, RuleTry, RulesAccess, SortTry,
};
use ncrs_filing::sorting::{try_mail_rule, MailCandidate};
use ncrs_i18n::Msg;
use ncrs_index::{DocumentId, RuleId, RuleStage, TargetId};
use ncrs_intake::{MailSortSource, SortSource};
use ncrs_ui_kit::focus::release_focus;

use crate::action::Action;
use crate::automatic_ask::AutomaticAsk;
use crate::ctx::Ctx;
use crate::message::{Message, RuleFormMessage, RulesMessage};
use crate::rule_form::{
    FormTry, MailProposal, MailWrite, RedSpot, RuleForm, RulePrefill, RuleSave, TRY_DEBOUNCE,
};
use crate::rules_page::RulesPage;
use crate::state::Hermes;
use crate::ui::condition_editor::CONDITION_VALUE_FIELD_IDS;

/// The analysis starts with the view; the list appears when it is done.
pub fn update(
    hermes: &mut Hermes,
    message: RulesMessage,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) -> Task<Message> {
    let task = update_page(hermes, message, ctx, actions);
    if let Some(form) = hermes.rules.as_mut().and_then(RulesPage::form_mut) {
        form.offer_mail_folders(&ctx.mail_folders);
    }
    task
}

fn update_page(
    hermes: &mut Hermes,
    message: RulesMessage,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) -> Task<Message> {
    match message {
        RulesMessage::Loaded { generation, result } => {
            if generation != hermes.rules_generation {
                return Task::none();
            }
            if let Some(view) = hermes.rules.as_mut() {
                match result {
                    Ok(load) => view.loaded(load),
                    Err(detail) => view.failed(detail),
                }
            }
            if let Some(rule) = hermes.rule_to_edit.take() {
                let at = hermes
                    .rules
                    .as_ref()
                    .and_then(|view| view.rows().iter().position(|listed| listed.rule.id == rule));
                if let (Some(view), Some(index)) = (hermes.rules.as_mut(), at) {
                    view.begin_edit(index);
                }
            }
            schedule_rule_try(hermes)
        }
        RulesMessage::AskAutomatic { rule, oks } => {
            hermes.automatic.push(AutomaticAsk { rule, oks });
            Task::none()
        }
        RulesMessage::AutomaticAnswer(yes) => {
            let Some(ask) = hermes.automatic.take_current() else {
                return Task::none();
            };
            if !yes {
                return Task::none();
            }
            let Some(access) = hermes.filing.as_ref().and_then(FilingModule::rules_access) else {
                actions.push(Action::ShowError(INDEX_NOT_OPEN.to_owned()));
                return Task::none();
            };
            Task::perform(
                tokio::task::spawn_blocking(move || {
                    access.set_rule_stage(ask.rule, RuleStage::Automatic)
                }),
                |joined| {
                    let result = joined.unwrap_or_else(|join| Err(join.to_string()));
                    Message::Rules(RulesMessage::AutomaticSet(result))
                },
            )
        }
        RulesMessage::AutomaticSet(result) => match result {
            Ok(()) => {
                actions.push(Action::RulesChanged);
                Task::batch([
                    reload(hermes),
                    super::activity::read(hermes).unwrap_or_else(Task::none),
                ])
            }
            Err(detail) => {
                actions.push(Action::ShowError(detail));
                Task::none()
            }
        },
        RulesMessage::MailsLoaded { generation, result } => {
            if generation != hermes.rules_generation {
                return Task::none();
            }
            if let Some(view) = hermes.rules.as_mut() {
                match result {
                    Ok(mails) => view.set_mails(mails),
                    Err(detail) => view.failed(detail),
                }
            }
            Task::none()
        }
        RulesMessage::Counted { generation, result } => {
            // Without an answer the numbers stay as they were; the next load says why.
            if let (Some(view), Ok(hits)) = (hermes.rules.as_mut(), result) {
                if generation == hermes.rules_generation {
                    view.counted(&hits);
                }
            }
            Task::none()
        }
        RulesMessage::ToggleAt(index) => {
            let change = hermes
                .rules
                .as_mut()
                .and_then(|view| view.begin_toggle(index));
            run_rule_change(hermes, change)
        }
        RulesMessage::ReorderAt { index, delta } => {
            let change = hermes
                .rules
                .as_mut()
                .and_then(|view| view.begin_move(index, delta));
            run_rule_change(hermes, change)
        }
        RulesMessage::AskDelete(index) => {
            if let Some(view) = hermes.rules.as_mut() {
                view.ask_delete(index);
            }
            Task::none()
        }
        RulesMessage::CancelDelete => {
            if let Some(view) = hermes.rules.as_mut() {
                view.cancel_delete();
            }
            Task::none()
        }
        RulesMessage::ConfirmDelete => {
            let change = hermes.rules.as_mut().and_then(RulesPage::begin_delete);
            run_rule_change(hermes, change)
        }
        RulesMessage::Changed { generation, result } => {
            if generation != hermes.rules_generation {
                return Task::none();
            }
            match result {
                Ok(()) => {
                    hermes.watching.mark_all();
                    actions.push(Action::RulesChanged);
                    run_rules_load(hermes)
                }
                Err(detail) => {
                    if let Some(view) = hermes.rules.as_mut() {
                        view.failed(detail);
                    }
                    Task::none()
                }
            }
        }
        RulesMessage::NewIn(target) => {
            if let Some(view) = hermes.rules.as_mut() {
                view.begin_new_in(target);
            }
            Task::batch([focus_rule_form(hermes), schedule_rule_try(hermes)])
        }
        RulesMessage::ClearTagFilter => {
            if let Some(view) = hermes.rules.as_mut() {
                view.clear_tag_filter();
            }
            Task::none()
        }
        RulesMessage::Edit(index) => {
            if let Some(view) = hermes.rules.as_mut() {
                view.begin_edit(index);
            }
            Task::batch([focus_rule_form(hermes), schedule_rule_try(hermes)])
        }
        RulesMessage::Form(form_message) => update_rule_form(hermes, form_message, ctx, actions),
        RulesMessage::TryElapsed(generation) => run_rule_try(hermes, generation, ctx),
        RulesMessage::Tried { generation, result } => {
            if let Some(form) = hermes.rules.as_mut().and_then(RulesPage::form_mut) {
                form.try_answered(generation, result);
            }
            Task::none()
        }
        RulesMessage::MailTried { generation, result } => {
            if let Some(form) = hermes.rules.as_mut().and_then(RulesPage::form_mut) {
                form.mail_try_answered(generation, result);
            }
            Task::none()
        }
        RulesMessage::DocumentLoaded(result) => match result {
            Ok(Some(document)) => {
                document_loaded(hermes, document, ctx);
                Task::batch([focus_rule_form(hermes), schedule_rule_try(hermes)])
            }
            Ok(None) => Task::none(),
            Err(detail) => {
                actions.push(Action::ShowError(detail));
                Task::none()
            }
        },
    }
}

/// The form that waited for its document fills in, unless the user typed.
fn document_loaded(hermes: &mut Hermes, document: DocumentForRule, ctx: &Ctx<'_>) {
    let Some(form) = hermes.rules.as_mut().and_then(RulesPage::form_mut) else {
        return;
    };
    if form.is_edited() {
        return;
    }
    let prefill = RulePrefill {
        sender: document.sender,
        kind: document.kind,
        tags: document.tags,
        pattern: String::new(),
    };
    let destination = form.destination.clone();
    let called = std::mem::take(&mut form.name);
    let mut filled = RuleForm::from_document(prefill, ctx.kinds, document.text.as_deref());
    if filled.name.is_empty() {
        filled.name = called;
    }
    *form = filled.in_target(destination);
}

fn focus_rule_form(hermes: &Hermes) -> Task<Message> {
    if hermes
        .rules
        .as_ref()
        .is_some_and(|view| view.form().is_some())
    {
        operation::focus(crate::ui::rules::NAME_FIELD_ID)
    } else {
        Task::none()
    }
}

/// A page that only carried a form is of no use once the form is gone.
fn drop_if_spent(hermes: &mut Hermes) {
    if hermes.rules.as_ref().is_some_and(RulesPage::is_spent) {
        hermes.rules = None;
    }
}

/// Closes the form without saving, if there is one; whether there was one.
fn cancel_rule_form(hermes: &mut Hermes) -> bool {
    let cancelled = hermes.rules.as_mut().is_some_and(RulesPage::cancel_form);
    drop_if_spent(hermes);
    cancelled
}

/// Closes the dialog that is up: the delete question or the form.
pub fn close_dialog(hermes: &mut Hermes) -> Task<Message> {
    if let Some(view) = hermes.rules.as_mut() {
        let backed_out_of_automatic = view
            .form_mut()
            .is_some_and(|form| std::mem::take(&mut form.confirming_automatic));
        if !backed_out_of_automatic && !view.cancel_delete() {
            view.cancel_form();
        }
    }
    drop_if_spent(hermes);
    release_focus()
}

/// Opens the rule dialog for a new rule of `target` (the main one without),
/// over whatever is shown, with no settings page needed. With a document the
/// form starts from what the index knows of it once that is read; until then,
/// and where that names no sender, the rule is called like the file at `path`.
pub fn open_rule_form(
    hermes: &mut Hermes,
    target: Option<TargetId>,
    document: Option<DocumentId>,
    path: Option<&Path>,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) -> Task<Message> {
    let mut form = RuleForm::new();
    if let Some(stem) = path.and_then(Path::file_stem).and_then(OsStr::to_str) {
        stem.clone_into(&mut form.name);
    }
    let form_in_target = form.in_target(target.unwrap_or_else(TargetId::main));
    let read_document = match (
        document,
        hermes.filing.as_ref().and_then(FilingModule::rules_access),
    ) {
        (Some(id), Some(access)) => Task::perform(
            tokio::task::spawn_blocking(move || access.document_for_rule(id)),
            |joined| {
                Message::Rules(RulesMessage::DocumentLoaded(
                    joined.unwrap_or_else(|join| Err(join.to_string())),
                ))
            },
        ),
        _ => Task::none(),
    };
    actions.push(Action::CloseContextMenu);
    match hermes.rules.as_mut() {
        Some(view) => view.open_form(form_in_target),
        None => {
            hermes.rules = Some(RulesPage::for_form(
                form_in_target,
                Arc::clone(&ctx.kinds.catalog),
            ));
        }
    }
    Task::batch([
        read_document,
        focus_rule_form(hermes),
        schedule_rule_try(hermes),
    ])
}

/// The form changed: its try waits for the form to rest.
pub(in crate::update) fn schedule_rule_try(hermes: &mut Hermes) -> Task<Message> {
    let Some(form) = hermes.rules.as_mut().and_then(RulesPage::form_mut) else {
        return Task::none();
    };
    let generation = form.restart_try();
    Task::perform(
        async { tokio::time::sleep(TRY_DEBOUNCE).await },
        move |()| Message::Rules(RulesMessage::TryElapsed(generation)),
    )
}

/// The first source that files into `target`: the files the trial plans.
fn trial_source(hermes: &Hermes, target: &TargetId) -> Option<SortSource> {
    hermes
        .filing_config
        .sources
        .iter()
        .map(|setting| &setting.source)
        .find(|source| source.targets.contains(target))
        .cloned()
}

fn run_rule_try(hermes: &mut Hermes, generation: u64, ctx: &Ctx<'_>) -> Task<Message> {
    let Some(FormTry { target, rule }) = hermes
        .rules
        .as_mut()
        .and_then(RulesPage::form_mut)
        .and_then(|form| form.try_request(generation))
    else {
        return Task::none();
    };
    let mail_proposal = hermes
        .rules
        .as_ref()
        .and_then(RulesPage::form)
        .and_then(|form| form.mail_proposal.clone());
    if let Some(proposal) = mail_proposal {
        return run_mail_try(hermes, generation, ctx, target, rule, proposal);
    }
    let source = trial_source(hermes, &target);
    let access = hermes
        .filing
        .as_ref()
        .and_then(|module| module.sorting_access(Arc::clone(&ctx.trash.0)));
    let immediate = match (&source, &access) {
        (None, _) => Some(Ok(SortTry::default())),
        (_, None) => Some(Err(INDEX_NOT_OPEN.to_owned())),
        _ => None,
    };
    if let Some(result) = immediate {
        if let Some(form) = hermes.rules.as_mut().and_then(RulesPage::form_mut) {
            form.try_answered(generation, result);
        }
        return Task::none();
    }
    let (Some(tried_source), Some(sorting_access)) = (source, access) else {
        return Task::none();
    };
    Task::perform(
        tokio::task::spawn_blocking(move || {
            try_in_target(&sorting_access, &tried_source, &target, rule)
        }),
        move |joined| {
            let result = joined.unwrap_or_else(|join| Err(join.to_string()));
            Message::Rules(RulesMessage::Tried { generation, result })
        },
    )
}

/// The dry run of a proposed mail rule over the mails of its account.
fn run_mail_try(
    hermes: &mut Hermes,
    generation: u64,
    ctx: &Ctx<'_>,
    target: TargetId,
    rule: RuleTry,
    proposal: MailProposal,
) -> Task<Message> {
    let Some(access) = hermes
        .filing
        .as_ref()
        .and_then(|module| module.sorting_access(Arc::clone(&ctx.trash.0)))
    else {
        if let Some(form) = hermes.rules.as_mut().and_then(RulesPage::form_mut) {
            form.mail_try_answered(generation, Err(INDEX_NOT_OPEN.to_owned()));
        }
        return Task::none();
    };
    let sources: Vec<MailSortSource> = hermes
        .filing_config
        .mail_sources
        .iter()
        .map(|setting| setting.source.clone())
        .collect();
    let candidate = MailCandidate {
        target,
        replaces: rule.replaces,
        spec: rule.spec,
    };
    Task::perform(
        tokio::task::spawn_blocking(move || {
            try_mail_rule(
                &access,
                &sources,
                &proposal.account,
                &candidate,
                &proposal.before,
            )
        }),
        move |joined| {
            let result = joined.unwrap_or_else(|join| Err(join.to_string()));
            Message::Rules(RulesMessage::MailTried { generation, result })
        },
    )
}

fn update_rule_form(
    hermes: &mut Hermes,
    message: RuleFormMessage,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) -> Task<Message> {
    let target_roots: Vec<(TargetId, std::path::PathBuf)> = hermes
        .filing_config
        .targets
        .iter()
        .map(|setting| (setting.target.id.clone(), setting.target.path.clone()))
        .collect();
    let Some(view) = hermes.rules.as_mut() else {
        return Task::none();
    };
    let root_of = |form: &RuleForm| {
        target_roots
            .iter()
            .find(|(id, _)| *id == form.destination)
            .map(|(_, path)| path.clone())
    };
    match message {
        RuleFormMessage::ChooseSubfolder => {
            if let Some(form) = view.form() {
                if let Some(root) = root_of(form) {
                    let typed = root.join(form.subfolder_cleaned());
                    actions.push(Action::PickRuleSubfolder(if typed.is_dir() {
                        typed
                    } else {
                        root
                    }));
                }
            }
            Task::none()
        }
        RuleFormMessage::SubfolderPicked(picked) => {
            let Some(form) = view.form_mut() else {
                return Task::none();
            };
            let (Some(folder), Some(root)) = (picked, root_of(form)) else {
                return Task::none();
            };
            if !form.subfolder_picked(&root, &folder) {
                actions.push(Action::ShowNotice(
                    ctx.lang.text(Msg::RulesFormSubfolderOutside).to_owned(),
                ));
                return Task::none();
            }
            schedule_rule_try(hermes)
        }
        RuleFormMessage::Save => {
            let save = view.begin_save();
            let mail = view.form().map(RuleForm::mail_write).unwrap_or_default();
            let refused = save.is_none() && view.form().is_some_and(|form| !form.saving);
            let red_spot = view
                .form_mut()
                .filter(|_| refused)
                .and_then(RuleForm::next_red_spot);
            match red_spot {
                Some(RedSpot::Condition(row)) => {
                    if let Some(id) = CONDITION_VALUE_FIELD_IDS.get(row) {
                        return operation::focus(*id);
                    }
                }
                Some(RedSpot::Pattern) => {
                    return operation::focus(crate::ui::rules::PATTERN_FIELD_ID);
                }
                None => {}
            }
            run_rule_save(hermes, save, mail)
        }
        RuleFormMessage::Cancel => {
            cancel_rule_form(hermes);
            release_focus()
        }
        RuleFormMessage::Saved { generation, result } => {
            if generation != hermes.rules_generation {
                return Task::none();
            }
            match result {
                Ok(id) => {
                    view.saved(id);
                    hermes.watching.mark_all();
                    actions.push(Action::RulesChanged);
                    if hermes.rules.as_ref().is_some_and(RulesPage::is_spent) {
                        hermes.rules = None;
                        return release_focus();
                    }
                    run_rules_load(hermes)
                }
                Err(detail) => {
                    view.save_failed(detail);
                    Task::none()
                }
            }
        }
        RuleFormMessage::OpenTagInput => {
            if let Some(form) = view.form_mut() {
                form.update(RuleFormMessage::OpenTagInput);
            }
            operation::focus(crate::ui::rules::TAG_FIELD_ID)
        }
        looked_at @ (RuleFormMessage::FocusBlock(_) | RuleFormMessage::ToggleMailSection) => {
            if let Some(form) = view.form_mut() {
                form.update(looked_at);
            }
            Task::none()
        }
        field_change => {
            if let Some(form) = view.form_mut() {
                form.update(field_change);
            }
            schedule_rule_try(hermes)
        }
    }
}

pub fn open(hermes: &mut Hermes, ctx: &Ctx<'_>, actions: &mut Vec<Action>) -> Task<Message> {
    if hermes
        .rules
        .as_ref()
        .is_some_and(|page| !page.is_form_only() || page.form().is_some())
    {
        return Task::none();
    }
    actions.push(Action::CloseContextMenu);
    hermes.rules_generation = hermes.rules_generation.wrapping_add(1);
    hermes.rules = Some(
        RulesPage::new()
            .with_kinds(Arc::clone(&ctx.kinds.catalog))
            .with_tag_filter(hermes.rules_tag_filter.take()),
    );
    Task::batch([
        run_rules_load(hermes),
        super::targets::load_states(hermes, ctx),
    ])
}

fn rules_access(hermes: &mut Hermes) -> Option<RulesAccess> {
    let access = hermes.filing.as_ref().and_then(FilingModule::rules_access);
    if access.is_none() {
        if let Some(view) = hermes.rules.as_mut() {
            view.failed(INDEX_NOT_OPEN.to_owned());
        }
    }
    access
}

/// Reads the rules again, if the page is up: what the targets page shows of
/// them changed behind the rules' own back.
pub fn reload(hermes: &mut Hermes) -> Task<Message> {
    if hermes.rules.is_none() {
        return Task::none();
    }
    run_rules_load(hermes)
}

/// A run or an undo changed what the rules have filed: the open page counts again.
pub fn count_again(hermes: &Hermes) -> Task<Message> {
    let open_rules = hermes
        .rules
        .as_ref()
        .and(hermes.filing.as_ref())
        .and_then(FilingModule::rules_access);
    let Some(access) = open_rules else {
        return Task::none();
    };
    let generation = hermes.rules_generation;
    Task::perform(
        tokio::task::spawn_blocking(move || access.hits()),
        move |joined| {
            let result = joined.unwrap_or_else(|join| Err(join.to_string()));
            Message::Rules(RulesMessage::Counted { generation, result })
        },
    )
}

fn run_rules_load(hermes: &mut Hermes) -> Task<Message> {
    let generation = hermes.rules_generation;
    let Some(access) = rules_access(hermes) else {
        return Task::none();
    };
    let mails_access = access.clone();
    Task::batch([
        Task::perform(
            tokio::task::spawn_blocking(move || mails_access.rule_mails()),
            move |joined| {
                let result = joined.unwrap_or_else(|join| Err(join.to_string()));
                Message::Rules(RulesMessage::MailsLoaded { generation, result })
            },
        ),
        Task::perform(
            tokio::task::spawn_blocking(move || access.load()),
            move |joined| {
                let result = joined.unwrap_or_else(|join| Err(join.to_string()));
                Message::Rules(RulesMessage::Loaded { generation, result })
            },
        ),
    ])
}

/// The rule first, then what of its mail part the form changed: the mail part
/// needs the id of the rule.
fn save_with_mail(access: &RulesAccess, save: RuleSave, mail: MailWrite) -> Result<RuleId, String> {
    let id = access.save(save)?;
    if let Some(folder) = mail.move_to {
        access.set_rule_mail_move_to(id, folder.as_deref())?;
    }
    if let Some(stage) = mail.stage {
        access.set_rule_stage(id, stage)?;
    }
    Ok(id)
}

fn run_rule_save(
    hermes: &mut Hermes,
    requested: Option<RuleSave>,
    mail: MailWrite,
) -> Task<Message> {
    let Some(save) = requested else {
        return Task::none();
    };
    let generation = hermes.rules_generation;
    let Some(access) = rules_access(hermes) else {
        if let Some(form) = hermes.rules.as_mut().and_then(RulesPage::form_mut) {
            form.saving = false;
        }
        return Task::none();
    };
    Task::perform(
        tokio::task::spawn_blocking(move || save_with_mail(&access, save, mail)),
        move |joined| {
            let result = joined.unwrap_or_else(|join| Err(join.to_string()));
            Message::Rules(RulesMessage::Form(RuleFormMessage::Saved {
                generation,
                result,
            }))
        },
    )
}

fn run_rule_change(hermes: &mut Hermes, requested: Option<RuleChange>) -> Task<Message> {
    let Some(change) = requested else {
        return Task::none();
    };
    let generation = hermes.rules_generation;
    let Some(access) = rules_access(hermes) else {
        return Task::none();
    };
    Task::perform(
        tokio::task::spawn_blocking(move || access.apply(change)),
        move |joined| {
            let result = joined.unwrap_or_else(|join| Err(join.to_string()));
            Message::Rules(RulesMessage::Changed { generation, result })
        },
    )
}

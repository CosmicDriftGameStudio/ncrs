//! The state changes of the Hermes pages. What reaches outside them comes back
//! as actions. Each page has its own entry; the app routes the messages.

mod activity;
mod column;
mod filing_job;
mod hermes_file;
mod index_setup;
mod lifecycle;
mod list;
mod mail_runs;
mod overview;
mod rules;
mod sorting;
mod status;
mod suggest;
mod tags;
mod targets;
#[cfg(test)]
mod test_ctx;
mod watching;

use std::path::{Path, PathBuf};

use iced::Task;
use ncrs_config::config::FilingWriteError;
use ncrs_i18n::Msg;
use ncrs_ui_kit::focus::release_focus;

use crate::action::{Action, ProtectionStep};
use crate::activity_page::{ActivityPage, ActivityView};
use crate::ctx::Ctx;
use crate::message::{ActivityMessage, FilingStatusMessage, HermesPage, Message, RulesMessage};
use crate::rule_form::RuleForm;
use crate::rules_page::RulesPage;
use crate::saved_queries::{self, SavedQueries};
use crate::source_dialog::SourceDialogKind;
use crate::state::Hermes;
use crate::tags_page::TagsPage;
use crate::watching::SourceRun;
use ncrs_config::config::Filing;
use ncrs_index::{DocumentId, TargetId};

pub use self::column::{refresh_hermes_column, request_hermes_column};
pub use self::filing_job::{run_filing_work, run_filing_work_after};
pub use self::lifecycle::SavedFilingApplies;
pub use self::mail_runs::mail_changed;
pub use self::status::{open_filing_status_page, request_hermes_counts};
pub use self::suggest::{
    open_mail as open_suggest_mail, open_rule as open_suggest_rule,
    open_scheme as open_suggest_scheme,
};
pub use self::targets::open_dialog_then_suggest as open_target_dialog;

pub type Outcome = (Task<Message>, Vec<Action>);

/// Runs `work` off the UI thread; that it broke off is an error like its own.
pub fn blocking<T, E, M>(
    work: impl FnOnce() -> Result<T, E> + Send + 'static,
    answer: impl FnOnce(Result<T, String>) -> M + Send + 'static,
) -> Task<M>
where
    T: Send + 'static,
    E: Send + 'static,
    M: Send + 'static,
    String: From<E>,
{
    Task::perform(tokio::task::spawn_blocking(work), |joined| {
        answer(joined.map_or_else(|join| Err(join.to_string()), |done| Ok(done?)))
    })
}

/// Changes the page that is up, if there is one.
fn on_page<P, R>(page: &mut Option<P>, change: impl FnOnce(&mut P) -> R) {
    if let Some(open) = page.as_mut() {
        change(open);
    }
}

/// Writes the config off the UI thread; that it broke off is an error like its own.
fn writing<T: Send + 'static>(
    write: impl FnOnce() -> Result<T, FilingWriteError> + Send + 'static,
    answer: impl FnOnce(Result<T, FilingWriteError>) -> Message + Send + 'static,
) -> Task<Message> {
    Task::perform(tokio::task::spawn_blocking(write), |joined| {
        answer(joined.unwrap_or_else(|join| {
            Err(FilingWriteError::Io {
                path: PathBuf::new(),
                reason: join.to_string(),
            })
        }))
    })
}

fn config_path(ctx: &Ctx<'_>, actions: &mut Vec<Action>) -> Option<PathBuf> {
    if ctx.config_path.is_none() {
        actions.push(Action::ShowError(
            ctx.lang.text(Msg::FilingSetupNoConfigPath).to_owned(),
        ));
    }
    ctx.config_path.map(PathBuf::from)
}

/// The settings show `page`: what the other Hermes pages held is dropped and
/// the data of this one is read.
pub fn show_page(hermes: &mut Hermes, page: HermesPage, ctx: &Ctx<'_>) -> Outcome {
    let mut actions = Vec::new();
    hermes.close_pages();
    if hermes.reveal.as_ref().and_then(list::page_of) != Some(page) {
        hermes.reveal = None;
    }
    let task = match page {
        HermesPage::SavedQueries => saved_queries::open(hermes, ctx, &mut actions),
        HermesPage::Sorting => {
            let rules_task = rules::open(hermes, ctx, &mut actions);
            Task::batch([sorting::open(hermes, ctx), rules_task])
        }
        HermesPage::Tags => tags::open(hermes, ctx, &mut actions),
        HermesPage::Activity => activity::open(hermes, ctx, &mut actions),
        HermesPage::Inspection => {
            let (task, opened) = open_filing_status_page(hermes, ctx);
            actions.extend(opened);
            task
        }
    };
    let followed = list::follow(hermes, ctx, &actions);
    (Task::batch([release_focus(), task, followed]), actions)
}

/// The settings show none of the Hermes pages any more.
pub fn leave_pages(hermes: &mut Hermes) -> Task<Message> {
    hermes.close_pages();
    release_focus()
}

/// The app is closing: a file being read now must not count as a crash.
pub fn closing(hermes: &Hermes) {
    if let Some(module) = &hermes.filing {
        module.forget_reading_marker();
    }
}

/// A dialog of the page is up, and the next Escape closes it.
pub fn dialog_is_open(hermes: &Hermes) -> bool {
    hermes.index_setup.is_some()
        || automatic_is_on_screen(hermes)
        || hermes
            .activity
            .as_ref()
            .is_some_and(ActivityPage::dialog_is_open)
        || hermes
            .sorting
            .as_ref()
            .is_some_and(|page| page.asked_run().is_some())
        || hermes.source_dialog.is_some()
        || hermes.target_dialog.is_some()
        || hermes.target_removal.is_some()
        || hermes.suggest.is_some()
        || hermes.rules.as_ref().is_some_and(RulesPage::dialog_is_open)
        || hermes.tags.as_ref().is_some_and(TagsPage::dialog_is_open)
        || hermes
            .saved_queries
            .as_ref()
            .is_some_and(|page| page.dialog().is_some())
}

/// A question about a rule waits unseen while the activity shows its journal.
fn automatic_is_on_screen(hermes: &Hermes) -> bool {
    let shows_rules = |page: &ActivityPage| page.view() == ActivityView::Rules;
    hermes.automatic.is_asking() && hermes.activity.as_ref().is_none_or(shows_rules)
}

/// Closing the dialog that is up would throw away typed input.
fn dialog_holds_unsaved_input(hermes: &Hermes) -> bool {
    hermes
        .rules
        .as_ref()
        .and_then(RulesPage::form)
        .is_some_and(RuleForm::is_edited)
        || hermes
            .saved_queries
            .as_ref()
            .is_some_and(SavedQueries::holds_unsaved_input)
}

/// Closes the dialog that is up; `None` when there was none. A dialog with
/// typed input stays up, its own Cancel button is the way to drop it.
pub fn close_dialog(hermes: &mut Hermes) -> Option<Task<Message>> {
    if !dialog_is_open(hermes) {
        return None;
    }
    // The setup dialog lies over everything; while it saves, Escape waits.
    if let Some(setup) = hermes.index_setup.as_ref() {
        if setup.is_choosing() {
            hermes.index_setup = None;
        }
        return Some(Task::none());
    }
    // The question before a file goes back or before an undo goes away.
    if let Some(page) = hermes.activity.as_mut() {
        if page.dialog_is_open() {
            if !page.cancel_put_back() {
                page.cancel_undo();
            }
            return Some(Task::none());
        }
    }
    // The question about a rule running by itself lies over everything.
    if automatic_is_on_screen(hermes) {
        hermes.automatic.take_current();
        return Some(Task::none());
    }
    // The dialog of a target opens over the one of a source and goes first.
    if hermes.target_dialog.take().is_some()
        || hermes.source_dialog.take().is_some()
        || hermes.target_removal.take().is_some()
    {
        return Some(Task::none());
    }
    // The rule form opens over the dialog of the proposals and goes first.
    if !hermes.rules.as_ref().is_some_and(RulesPage::dialog_is_open) && hermes.suggest.is_some() {
        suggest::close(hermes);
        return Some(Task::none());
    }
    if dialog_holds_unsaved_input(hermes) {
        return Some(Task::none());
    }
    sorting::cancel_undo(hermes);
    let closed = Task::batch([rules::close_dialog(hermes), tags::close_dialog(hermes)]);
    if let Some(page) = hermes.saved_queries.as_mut() {
        page.cancel_step();
    }
    suggest::after_rules(hermes);
    Some(closed)
}

/// The one entry of the Hermes pages for the messages that need nothing but
/// the state and the context. `None` for the message the app answers itself:
/// the settings switch.
pub fn update(hermes: &mut Hermes, message: Message, ctx: &Ctx<'_>) -> Option<Outcome> {
    let (task, actions) = dispatch(hermes, message, ctx)?;
    let followed = list::follow(hermes, ctx, &actions);
    Some((Task::batch([task, followed]), actions))
}

fn dispatch(hermes: &mut Hermes, message: Message, ctx: &Ctx<'_>) -> Option<Outcome> {
    let mut actions = Vec::new();
    let task = match message {
        Message::Filing(inner) => {
            let task = lifecycle::update_filing(hermes, inner, ctx, &mut actions);
            Task::batch([task, suggest::resume(hermes, ctx)])
        }
        Message::FilingStatus(inner) => {
            return Some(status::update_filing_status(hermes, inner, ctx))
        }
        Message::HermesOverview(inner) => overview::update(hermes, inner, ctx, &mut actions),
        Message::Rules(inner) => {
            let task = rules::update(hermes, inner, ctx, &mut actions);
            let marking = suggest::after_rules_marking(hermes, ctx);
            Task::batch([task, marking])
        }
        Message::Sorting(inner) => sorting::update(hermes, inner, ctx, &mut actions),
        Message::Targets(inner) => {
            sorting::tick_new_targets(hermes, &inner);
            targets::update(hermes, inner, ctx, &mut actions)
        }
        Message::Suggest(inner) => return Some(suggest::update(hermes, inner, ctx)),
        Message::SavedQueries(inner) => return Some(saved_queries::update(hermes, inner, ctx)),
        Message::Tags(inner) => tags::update(hermes, inner, ctx, &mut actions),
        Message::Activity(inner) => activity::update(hermes, inner, ctx, &mut actions),
        Message::ContinuousFiled(result) => return Some(continuous_filed(hermes, result, ctx)),
        Message::MailAutomaticDone {
            account,
            folder,
            result,
        } => mail_runs::done(hermes, &(account, folder), result, ctx, &mut actions),
        Message::HermesColumn(inner) => {
            column::update_hermes_column(hermes, inner, ctx, &mut actions)
        }
        Message::HermesFile(inner) => hermes_file::update(hermes, inner, ctx, &mut actions),
        Message::List(inner) => list::update(hermes, inner, ctx, &mut actions),
        Message::ToggleFileListTags => return None,
    };
    Some((task, actions))
}

/// `update` for the messages of one page.
fn updated(hermes: &mut Hermes, message: Message, ctx: &Ctx<'_>) -> Outcome {
    update(hermes, message, ctx).unwrap_or_else(|| (Task::none(), Vec::new()))
}

pub fn update_rules(hermes: &mut Hermes, message: RulesMessage, ctx: &Ctx<'_>) -> Outcome {
    updated(hermes, Message::Rules(message), ctx)
}

pub fn update_activity(hermes: &mut Hermes, message: ActivityMessage, ctx: &Ctx<'_>) -> Outcome {
    updated(hermes, Message::Activity(message), ctx)
}

pub fn update_filing_status(
    hermes: &mut Hermes,
    message: FilingStatusMessage,
    ctx: &Ctx<'_>,
) -> Outcome {
    updated(hermes, Message::FilingStatus(message), ctx)
}

/// Opens the rule dialog over whatever is shown; see `rules::open_rule_form`.
pub fn open_rule_form(
    hermes: &mut Hermes,
    target: Option<TargetId>,
    document: Option<DocumentId>,
    path: Option<&Path>,
    ctx: &Ctx<'_>,
) -> Outcome {
    let mut actions = Vec::new();
    let task = rules::open_rule_form(hermes, target, document, path, ctx, &mut actions);
    (task, actions)
}

/// Opens the dialog of the source at `folder`, or of a new one, or of the
/// one-off filing of the folder; it works over every tab.
pub fn open_source_dialog(
    hermes: &mut Hermes,
    folder: Option<PathBuf>,
    kind: SourceDialogKind,
) -> Task<Message> {
    sorting::open_dialog(hermes, folder, kind)
}

pub fn exclude_from_hermes(hermes: &Hermes, paths: Vec<PathBuf>) -> Outcome {
    let mut actions = Vec::new();
    let task = hermes_file::exclude_from_hermes(hermes, paths, &mut actions);
    (task, actions)
}

pub fn continuous_filed(
    hermes: &mut Hermes,
    result: Result<Vec<SourceRun>, String>,
    ctx: &Ctx<'_>,
) -> Outcome {
    let mut actions = Vec::new();
    watching::continuous_filed(hermes, result, ctx, &mut actions);
    (runs_changed(hermes, ctx), actions)
}

/// A run is over: the open page that lists runs reads them again, and what the
/// rules have filed with them.
pub fn runs_changed(hermes: &Hermes, ctx: &Ctx<'_>) -> Task<Message> {
    let history = hermes.sorting.as_ref().map(|_| sorting::load(hermes, ctx));
    let activity = hermes
        .activity
        .as_ref()
        .and_then(|_| activity::read(hermes));
    let counts = rules::count_again(hermes);
    Task::batch(history.into_iter().chain(activity).chain([counts]))
}

pub fn read_paths_again(hermes: &mut Hermes, paths: Vec<PathBuf>, ctx: &Ctx<'_>) -> Outcome {
    let mut actions = Vec::new();
    hermes_file::read_paths_again(hermes, paths, ctx, &mut actions);
    (Task::none(), actions)
}

pub fn role_save_failed(hermes: &Hermes, error: &FilingWriteError, ctx: &Ctx<'_>) -> Outcome {
    let mut actions = Vec::new();
    hermes_file::role_save_failed(hermes, error, ctx, &mut actions);
    (Task::none(), actions)
}

pub fn start_filing_module(hermes: &mut Hermes, filing: &Filing, ctx: &Ctx<'_>) -> Outcome {
    (
        lifecycle::start_filing_module(hermes, filing, ctx),
        Vec::new(),
    )
}

pub fn restart_hermes_module(hermes: &mut Hermes, ctx: &Ctx<'_>) -> Outcome {
    (lifecycle::restart_hermes_module(hermes, ctx), Vec::new())
}

pub fn filing_restarted(hermes: &mut Hermes, generation: u64, ctx: &Ctx<'_>) -> Outcome {
    (
        lifecycle::filing_restarted(hermes, generation, ctx),
        Vec::new(),
    )
}

pub fn change_protection(hermes: &mut Hermes, begin: ProtectionStep, ctx: &Ctx<'_>) -> Outcome {
    (lifecycle::change_protection(hermes, begin, ctx), Vec::new())
}

/// The saved filing list takes over, now or at the next start.
pub fn apply_saved_filing(
    hermes: &mut Hermes,
    filing: Filing,
    ctx: &Ctx<'_>,
) -> (SavedFilingApplies, Outcome) {
    let (applies, task) = lifecycle::apply_saved_filing(hermes, filing, ctx);
    (applies, (task, Vec::new()))
}

/// An AI setting changed: the module is rebuilt now or at the next start.
pub fn apply_ai_change(
    hermes: &mut Hermes,
    filing: Filing,
    ctx: &Ctx<'_>,
) -> (SavedFilingApplies, Outcome) {
    let (applies, task) = lifecycle::apply_ai_change(hermes, filing, ctx);
    (applies, (task, Vec::new()))
}

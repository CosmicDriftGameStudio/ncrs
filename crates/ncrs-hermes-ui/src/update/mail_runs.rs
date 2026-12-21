//! The automatic runs of the watched mail sources: when the mails of a folder
//! changed, the rows of a plan that a rule in the "automatic" stage takes are
//! filed without waiting for the user's OK.

use std::sync::Arc;

use iced::Task;
use ncrs_config::config::MailAccount;
use ncrs_filing::sorting::{
    automatic_entries, plan_mail, run_mail, MailOutcome, MailRunRequest, MailServer, RunError,
    SortingAccess,
};
use ncrs_fs::transfer::Counting;
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_intake::MailSortSource;

use super::rules;
use crate::action::Action;
use crate::ctx::Ctx;
use crate::mail_watching::MailKey;
use crate::message::Message;
use crate::state::Hermes;

/// The mails of `folder` of the account `account` changed: files what the
/// watched, not paused mail sources of that folder take by themselves. A source
/// that is being filed is filed once more afterwards.
pub fn mail_changed(
    hermes: &mut Hermes,
    account: &str,
    folder: &str,
    ctx: &Ctx<'_>,
) -> Task<Message> {
    let key = (account.to_owned(), folder.to_owned());
    start(hermes, &key, ctx)
}

fn start(hermes: &mut Hermes, key: &MailKey, ctx: &Ctx<'_>) -> Task<Message> {
    if !ctx.watching_allowed || !hermes.filing_config.hermes_on() {
        return Task::none();
    }
    let Some(server) = ctx.mail_server.clone() else {
        return Task::none();
    };
    let sources: Vec<MailSortSource> = hermes
        .filing_config
        .mail_sources
        .iter()
        .filter(|setting| {
            let source = &setting.source;
            setting.paused.is_none()
                && source.watch
                && (source.account.as_str(), source.folder.as_str())
                    == (key.0.as_str(), key.1.as_str())
        })
        .map(|setting| setting.source.clone())
        .collect();
    if sources.is_empty() {
        return Task::none();
    }
    let Some(access) = hermes
        .filing
        .as_ref()
        .and_then(|module| module.sorting_access(Arc::clone(&ctx.trash.0)))
    else {
        return Task::none();
    };
    if !hermes.mail_watching.begin(key) {
        return Task::none();
    }
    let name = fill_template(
        ctx.lang.text(Msg::HermesChatRunNameContinuous),
        &[("{folder}", &key.1)],
    );
    let done_key = key.clone();
    Task::perform(
        tokio::task::spawn_blocking(move || {
            file_automatically(&access, server.as_ref(), &sources, &name)
        }),
        move |joined| Message::MailAutomaticDone {
            account: done_key.0.clone(),
            folder: done_key.1.clone(),
            result: joined.unwrap_or_else(|join| Err(join.to_string())),
        },
    )
}

/// The plan of every source, and the run of the rows that may go alone. The
/// number of mails filed.
fn file_automatically(
    access: &SortingAccess,
    server: &(dyn MailServer + Send + Sync),
    sources: &[MailSortSource],
    name: &str,
) -> Result<usize, String> {
    let mut filed = 0;
    let mut problem = None;
    for source in sources {
        match file_source(access, server, source, name) {
            Ok(count) => filed += count,
            Err(detail) => problem = problem.or(Some(detail)),
        }
    }
    match (filed, problem) {
        (0, Some(detail)) => Err(detail),
        _ => Ok(filed),
    }
}

fn file_source(
    access: &SortingAccess,
    server: &dyn MailServer,
    source: &MailSortSource,
    name: &str,
) -> Result<usize, String> {
    let plan = plan_mail(access, source).map_err(|err| err.to_string())?;
    let entries = automatic_entries(&plan);
    if entries.is_empty() {
        return Ok(0);
    }
    let request = MailRunRequest {
        name: name.to_owned(),
        source: source.clone(),
        automatic: true,
        entries,
    };
    let report = match run_mail(access, server, &request, &mut Counting) {
        Ok(report) => report,
        // The next change finds out when the targets are back.
        Err(RunError::Waiting(_)) => return Ok(0),
        Err(err) => return Err(err.to_string()),
    };
    let is_filed = |outcome: &MailOutcome| matches!(outcome, MailOutcome::Filed { .. });
    let filed = report
        .entries
        .iter()
        .filter(|(_, outcome)| is_filed(outcome))
        .count();
    let failure = report
        .entries
        .iter()
        .find_map(|(_, outcome)| match outcome {
            MailOutcome::ServerFailed(err) => Some(err.to_string()),
            MailOutcome::MoveFailed(reason) => Some(reason.clone()),
            _ => None,
        });
    match (filed, failure) {
        (0, Some(detail)) => Err(detail),
        _ => Ok(filed),
    }
}

/// An automatic run is over: what was filed is told, a problem once, and a
/// change that came meanwhile starts the next run.
pub fn done(
    hermes: &mut Hermes,
    key: &MailKey,
    result: Result<usize, String>,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) -> Task<Message> {
    let settled = hermes.mail_watching.finish(key, &result);
    let mut counted = Task::none();
    if let Ok(count) = &result {
        if *count > 0 {
            counted = rules::count_again(hermes);
            actions.push(Action::RequestHermesCounts);
            actions.push(Action::ShowNotice(filed_notice(ctx.lang, *count)));
        }
    }
    actions.extend(
        settled.error.map(|detail| {
            Action::ShowError(problem_text(ctx.lang, ctx.mail_accounts, key, &detail))
        }),
    );
    if settled.run_again {
        return Task::batch([counted, start(hermes, key, ctx)]);
    }
    counted
}

fn filed_notice(lang: Language, count: usize) -> String {
    fill_template(
        lang.text(Msg::StatusMailsFiledAutomatically),
        &[("{count}", &count.to_string())],
    )
}

pub fn account_name(accounts: &[MailAccount], id: &str) -> String {
    accounts
        .iter()
        .find(|account| account.id == id)
        .map_or_else(|| id.to_owned(), |account| account.name.clone())
}

fn problem_text(lang: Language, accounts: &[MailAccount], key: &MailKey, detail: &str) -> String {
    fill_template(
        lang.text(Msg::StatusMailAutomaticFailed),
        &[
            ("{account}", &account_name(accounts, &key.0)),
            ("{folder}", &key.1),
            ("{reason}", detail),
        ],
    )
}

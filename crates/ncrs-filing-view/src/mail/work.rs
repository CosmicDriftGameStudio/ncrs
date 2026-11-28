//! Planning, running and undoing for a mailbox, off the UI thread.

use std::sync::{Arc, PoisonError};

use iced::Task;
use ncrs_filing::sorting::{
    plan_mail, run_mail, undo_mail_run, MailRunRequest, MailServer, RowState, SortingAccess,
};
use ncrs_i18n::{Language, Msg};
use ncrs_index::RuleId;
use ncrs_intake::MailSortSource;

use super::message::{Decided, MailMessage};
use super::state::MailSession;
use crate::decide::plan_error_text;
use crate::message::Message;
use crate::run::{run_error_text, RunProgress, Shared};
use crate::texts::say;

/// The server the filing asks; the app plugs the live connection in.
#[derive(Clone)]
pub struct Server(pub Arc<dyn MailServer + Send + Sync>);

impl std::fmt::Debug for Server {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Server")
    }
}

fn rule_moves(
    access: &SortingAccess,
    rows: &[ncrs_filing::sorting::MailPlanRow],
    lang: Language,
) -> Result<std::collections::HashMap<RuleId, Option<String>>, String> {
    let mut rules: Vec<RuleId> = Vec::new();
    for row in rows {
        rules.extend(row.rule);
        for attachment in &row.attachments {
            if let RowState::Several(places) = &attachment.state {
                rules.extend(places.iter().map(|place| place.rule));
            }
        }
    }
    let guard = access.slot.lock().unwrap_or_else(PoisonError::into_inner);
    let index = guard
        .as_ref()
        .ok_or_else(|| lang.text(Msg::IndexNotOpen).to_owned())?;
    let mut moves = std::collections::HashMap::new();
    for rule in rules {
        if let std::collections::hash_map::Entry::Vacant(slot) = moves.entry(rule) {
            let found = index.rule_mail(rule).map_err(|err| err.to_string())?;
            slot.insert(found.move_to_folder);
        }
    }
    Ok(moves)
}

pub fn decide_mail(
    access: &SortingAccess,
    source: &MailSortSource,
    lang: Language,
) -> Result<Decided, String> {
    let plan = plan_mail(access, source).map_err(|err| plan_error_text(lang, &err))?;
    let moves = rule_moves(access, &plan.rows, lang)?;
    Ok(Decided {
        rows: plan.rows,
        waiting: plan.waiting,
        targets: access.configured_targets(),
        rule_names: access.rule_names()?,
        moves,
    })
}

pub fn plan_task(
    session: &mut MailSession,
    access: SortingAccess,
    lang: Language,
) -> Task<Message> {
    session.planning = true;
    session.stale = false;
    let id = session.id;
    let source = session.source.clone();
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || decide_mail(&access, &source, lang))
                .await
                .unwrap_or_else(|err| Err(err.to_string()))
                .map(Box::new)
        },
        move |result| {
            Message::Mail(MailMessage::Planned {
                session: id,
                result,
            })
        },
    )
}

pub fn run_name(session: &MailSession, lang: Language) -> String {
    let place = format!(
        "{} \u{203a} {}",
        session.account_name(),
        session.source.folder
    );
    say(lang, Msg::HermesChatRunName, &[("folder", &place)])
}

pub fn run_task(
    session: &mut MailSession,
    access: SortingAccess,
    server: Server,
    lang: Language,
) -> Task<Message> {
    let request = MailRunRequest {
        name: run_name(session, lang),
        source: session.source.clone(),
        automatic: false,
        entries: session.entries(),
    };
    let progress = Arc::new(RunProgress::new(request.entries.len()));
    session.running = Some(Arc::clone(&progress));
    let id = session.id;
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || {
                run_mail(&access, &*server.0, &request, &mut Shared(progress))
                    .map_err(|err| run_error_text(lang, &access, &err))
            })
            .await
            .unwrap_or_else(|err| Err(err.to_string()))
            .map(Box::new)
        },
        move |result| Message::Mail(MailMessage::Ran(id, result)),
    )
}

pub fn undo_task(
    session: &mut MailSession,
    access: SortingAccess,
    server: Server,
) -> Task<Message> {
    let Some(batch) = session.last_run else {
        return Task::none();
    };
    session.undoing = true;
    let id = session.id;
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || undo_mail_run(&access, &*server.0, batch))
                .await
                .unwrap_or_else(|err| Err(err.to_string()))
                .map(Box::new)
        },
        move |result| Message::Mail(MailMessage::Undone(id, result)),
    )
}

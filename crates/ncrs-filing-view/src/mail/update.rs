//! What a message does to the filing tab of a mailbox.

use iced::Task;
use ncrs_filing::sorting::{
    MailOutcome, MailRunReport, MailServerError, NameAnswer, RowState, Taken,
};
use ncrs_i18n::{Language, Msg};
use ncrs_index::{DocumentId, TargetId};
use ncrs_intake::{canonical_path, LocationTransfer, MailSortSource};
use ncrs_ui_kit::row_scroll::row_into_view;

use super::message::{Decided, MailMessage};
use super::row_words::mail_folder;
use super::state::{
    kind_of, AutomaticQuestion, Change, FiledMail, Kind, Link, MailSession, NotFiled,
    NotFiledCause, Outcome, Reread,
};
use super::texts::rule_target;
use super::work::{plan_task, reread_task, run_task};
use crate::action::Action;
use crate::ctx::Ctx;
use crate::folders::names_in;
use crate::message::Message;
use crate::scroll::{LEFT_ROW_ID, LEFT_SCROLL_ID, RIGHT_ROW_ID, RIGHT_SCROLL_ID};
use crate::state::{Session, State};
use crate::texts::say;

type Step = (Task<Message>, Option<Action>);

fn nothing() -> Step {
    (Task::none(), None)
}

fn only(task: Task<Message>) -> Step {
    (task, None)
}

/// A new session for the mailbox of `source`. An open one is stopped, but a run in progress
/// stays. Nothing is filed by opening.
pub fn open_mail(state: &mut State, source: MailSortSource, ctx: &Ctx) -> Task<Message> {
    if state.mail.as_ref().is_some_and(MailSession::is_busy)
        || state.session.as_ref().is_some_and(Session::is_filing)
    {
        return Task::none();
    }
    crate::state::stop(state);
    state.session = None;
    let mut session = MailSession::new(source, ctx.mail_accounts.clone());
    let task = plan_again(&mut session, ctx);
    state.mail = Some(session);
    state.bar_has_focus = false;
    task
}

fn plan_again(session: &mut MailSession, ctx: &Ctx) -> Task<Message> {
    let Some(access) = ctx.access.clone() else {
        session.error = Some(ctx.lang.text(Msg::IndexNotOpen).to_owned());
        return Task::none();
    };
    session.error = None;
    plan_task(session, access, ctx.lang)
}

/// Plans with what is known, now or once the work in hand is done.
fn plan_when_idle(session: &mut MailSession, ctx: &Ctx) -> Task<Message> {
    if session.planning || session.is_busy() {
        session.stale = true;
        return Task::none();
    }
    plan_again(session, ctx)
}

/// What a message does while the tab shows a mailbox.
pub fn update(state: &mut State, message: Message, ctx: &Ctx) -> Step {
    if message == Message::Cancel {
        if let Some(session) = state
            .mail
            .as_mut()
            .filter(|session| !session.questions.is_empty())
        {
            return answer_question(session, false);
        }
        return cancel(state);
    }
    let Some(session) = state.mail.as_mut() else {
        return nothing();
    };
    match message {
        Message::Mail(mail_message) => mail_update(session, mail_message, ctx),
        Message::RulesChanged => only(plan_when_idle(session, ctx)),
        Message::Recheck => {
            if session.planning || session.is_busy() {
                return nothing();
            }
            session.outcome = None;
            only(plan_again(session, ctx))
        }
        Message::SelectNext => only(move_selection(session, true)),
        Message::SelectPrevious => only(move_selection(session, false)),
        Message::LinkNext => {
            mark_link(session, true);
            nothing()
        }
        Message::LinkPrevious => {
            mark_link(session, false);
            nothing()
        }
        Message::PressMarkedLink => press_marked_link(session, ctx),
        Message::PickFolder => pick_folder(session),
        Message::FolderPicked(folder) => folder_picked(session, folder, ctx),
        Message::Stay => toggle_selected(session),
        Message::File(_) if !session.questions.is_empty() => answer_question(session, false),
        Message::File(_) => only(file(session, ctx)),
        _ => nothing(),
    }
}

fn mail_update(session: &mut MailSession, message: MailMessage, ctx: &Ctx) -> Step {
    match message {
        MailMessage::Planned {
            session: id,
            result,
        } => {
            if id == session.id {
                return only(planned(session, result, ctx));
            }
            nothing()
        }
        MailMessage::Select(mail) => {
            select(session, mail);
            nothing()
        }
        MailMessage::ToggleSelected => toggle_selected(session),
        MailMessage::Choose(mail, target) => change(session, mail, pick(target, None)),
        MailMessage::Leave(mail)
            if session.not_filed().iter().any(|held| held.row.mail == mail) =>
        {
            if let Some(outcome) = session.outcome.as_mut() {
                outcome.not_filed.retain(|held| held.row.mail != mail);
            }
            nothing()
        }
        MailMessage::Leave(mail) => {
            let step = change(session, mail, Change::Stay);
            next_waiting_after_taken(session, mail);
            step
        }
        MailMessage::Assign(mail) => {
            select(session, mail);
            pick_folder(session)
        }
        MailMessage::MakeRule(mail) => {
            let action = Action::OpenRuleForm {
                target: session.source.targets.first().cloned(),
                document: Some(mail),
                path: std::path::PathBuf::new(),
            };
            (Task::none(), Some(action))
        }
        MailMessage::ShowSelected => (Task::none(), session.selected.map(Action::ShowMail)),
        MailMessage::Ran(id, result) => ran(session, id, result, ctx),
        MailMessage::Undo => (
            Task::none(),
            session
                .last_run
                .filter(|_| !session.is_busy())
                .map(|run| Action::AskUndoRun { run }),
        ),
        MailMessage::EditRule(rule) => (Task::none(), Some(Action::EditRule(rule))),
        MailMessage::RunUndone(run) => {
            if session.last_run == Some(run) {
                session.last_run = None;
            }
            nothing()
        }
        MailMessage::AnswerTaken(mail, answer) => {
            let step = answer_taken(session, mail, answer);
            next_waiting_after_taken(session, mail);
            step
        }
        MailMessage::PressLink(at) => {
            let pressed = session
                .selected_row()
                .and_then(|row| Some((row.mail, session.links(row).get(at)?.clone())));
            match pressed {
                Some((mail, link)) => mail_update(session, link_message(link, mail), ctx),
                None => nothing(),
            }
        }
        MailMessage::ToggleUnfolded => {
            session.plan_unfolded = !session.plan_unfolded;
            nothing()
        }
        MailMessage::ToggleDone => {
            session.done_unfolded = !session.done_unfolded;
            nothing()
        }
        MailMessage::ToggleWaits => {
            session.waits_unfolded = !session.waits_unfolded;
            nothing()
        }
        MailMessage::ToggleExplanation => (
            Task::none(),
            Some(Action::SetExplanationHidden(!ctx.explanation_hidden)),
        ),
        MailMessage::Reread(mail) => only(reread(session, mail, ctx)),
        MailMessage::RereadDone(id, result) => reread_done(session, id, result, ctx),
        MailMessage::Automatic(yes) => answer_question(session, yes),
        MailMessage::ToggleOnlyNew => {
            session.only_new = !session.only_new;
            nothing()
        }
        MailMessage::ToggleTarget(target) => {
            if !session.flipped_targets.remove(&target) {
                session.flipped_targets.insert(target);
            }
            nothing()
        }
        MailMessage::ToggleTag(mail) => {
            if !session.tagged.remove(&mail) {
                session.tagged.insert(mail);
            }
            nothing()
        }
        MailMessage::OpenActivity => (Task::none(), Some(Action::OpenActivity)),
        MailMessage::OpenAccounts => (Task::none(), Some(Action::OpenAccounts)),
        MailMessage::SetBlocked(blocked) => {
            session.blocked = blocked;
            nothing()
        }
        MailMessage::Noop => nothing(),
    }
}

fn pick(target: TargetId, folder: Option<std::path::PathBuf>) -> Change {
    Change::Target { target, folder }
}

fn planned(
    session: &mut MailSession,
    result: Result<Box<Decided>, String>,
    ctx: &Ctx,
) -> Task<Message> {
    session.planning = false;
    let decided = match result {
        Ok(decided) => *decided,
        Err(reason) => {
            session.error = Some(reason).filter(|problem| !problem.is_empty());
            return Task::none();
        }
    };
    let first = !session.planned;
    session.planned = true;
    // A mail with no attachment that no rule moves has nothing to file.
    session.rows = decided
        .rows
        .into_iter()
        .filter(|row| !row.attachments.is_empty() || row.rule_mail.move_to_folder.is_some())
        .collect();
    session.waiting = decided.waiting;
    session.targets = decided.targets;
    session.rule_names = decided.rule_names;
    session.moves = decided.moves;
    session.existing = decided.existing;
    session.target_folders = decided.target_folders;
    session.today = std::time::SystemTime::now();
    drop_old_changes(session);
    if first || session.selected.is_none() {
        session.selected = session.order().first().copied();
    }
    if session.stale && !session.is_busy() {
        return plan_again(session, ctx);
    }
    Task::none()
}

/// What no longer has a row or is done already.
fn drop_old_changes(session: &mut MailSession) {
    let rows = &session.rows;
    session
        .changes
        .retain(|mail, _| rows.iter().any(|row| row.mail == *mail));
    if !session
        .selected
        .is_some_and(|selected| rows.iter().any(|row| row.mail == selected))
    {
        session.selected = None;
    }
    session.marked_link = None;
}

fn select(session: &mut MailSession, mail: DocumentId) {
    session.marked_link = None;
    session.selected = Some(mail);
}

fn move_selection(session: &mut MailSession, forward: bool) -> Task<Message> {
    let order = session.order();
    let at = session
        .selected
        .and_then(|selected| order.iter().position(|mail| *mail == selected));
    let next = match (at, forward) {
        (None, _) => 0,
        (Some(index), true) => (index + 1).min(order.len().saturating_sub(1)),
        (Some(index), false) => index.saturating_sub(1),
    };
    if let Some(mail) = order.get(next).copied() {
        select(session, mail);
    }
    Task::batch([
        row_into_view(LEFT_SCROLL_ID, LEFT_ROW_ID),
        row_into_view(RIGHT_SCROLL_ID, RIGHT_ROW_ID),
    ])
}

fn mark_link(session: &mut MailSession, forward: bool) {
    let links = session
        .selected_row()
        .map_or(0, |row| session.links(row).len());
    session.marked_link = match (session.marked_link, forward) {
        _ if links == 0 => None,
        (None, true) => Some(0),
        (None, false) => None,
        (Some(at), true) => Some((at + 1).min(links - 1)),
        (Some(at), false) => at.checked_sub(1),
    };
}

pub fn link_message(link: Link, mail: DocumentId) -> MailMessage {
    match link {
        Link::Only(target) => MailMessage::Choose(mail, target),
        Link::PickTarget => MailMessage::Assign(mail),
        Link::MakeRule => MailMessage::MakeRule(mail),
        Link::Leave => MailMessage::Leave(mail),
        Link::Suffix => MailMessage::AnswerTaken(mail, NameAnswer::Suffix),
        Link::Replace => MailMessage::AnswerTaken(mail, NameAnswer::Replace),
    }
}

fn press_marked_link(session: &mut MailSession, ctx: &Ctx) -> Step {
    let pressed = session
        .marked_link
        .zip(session.selected_row())
        .and_then(|(at, row)| {
            let link = session.links(row).into_iter().nth(at)?;
            Some(link_message(link, row.mail))
        });
    match pressed {
        Some(message) => mail_update(session, message, ctx),
        None => nothing(),
    }
}

fn change(session: &mut MailSession, mail: DocumentId, change: Change) -> Step {
    if session.is_busy() {
        return nothing();
    }
    session.marked_link = None;
    session.outcome = None;
    session.error = None;
    session.changes.insert(mail, change);
    nothing()
}

fn toggle_selected(session: &mut MailSession) -> Step {
    let Some(mail) = session.selected else {
        return nothing();
    };
    if session.is_busy() {
        return nothing();
    }
    if session.changes.remove(&mail).is_none() {
        session.changes.insert(mail, Change::Stay);
        session.outcome = None;
    }
    session.marked_link = None;
    nothing()
}

fn pick_folder(session: &MailSession) -> Step {
    let start = session
        .source_targets()
        .next()
        .map(|(_, target)| target.path.clone());
    (
        Task::none(),
        session
            .selected_row()
            .and(start)
            .map(|first_folder| Action::PickFolder {
                start: first_folder,
            }),
    )
}

/// A folder the user picked was not in the plan: its files are read so the tree shows them.
fn read_existing(session: &mut MailSession, target: &TargetId, below: &std::path::Path) {
    let Some(root) = session
        .targets
        .iter()
        .find(|known| known.id == *target)
        .map(|known| known.path.clone())
    else {
        return;
    };
    session
        .existing
        .entry((target.clone(), below.to_path_buf()))
        .or_insert_with(|| names_in(&root.join(below)));
}

fn folder_picked(session: &mut MailSession, folder: Option<std::path::PathBuf>, ctx: &Ctx) -> Step {
    let (Some(picked), Some(mail)) = (folder, session.selected) else {
        return nothing();
    };
    let real_folder = canonical_path(&picked).unwrap_or(picked);
    let found = session
        .source_targets()
        .filter_map(|(_, target)| {
            let relative = real_folder.strip_prefix(&target.path).ok()?;
            Some((target.id.clone(), relative.to_path_buf()))
        })
        .min_by_key(|(_, relative)| relative.components().count());
    match found {
        Some((target, below)) => {
            read_existing(session, &target, &below);
            change(session, mail, pick(target, Some(below)))
        }
        None => {
            session.error = Some(ctx.lang.text(Msg::FilingViewErrorOutside).to_owned());
            nothing()
        }
    }
}

fn file(session: &mut MailSession, ctx: &Ctx) -> Task<Message> {
    if !session.can_file() {
        return Task::none();
    }
    let Some(access) = ctx.access.clone() else {
        session.error = Some(ctx.lang.text(Msg::IndexNotOpen).to_owned());
        return Task::none();
    };
    let Some(server) = ctx.mail_server.clone() else {
        session.error = Some(ctx.lang.text(Msg::FilingViewMailNoServer).to_owned());
        return Task::none();
    };
    session.outcome = None;
    session.error = None;
    session.marked_link = None;
    run_task(session, access, server, ctx.lang)
}

fn subject_of(session: &MailSession, mail: DocumentId) -> String {
    session
        .row(mail)
        .map_or_else(String::new, |row| row.facts.subject.clone())
}

fn outcome_of(session: &MailSession, report: &MailRunReport, lang: Language) -> Outcome {
    let mut outcome = Outcome::default();
    for (mail, result) in &report.entries {
        let subject = subject_of(session, *mail);
        let problem =
            |msg: Msg, reason: &str| say(lang, msg, &[("mail", &subject), ("reason", reason)]);
        match result {
            MailOutcome::Filed { .. } => {
                outcome.filed += 1;
                if let Some(row) = session.row(*mail) {
                    let answer = match session.changes.get(mail) {
                        Some(Change::OnTaken(answer)) => Some(*answer),
                        _ => None,
                    };
                    let suffixed = (answer == Some(NameAnswer::Suffix))
                        .then(|| session.free_name(row))
                        .flatten();
                    outcome.done.push(FiledMail {
                        row: row.clone(),
                        answer,
                        suffixed,
                    });
                }
            }
            MailOutcome::MovedAway | MailOutcome::GoneOnServer | MailOutcome::AttachmentChanged => {
                outcome.changed += 1;
                let cause = match result {
                    MailOutcome::MovedAway => NotFiledCause::MovedAway,
                    MailOutcome::GoneOnServer => NotFiledCause::GoneOnServer,
                    _ => NotFiledCause::AttachmentChanged,
                };
                if let Some(row) = session.row(*mail) {
                    outcome.not_filed.push(NotFiled {
                        row: row.clone(),
                        cause,
                        reread: Reread::Idle,
                    });
                }
            }
            MailOutcome::ServerFailed(error) => {
                outcome.server_failed += 1;
                let reason = match error {
                    MailServerError::Gone => lang.text(Msg::FilingViewMailServerGone).to_owned(),
                    MailServerError::Unreachable(said) | MailServerError::Failed(said) => {
                        said.clone()
                    }
                };
                outcome
                    .problems
                    .push(problem(Msg::FilingViewMailProblemServer, &reason));
            }
            MailOutcome::MoveFailed(reason) => {
                outcome.move_failed += 1;
                outcome
                    .problems
                    .push(problem(Msg::FilingViewMailProblemMove, reason));
            }
            MailOutcome::Incomplete(_) => {
                outcome
                    .problems
                    .push(problem(Msg::FilingViewMailProblemIncomplete, ""));
            }
        }
    }
    outcome
}

fn ran(
    session: &mut MailSession,
    id: u64,
    result: Result<Box<MailRunReport>, String>,
    ctx: &Ctx,
) -> Step {
    if id != session.id {
        return nothing();
    }
    session.running = None;
    let report = match result {
        Ok(report) => report,
        Err(reason) => {
            let task = plan_again(session, ctx);
            session.error = Some(reason);
            return only(task);
        }
    };
    let outcome = outcome_of(session, &report, ctx.lang);
    session.changes.retain(|_, change| *change == Change::Stay);
    session.last_run = report.run.or(session.last_run);
    session.notice = None;
    let filed = outcome.filed;
    session.outcome = Some(outcome);
    let task = plan_again(session, ctx);
    let (plan, waits) = session.listed();
    let left = (plan.len() + waits.len()).saturating_sub(filed);
    let questions: Vec<AutomaticQuestion> = report
        .ask_automatic
        .iter()
        .map(|(rule, oks)| automatic_question(session, *rule, *oks, ctx.lang))
        .collect();
    session.questions.extend(questions);
    let filed_action = (report.run.is_some()).then(|| Action::Filed {
        source: std::path::PathBuf::new(),
        transfer: LocationTransfer::Copy,
        filed,
        left,
        batch: report.run,
    });
    (task, filed_action)
}

fn automatic_question(
    session: &MailSession,
    rule: ncrs_index::RuleId,
    oks: u32,
    lang: Language,
) -> AutomaticQuestion {
    let example = session
        .rows
        .iter()
        .find(|row| row.rule == Some(rule))
        .map(|row| {
            let rule_name = session.rule_name(rule);
            let target = rule_target(session, row, lang);
            match mail_folder(session, row, lang) {
                Some(folder) => say(
                    lang,
                    Msg::FilingViewMailAskExample,
                    &[
                        ("rule", rule_name),
                        ("target", &target),
                        ("folder", &folder),
                    ],
                ),
                None => say(
                    lang,
                    Msg::FilingViewMailAskExampleStays,
                    &[("rule", rule_name), ("target", &target)],
                ),
            }
        })
        .unwrap_or_default();
    AutomaticQuestion {
        rule,
        oks,
        name: session.rule_name(rule).to_owned(),
        example,
    }
}

/// The first question is answered; a yes makes the rule automatic.
fn answer_question(session: &mut MailSession, yes: bool) -> Step {
    if session.questions.is_empty() {
        return nothing();
    }
    let asked = session.questions.remove(0);
    (
        Task::none(),
        yes.then_some(Action::MakeAutomatic {
            rule: asked.rule,
            oks: asked.oks,
        }),
    )
}

/// Only a name that lies on the disk can be replaced; one that another mail of the plan takes
/// has no file to put in the trash yet.
/// A mail that was waiting for its answer is done with; the bar goes on to the next one that waits.
fn next_waiting_after_taken(session: &mut MailSession, answered: DocumentId) {
    let was_taken = session
        .row(answered)
        .is_some_and(|row| kind_of(row) == Kind::Taken);
    if !was_taken || session.selected != Some(answered) {
        return;
    }
    if let Some(next) = session.listed().1.first().map(|row| row.mail) {
        select(session, next);
    }
}

fn answer_taken(session: &mut MailSession, mail: DocumentId, answer: NameAnswer) -> Step {
    let replaceable = session.row(mail).is_some_and(|row| {
        row.attachments.iter().any(|attachment| {
            matches!(
                attachment.state,
                RowState::NameTaken {
                    by: Taken::OnDisk,
                    ..
                }
            )
        })
    });
    let allowed = match answer {
        NameAnswer::Suffix => session
            .row(mail)
            .is_some_and(|row| kind_of(row) == Kind::Taken),
        NameAnswer::Replace => replaceable,
    };
    if !allowed {
        return nothing();
    }
    change(session, mail, Change::OnTaken(answer))
}

fn reread(session: &mut MailSession, mail: DocumentId, ctx: &Ctx) -> Task<Message> {
    let Some(place) = session.row(mail).map(|row| row.place.clone()) else {
        return Task::none();
    };
    if session.is_busy() {
        return Task::none();
    }
    let (Some(access), Some(server)) = (ctx.access.clone(), ctx.mail_server.clone()) else {
        session.error = Some(ctx.lang.text(Msg::FilingViewMailNoServer).to_owned());
        return Task::none();
    };
    session.error = None;
    set_reread(session, mail, Reread::Reading);
    // The new plan replaces the old rows; what the user chose for the mail was about those.
    session.changes.remove(&mail);
    reread_task(session, access, server, place, mail)
}

fn reread_done(
    session: &mut MailSession,
    id: u64,
    result: Result<usize, String>,
    ctx: &Ctx,
) -> Step {
    if id != session.id {
        return nothing();
    }
    session.rereading = false;
    let task = plan_again(session, ctx);
    let reading = session
        .not_filed()
        .iter()
        .find_map(|held| (held.reread == Reread::Reading).then_some(held.row.mail));
    match reading {
        Some(mail) => set_reread(session, mail, Reread::Done(result)),
        None => {
            if let Err(reason) = result {
                session.error = Some(reason);
            }
        }
    }
    only(task)
}

/// Where the new reading of a mail the run did not file stands.
fn set_reread(session: &mut MailSession, mail: DocumentId, state: Reread) {
    if let Some(held) = session.outcome.as_mut().and_then(|outcome| {
        outcome
            .not_filed
            .iter_mut()
            .find(|held| held.row.mail == mail)
    }) {
        held.reread = state;
    }
}

/// A run is stopped first and the tab stays to show what it did.
fn cancel(state: &mut State) -> Step {
    if let Some(session) = &state.mail {
        if let Some(running) = &session.running {
            running.stop();
            return nothing();
        }
        if session.is_busy() {
            return nothing();
        }
    }
    crate::state::stop(state);
    state.mail = None;
    (Task::none(), Some(Action::Close))
}

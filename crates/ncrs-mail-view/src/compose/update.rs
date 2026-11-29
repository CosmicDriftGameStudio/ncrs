//! What a message does to the form, and the calls that go to the mail source.

use std::sync::Arc;

use iced::futures::StreamExt as _;
use iced::widget::{operation, Id};
use iced::Task;
use ncrs_i18n::Msg;
use ncrs_ui_kit::mail_kit::DraftFocus;

use super::addresses::{fragment, with_picked};
use super::message::Message as ComposeMessage;
use super::open::{add_file, compose_facts};
use super::outgoing::{build, run_send, Problem};
use super::state::{Ask, Compose, Field, Phase, SendFailureKind, SendResult};
use super::view::{ID_TEXT, ID_TO};
use crate::action::Action;
use crate::ctx::Ctx;
use crate::message::{Message, Scope};
use crate::source::SourceError;
use crate::state::{Failure, State};
use crate::texts::fill;
use crate::update::{choose_scope, job_task, note_error, Job, Outcome};

fn nothing() -> Outcome {
    (Task::none(), Vec::new())
}

fn quiet(task: Task<Message>) -> Outcome {
    (task, Vec::new())
}

fn ask_app(action: Action) -> Outcome {
    (Task::none(), vec![action])
}

fn wrap(message: ComposeMessage) -> Message {
    Message::Compose(message)
}

/// An edit of the user: the form is not clean any more, and a failure shown is stale.
fn touch(form: &mut Compose) {
    form.dirty = true;
    if matches!(form.phase, Phase::NotSent { .. }) {
        form.phase = Phase::Editing;
    }
}

pub(in crate::compose) fn field_text(form: &Compose, field: Field) -> &str {
    match field {
        Field::To => &form.to,
        Field::Cc => &form.cc,
        Field::Bcc => &form.bcc,
        Field::Subject => &form.subject,
    }
}

fn field_mut(form: &mut Compose, field: Field) -> &mut String {
    match field {
        Field::To => &mut form.to,
        Field::Cc => &mut form.cc,
        Field::Bcc => &mut form.bcc,
        Field::Subject => &mut form.subject,
    }
}

fn close(state: &mut State) -> Outcome {
    if let Some(form) = state.compose.take() {
        state.mode = form.back;
    }
    nothing()
}

/// Esc: closes a question, leaves the form, or asks first when something would be lost.
pub fn escape(state: &mut State) -> Outcome {
    let Some(form) = state.compose.as_mut() else {
        return nothing();
    };
    if form.ask.take().is_some() || form.is_sending() {
        return nothing();
    }
    if form.dirty && !form.is_sent() {
        form.ask = Some(Ask {
            can_keep: true,
            focus: DraftFocus::Keep,
        });
        return nothing();
    }
    close(state)
}

fn ask_choices(ask: Ask) -> Vec<DraftFocus> {
    let mut choices = Vec::new();
    if ask.can_keep {
        choices.push(DraftFocus::Keep);
    }
    choices.push(DraftFocus::Discard);
    choices.push(DraftFocus::Cancel);
    choices
}

/// Tab in the question: the next button.
pub fn switch_ask_focus(state: &mut State) -> Outcome {
    if let Some(ask) = state.compose.as_mut().and_then(|form| form.ask.as_mut()) {
        let choices = ask_choices(*ask);
        let at = choices
            .iter()
            .position(|choice| *choice == ask.focus)
            .unwrap_or_default();
        ask.focus = choices
            .get((at + 1) % choices.len())
            .copied()
            .unwrap_or(DraftFocus::Cancel);
    }
    nothing()
}

/// Enter in the question: the button that has the focus.
pub fn enter_ask(state: &mut State, ctx: &Ctx) -> Outcome {
    let focus = state
        .compose
        .as_ref()
        .and_then(|form| form.ask)
        .map(|ask| ask.focus);
    let message = match focus {
        Some(DraftFocus::Keep) => ComposeMessage::Keep,
        Some(DraftFocus::Discard) => ComposeMessage::Discard,
        Some(DraftFocus::Cancel) | None => ComposeMessage::AskCancel,
    };
    update(state, message, ctx)
}

fn pick(form: &mut Compose, index: usize) {
    let Some(hint) = form.suggestions.get(index).cloned() else {
        return;
    };
    let field = form.suggest_field;
    let picked = with_picked(field_text(form, field), &hint.name, &hint.address);
    *field_mut(form, field) = picked;
    form.suggestions.clear();
    form.suggestion_chosen = 0;
    touch(form);
}

fn typed(form: &mut Compose, field: Field, value: String, ctx: &Ctx) -> Outcome {
    let wanted = fragment(&value).to_owned();
    *field_mut(form, field) = value;
    touch(form);
    if field == Field::Subject {
        form.suggestions.clear();
        return nothing();
    }
    form.suggest_field = field;
    if wanted.is_empty() {
        form.suggestions.clear();
        return nothing();
    }
    quiet(job_task(ctx, Job::Suggest(wanted)))
}

fn problem_words(problem: Problem, ctx: &Ctx) -> String {
    match problem {
        Problem::NoRecipient => ctx.lang.text(Msg::MailViewComposeNoRecipient).to_owned(),
        Problem::Invalid(piece) => fill(
            ctx.lang,
            Msg::MailViewComposeBadAddress,
            &[("{address}", &piece)],
        ),
    }
}

/// The mail goes out on a thread of its own; its progress and its end come back as messages.
fn send_task(ctx: &Ctx, outgoing: ncrs_mail::Outgoing) -> Task<Message> {
    let source = Arc::clone(&ctx.source);
    // The thread starts when the runtime polls the stream, not when the task is made.
    let started = iced::futures::stream::once(async move {
        let (sender, receiver) = iced::futures::channel::mpsc::unbounded::<Message>();
        std::thread::spawn(move || {
            let progress = sender.clone();
            let finished = run_send(source.as_ref(), &outgoing, move |done, total| {
                let _ignored =
                    progress.unbounded_send(wrap(ComposeMessage::SendProgress { done, total }));
            });
            let _ignored = sender.unbounded_send(finished);
        });
        receiver
    });
    Task::run(started.flatten(), |message| message)
}

fn send(state: &mut State, ctx: &Ctx) -> Outcome {
    let Some(form) = state.compose.as_mut() else {
        return nothing();
    };
    if !form.is_open_for_edits() {
        return nothing();
    }
    let outgoing = match build(form, true) {
        Ok(outgoing) => outgoing,
        Err(problem) => {
            let reason = problem_words(problem, ctx);
            state.failure = Some(Failure::Source(SourceError::Failed(reason)));
            return nothing();
        }
    };
    let text_bytes = u64::try_from(outgoing.text.len()).unwrap_or(u64::MAX);
    form.phase = Phase::Sending {
        done: 0,
        total: form.attachments_size().saturating_add(text_bytes).max(1),
    };
    state.failure = None;
    quiet(send_task(ctx, outgoing))
}

fn source_error_of(failure: &SendFailureKind) -> Option<SourceError> {
    match failure {
        SendFailureKind::PasswordRejected => Some(SourceError::PasswordRejected),
        SendFailureKind::SignInExpired => Some(SourceError::SignInExpired),
        SendFailureKind::Unreachable(host) => Some(SourceError::Unreachable { host: host.clone() }),
        SendFailureKind::TooLarge
        | SendFailureKind::Rejected(_)
        | SendFailureKind::AccountMissing
        | SendFailureKind::NoIndex
        | SendFailureKind::Interrupted
        | SendFailureKind::Other(_) => None,
    }
}

fn finished(state: &mut State, result: SendResult, ctx: &Ctx) -> Outcome {
    let Some(form) = state.compose.as_mut() else {
        return nothing();
    };
    match result {
        SendResult::Sent { at, sent_folder } => {
            form.suggestions.clear();
            form.phase = Phase::Sent {
                at,
                folder: sent_folder,
            };
            form.dirty = false;
        }
        SendResult::NotSent {
            failure,
            draft_folder,
        } => {
            let account = form.account.clone();
            if let Some(error) = source_error_of(&failure) {
                let after = state.account_state(&account).after(&error, ctx.now);
                state.account_states.insert(account, after);
            }
            if let Some(form_again) = state.compose.as_mut() {
                form_again.phase = Phase::NotSent {
                    failure,
                    draft_folder,
                };
            }
        }
    }
    nothing()
}

fn draft(state: &mut State, ctx: &Ctx, then_close: bool) -> Outcome {
    let Some(form) = state.compose.as_mut() else {
        return nothing();
    };
    form.ask = None;
    match build(form, false) {
        Ok(outgoing) => quiet(job_task(
            ctx,
            Job::Draft {
                outgoing,
                then_close,
            },
        )),
        Err(_) => nothing(),
    }
}

fn draft_saved(
    state: &mut State,
    result: Result<String, SourceError>,
    then_close: bool,
    ctx: &Ctx,
) -> Outcome {
    let account = state.compose.as_ref().map(|form| form.account.clone());
    match result {
        Ok(folder) => {
            if let Some(form) = state.compose.as_mut() {
                form.draft_saved_in = Some(folder);
                form.dirty = false;
            }
            if then_close {
                return close(state);
            }
        }
        Err(error) => note_error(state, account.as_deref(), error, ctx),
    }
    nothing()
}

fn open_sent(state: &mut State, ctx: &Ctx) -> Outcome {
    let sent = state.compose.as_ref().and_then(|form| match &form.phase {
        Phase::Sent {
            folder: Some(folder),
            ..
        } => Some((form.account.clone(), folder.clone())),
        _ => None,
    });
    let _closed = close(state);
    match sent {
        Some((account, folder)) if state.mailbox_of(&account, &folder).is_some() => {
            choose_scope(state, Scope::Folder { account, folder }, ctx)
        }
        _ => nothing(),
    }
}

fn choose_account(state: &mut State, account: String) -> Outcome {
    let works = state.account_state(&account).is_ready();
    if let Some(form) = state.compose.as_mut() {
        if form.is_open_for_edits() && (works || form.account == account) {
            form.account = account;
            touch(form);
        }
    }
    nothing()
}

fn attach_files(state: &mut State, paths: &[std::path::PathBuf]) -> Outcome {
    if let Some(form) = state
        .compose
        .as_mut()
        .filter(|form| form.is_open_for_edits())
    {
        let known = form.attachments.len();
        for path in paths {
            add_file(form, path);
        }
        for file in form.attachments.iter_mut().skip(known) {
            file.by_f5 = true;
        }
    }
    nothing()
}

fn edited(state: &mut State, action: iced::widget::text_editor::Action) -> Outcome {
    if let Some(form) = state.compose.as_mut().filter(|form| !form.is_sent()) {
        let edits = action.is_edit();
        form.suggestions.clear();
        form.editor.0.perform(action);
        if edits {
            touch(form);
        }
    }
    nothing()
}

fn submitted(state: &mut State, field: Field) -> Outcome {
    let picking = state.compose.as_mut().is_some_and(|form| {
        let picks = field == form.suggest_field && !form.suggestions.is_empty();
        if picks {
            pick(form, form.suggestion_chosen);
        }
        picks
    });
    if picking {
        nothing()
    } else {
        quiet(operation::focus_next())
    }
}

fn step_suggestion(state: &mut State, step: isize) -> Outcome {
    if let Some(form) = state.compose.as_mut() {
        let last = form.suggestions.len().saturating_sub(1);
        form.suggestion_chosen = form.suggestion_chosen.saturating_add_signed(step).min(last);
    }
    nothing()
}

pub fn update(state: &mut State, message: ComposeMessage, ctx: &Ctx) -> Outcome {
    if state.compose.is_none() {
        return nothing();
    }
    match message {
        ComposeMessage::Noop => nothing(),
        ComposeMessage::FocusStart => {
            let target = if state.compose.as_ref().is_some_and(Compose::is_reply) {
                ID_TEXT
            } else {
                ID_TO
            };
            quiet(operation::focus(Id::new(target)))
        }
        ComposeMessage::FromChosen(account) => choose_account(state, account),
        ComposeMessage::Input(field, value) => match state.compose.as_mut() {
            Some(form) if !form.is_sent() => typed(form, field, value, ctx),
            _ => nothing(),
        },
        ComposeMessage::Edited(action) => edited(state, action),
        ComposeMessage::Submitted(field) => submitted(state, field),
        ComposeMessage::SuggestionUp | ComposeMessage::SuggestionDown => {
            let step: isize = if message == ComposeMessage::SuggestionUp {
                -1
            } else {
                1
            };
            step_suggestion(state, step)
        }
        ComposeMessage::SuggestionPicked(index) => {
            if let Some(form) = state.compose.as_mut() {
                pick(form, index);
            }
            nothing()
        }
        ComposeMessage::Suggested { prefix, hints } => {
            if let Some(form) = state.compose.as_mut() {
                if fragment(field_text(form, form.suggest_field)) == prefix {
                    let typed_in_full = hints
                        .iter()
                        .any(|hint| hint.address.eq_ignore_ascii_case(&prefix));
                    form.suggestions = if typed_in_full { Vec::new() } else { hints };
                    form.suggestion_chosen = 0;
                }
            }
            nothing()
        }
        ComposeMessage::ToggleCc => {
            if let Some(form) = state.compose.as_mut() {
                form.show_cc = !form.show_cc;
            }
            nothing()
        }
        ComposeMessage::NextField => quiet(operation::focus_next()),
        ComposeMessage::AddAttachment => ask_app(Action::PickAttachment),
        ComposeMessage::AttachmentPicked(picked) => {
            if let (Some(form), Some(path)) = (state.compose.as_mut(), picked) {
                add_file(form, &path);
            }
            nothing()
        }
        ComposeMessage::AttachFiles(paths) => attach_files(state, &paths),
        ComposeMessage::FiledIn(places) => {
            if let Some(form) = state.compose.as_mut() {
                for (path, folder) in places {
                    for file in form.attachments.iter_mut().filter(|file| file.path == path) {
                        file.filed_in = Some(folder.clone());
                    }
                }
            }
            nothing()
        }
        ComposeMessage::RemoveAttachment(index) => {
            if let Some(form) = state.compose.as_mut() {
                if index < form.attachments.len() {
                    form.attachments.remove(index);
                    touch(form);
                }
            }
            nothing()
        }
        ComposeMessage::Send => send(state, ctx),
        ComposeMessage::SendProgress { done, total } => {
            if let Some(form) = state.compose.as_mut() {
                if form.is_sending() {
                    form.phase = Phase::Sending {
                        done: done.min(total),
                        total: total.max(1),
                    };
                }
            }
            nothing()
        }
        ComposeMessage::SendFinished(result) => finished(state, result, ctx),
        ComposeMessage::SaveDraft => draft(state, ctx, false),
        ComposeMessage::DraftSaved { result, then_close } => {
            draft_saved(state, result, then_close, ctx)
        }
        ComposeMessage::AskDiscard => {
            if let Some(form) = state.compose.as_mut() {
                if !form.is_sending() {
                    form.ask = Some(Ask {
                        can_keep: false,
                        focus: DraftFocus::Cancel,
                    });
                }
            }
            nothing()
        }
        ComposeMessage::Keep => draft(state, ctx, true),
        ComposeMessage::Discard => close(state),
        ComposeMessage::AskCancel => {
            if let Some(form) = state.compose.as_mut() {
                form.ask = None;
            }
            nothing()
        }
        ComposeMessage::HermesText => match compose_facts(state) {
            Some(facts) => ask_app(Action::AskHermesForText(facts)),
            None => nothing(),
        },
        ComposeMessage::OpenSent => open_sent(state, ctx),
        ComposeMessage::OpenAccounts => {
            let account = state.compose.as_ref().map(|form| form.account.clone());
            ask_app(Action::OpenAccounts { account })
        }
    }
}

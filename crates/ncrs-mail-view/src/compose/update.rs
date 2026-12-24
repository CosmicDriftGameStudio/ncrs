//! What a message does to the form, and the calls that go to the mail source.

use std::path::PathBuf;
use std::sync::Arc;

use iced::futures::StreamExt as _;
use iced::widget::{operation, Id};
use iced::Task;
use ncrs_i18n::Msg;
use ncrs_ui_kit::mail_kit::DraftFocus;
use ncrs_ui_kit::page::keys::PageKey;

use super::addresses::{fragment, split_complete, whole_recipient, with_picked};
use super::message::Message as ComposeMessage;
use super::open::add_file;
use super::outgoing::{build, run_send, Problem};
use super::state::{Ask, Compose, Field, Phase, Recipient, SendFailureKind, SendResult};
use super::view::{ID_TEXT, ID_TO};
use crate::action::Action;
use crate::ctx::Ctx;
use crate::message::{Message, Scope};
use crate::source::{AddressHint, SourceError};
use crate::state::{Failure, State};
use crate::texts::fill;
use crate::update::{ask, choose_scope, job_task, note_error, nothing, quiet, Job, Outcome};

/// An edit of the user: the form is not clean any more, and a failure shown is stale.
pub(in crate::compose) fn touch(form: &mut Compose) {
    form.dirty = true;
    form.revision = form.revision.wrapping_add(1);
    if matches!(form.phase, Phase::NotSent { .. }) {
        form.phase = Phase::Editing;
    }
}

pub(in crate::compose) fn field_text(form: &Compose, field: Field) -> &str {
    match field {
        Field::To => &form.to_input,
        Field::Cc => &form.cc,
        Field::Bcc => &form.bcc,
        Field::Subject => &form.subject,
    }
}

fn field_mut(form: &mut Compose, field: Field) -> &mut String {
    match field {
        Field::To => &mut form.to_input,
        Field::Cc => &mut form.cc,
        Field::Bcc => &mut form.bcc,
        Field::Subject => &mut form.subject,
    }
}

/// Leaves the form. An answer that failed to send stays in the outbox, with its text.
fn close(state: &mut State) -> Outcome {
    if let Some(form) = state.compose.take() {
        state.mode = form.back;
        if matches!(form.phase, Phase::NotSent { .. }) {
            super::outbox::keep(state, form);
        }
    }
    nothing()
}

/// Throws the form away.
fn discard(state: &mut State) -> Outcome {
    if let Some(form) = state.compose.take() {
        state.mode = form.back;
    }
    nothing()
}

/// Esc: closes a question or the proposals, leaves the form, or asks first when something would be lost.
pub fn escape(state: &mut State) -> Outcome {
    let Some(form) = state.compose.as_mut() else {
        return nothing();
    };
    if form.ask.take().is_some() || form.is_sending() {
        return nothing();
    }
    if !form.suggestions.is_empty() {
        form.suggestions.clear();
        return nothing();
    }
    // A failed answer lives on in the outbox and a failed send may have left a draft on the
    // server; a new mail without either would be gone with this Esc.
    let kept_elsewhere = match &form.phase {
        Phase::NotSent { draft_folder, .. } => form.reply_to.is_some() || draft_folder.is_some(),
        _ => false,
    };
    let failed = matches!(form.phase, Phase::NotSent { .. });
    if (form.dirty || failed) && !form.is_sent() && !kept_elsewhere {
        form.ask = Some(Ask {
            can_keep: true,
            focus: DraftFocus::Keep,
        });
        return nothing();
    }
    close(state)
}

fn ask_choices(ask: Ask) -> Vec<DraftFocus> {
    ask.can_keep
        .then_some(DraftFocus::Keep)
        .into_iter()
        .chain([DraftFocus::Discard, DraftFocus::Cancel])
        .collect()
}

/// A key of every page while the question about the draft is open.
pub fn ask_key(state: &mut State, key: PageKey, ctx: &Ctx) -> Outcome {
    match key {
        PageKey::Side { right, .. } => switch_ask_focus(state, right),
        PageKey::NextStop { back } => switch_ask_focus(state, !back),
        PageKey::Enter => enter_ask(state, ctx),
        PageKey::Escape => escape(state),
        _ => nothing(),
    }
}

/// The next button of the question, or the one before it, round the end.
fn switch_ask_focus(state: &mut State, forwards: bool) -> Outcome {
    if let Some(ask) = state.compose.as_mut().and_then(|form| form.ask.as_mut()) {
        let choices = ask_choices(*ask);
        let at = choices
            .iter()
            .position(|choice| *choice == ask.focus)
            .unwrap_or_default();
        let step = if forwards { 1 } else { choices.len() - 1 };
        ask.focus = choices
            .get((at + step) % choices.len())
            .copied()
            .unwrap_or(DraftFocus::Cancel);
    }
    nothing()
}

/// Enter in the question: the button that has the focus.
fn enter_ask(state: &mut State, ctx: &Ctx) -> Outcome {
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
    if field == Field::To {
        form.to.push(Recipient {
            name: (!hint.name.trim().is_empty()).then(|| hint.name.trim().to_owned()),
            address: hint.address,
        });
        form.to_input.clear();
    } else {
        let picked = with_picked(field_text(form, field), &hint.name, &hint.address);
        *field_mut(form, field) = picked;
    }
    form.suggestions.clear();
    form.suggestion_chosen = 0;
    touch(form);
}

/// Backspace in an empty "An" input takes the last chip back into the input.
fn backspace_in_empty_to(form: &mut Compose, field: Field, value: &str) -> bool {
    let removes =
        field == Field::To && value.is_empty() && form.to_input.is_empty() && !form.to.is_empty();
    if removes {
        form.to.pop();
    }
    removes
}

fn typed(form: &mut Compose, field: Field, value: String, ctx: &Ctx) -> Outcome {
    if backspace_in_empty_to(form, field, &value) {
        touch(form);
        form.suggestions.clear();
        return nothing();
    }
    let text = if field == Field::To {
        let (chips, rest) = split_complete(&value);
        form.to.extend(chips);
        rest
    } else {
        value
    };
    let wanted = fragment(&text).to_owned();
    *field_mut(form, field) = text;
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
                    progress.unbounded_send(Message::Compose(ComposeMessage::SendProgress {
                        done,
                        total,
                    }));
            });
            let _ignored = sender.unbounded_send(finished);
        });
        receiver
    });
    Task::run(started.flatten(), |message| message)
}

pub(in crate::compose) fn send(state: &mut State, ctx: &Ctx) -> Outcome {
    let Some(form) = state
        .compose
        .as_mut()
        .filter(|form| form.is_open_for_edits())
    else {
        return nothing();
    };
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
            let answered = form.reply_to.clone();
            form.suggestions.clear();
            form.phase = Phase::Sent {
                at,
                folder: sent_folder,
            };
            form.dirty = false;
            if let Some(mail) = answered {
                super::outbox::forget(state, &mail);
            }
        }
        SendResult::NotSent { failure, draft } => {
            let account = form.account.clone();
            if let Some(error) = source_error_of(&failure) {
                let after = state.account_state(&account).after(&error, ctx.now);
                state.account_states.insert(account, after);
            }
            if let Some(form_again) = state.compose.as_mut() {
                // The same old reference on an edited form is the older save: it stays
                // referenced so the next save replaces it, but it does not hold this text.
                let holds_current_text =
                    draft.is_some() && (draft != form_again.draft || !form_again.dirty);
                if holds_current_text {
                    form_again.draft_at = Some(ctx.now);
                }
                form_again.draft = draft.clone();
                form_again.phase = Phase::NotSent {
                    failure,
                    draft_folder: draft.filter(|_| holds_current_text).map(|kept| kept.folder),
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
                revision: form.revision,
                form_id: form.form_id,
            },
        )),
        Err(_) => nothing(),
    }
}

fn draft_saved(
    state: &mut State,
    result: Result<ncrs_mail::DraftRef, SourceError>,
    then_close: bool,
    (revision, form_id): (u64, u64),
    ctx: &Ctx,
) -> Outcome {
    let Some(form) = state
        .compose
        .as_mut()
        .filter(|form| form.form_id == form_id)
    else {
        return nothing();
    };
    match result {
        Ok(draft) => {
            form.draft_saved_in = Some(draft.folder.clone());
            form.draft = Some(draft);
            form.draft_at = Some(ctx.now);
            if form.revision == revision {
                form.dirty = false;
                if then_close {
                    return close(state);
                }
            }
        }
        Err(error) => {
            let account = form.account.clone();
            note_error(state, Some(&account), error, ctx);
        }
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

fn choose_account(state: &mut State, account: String) {
    let works = state.account_state(&account).is_ready();
    if let Some(form) = state
        .compose
        .as_mut()
        .filter(|form| works || form.account == account)
    {
        form.account = account;
        form.from_open = false;
        touch(form);
    }
}

fn attach_files(form: &mut Compose, paths: &[PathBuf]) {
    let known = form.attachments.len();
    for path in paths {
        add_file(form, path);
    }
    for file in form.attachments.iter_mut().skip(known) {
        file.by_f5 = true;
    }
}

fn edited(form: &mut Compose, action: iced::widget::text_editor::Action) {
    let edits = action.is_edit();
    form.suggestions.clear();
    form.editor.0.perform(action);
    if edits {
        touch(form);
    }
}

/// Enter in a field takes the chosen proposal, then a whole address, and else goes on.
fn submitted(form: &mut Compose, field: Field) -> Outcome {
    if field == form.suggest_field && !form.suggestions.is_empty() {
        pick(form, form.suggestion_chosen);
        return nothing();
    }
    if field == Field::To {
        if let Some(chip) = whole_recipient(&form.to_input) {
            form.to.push(chip);
            form.to_input.clear();
            form.suggestions.clear();
            touch(form);
            return nothing();
        }
    }
    quiet(operation::focus_next())
}

fn step_suggestion(form: &mut Compose, step: isize) {
    let last = form.suggestions.len().saturating_sub(1);
    form.suggestion_chosen = form.suggestion_chosen.saturating_add_signed(step).min(last);
}

fn suggested(form: &mut Compose, prefix: &str, hints: Vec<AddressHint>) {
    if fragment(field_text(form, form.suggest_field)) == prefix {
        let typed_in_full = hints
            .iter()
            .any(|hint| hint.address.eq_ignore_ascii_case(prefix));
        form.suggestions = if typed_in_full { Vec::new() } else { hints };
        form.suggestion_chosen = 0;
    }
}

fn filed_in(form: &mut Compose, places: Vec<(PathBuf, String)>) {
    for (path, folder) in places {
        for file in form.attachments.iter_mut().filter(|file| file.path == path) {
            file.filed_in = Some(folder.clone());
        }
    }
}

pub fn update(state: &mut State, message: ComposeMessage, ctx: &Ctx) -> Outcome {
    let Some(form) = state.compose.as_mut() else {
        return nothing();
    };
    let changes_the_mail = matches!(
        message,
        ComposeMessage::FromChosen(_)
            | ComposeMessage::Input(..)
            | ComposeMessage::Edited(_)
            | ComposeMessage::RemoveRecipient(_)
            | ComposeMessage::RemoveAttachment(_)
            | ComposeMessage::AttachFiles(_)
            | ComposeMessage::Submitted(_)
            | ComposeMessage::SuggestionPicked(_)
            | ComposeMessage::AttachmentPicked(_)
    );
    if changes_the_mail && !form.is_open_for_edits() {
        return nothing();
    }
    match message {
        ComposeMessage::Noop => {}
        ComposeMessage::FocusStart => {
            let target = if form.is_reply() { ID_TEXT } else { ID_TO };
            return quiet(operation::focus(Id::new(target)));
        }
        ComposeMessage::FromChosen(account) => choose_account(state, account),
        ComposeMessage::Input(field, value) => return typed(form, field, value, ctx),
        ComposeMessage::Edited(action) => edited(form, action),
        ComposeMessage::Submitted(field) => return submitted(form, field),
        ComposeMessage::SuggestionUp => step_suggestion(form, -1),
        ComposeMessage::SuggestionDown => step_suggestion(form, 1),
        ComposeMessage::SuggestionPicked(index) => pick(form, index),
        ComposeMessage::Suggested { prefix, hints } => suggested(form, &prefix, hints),
        ComposeMessage::ToggleFrom => {
            form.from_open = form.is_open_for_edits() && !form.from_open;
        }
        ComposeMessage::RemoveRecipient(index) => {
            if index < form.to.len() {
                form.to.remove(index);
                touch(form);
            }
        }
        ComposeMessage::ToggleCc => form.show_cc = !form.show_cc,
        ComposeMessage::NextField => {
            return quiet(operation::is_focused(Id::new(ID_TEXT)).map(|in_text| {
                Message::Compose(if in_text {
                    ComposeMessage::LeaveForm
                } else {
                    ComposeMessage::FocusNext
                })
            }));
        }
        ComposeMessage::FocusNext => return quiet(operation::focus_next()),
        ComposeMessage::LeaveForm => return ask(Action::LeaveForm),
        ComposeMessage::AddAttachment => return ask(Action::PickAttachment),
        ComposeMessage::AttachmentPicked(picked) => {
            if let Some(path) = picked {
                add_file(form, &path);
            }
        }
        ComposeMessage::AttachFiles(paths) => attach_files(form, &paths),
        ComposeMessage::FiledIn(places) => filed_in(form, places),
        ComposeMessage::RemoveAttachment(index) => {
            if index < form.attachments.len() {
                form.attachments.remove(index);
                touch(form);
            }
        }
        ComposeMessage::Send => return send(state, ctx),
        ComposeMessage::SendProgress { done, total } => {
            if form.is_sending() {
                form.phase = Phase::Sending {
                    done: done.min(total),
                    total: total.max(1),
                };
            }
        }
        ComposeMessage::SendFinished(result) => return finished(state, result, ctx),
        ComposeMessage::SaveDraft => return draft(state, ctx, false),
        ComposeMessage::DraftSaved {
            result,
            then_close,
            revision,
            form_id,
        } => return draft_saved(state, result, then_close, (revision, form_id), ctx),
        ComposeMessage::AskDiscard => {
            if !form.is_sending() {
                form.ask = Some(Ask {
                    can_keep: false,
                    focus: DraftFocus::Cancel,
                });
            }
        }
        ComposeMessage::Keep => return draft(state, ctx, true),
        ComposeMessage::Discard => return discard(state),
        ComposeMessage::AskCancel => form.ask = None,
        ComposeMessage::OpenSent => return open_sent(state, ctx),
        ComposeMessage::OpenAccounts => {
            let account = Some(form.account.clone());
            return ask(Action::OpenAccounts { account });
        }
    }
    nothing()
}

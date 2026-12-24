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
    let mut choices = Vec::new();
    if ask.can_keep {
        choices.push(DraftFocus::Keep);
    }
    choices.push(DraftFocus::Discard);
    choices.push(DraftFocus::Cancel);
    choices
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
                    progress.unbounded_send(wrap(ComposeMessage::SendProgress { done, total }));
            });
            let _ignored = sender.unbounded_send(finished);
        });
        receiver
    });
    Task::run(started.flatten(), |message| message)
}

pub(in crate::compose) fn send(state: &mut State, ctx: &Ctx) -> Outcome {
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
    if state.compose.as_ref().map(|form| form.form_id) != Some(form_id) {
        return nothing();
    }
    let account = state.compose.as_ref().map(|form| form.account.clone());
    match result {
        Ok(draft) => {
            let unchanged = state
                .compose
                .as_mut()
                .map(|form| {
                    form.draft_saved_in = Some(draft.folder.clone());
                    form.draft = Some(draft);
                    form.draft_at = Some(ctx.now);
                    let unchanged = form.revision == revision;
                    if unchanged {
                        form.dirty = false;
                    }
                    unchanged
                })
                .unwrap_or(false);
            if then_close && unchanged {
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
            form.from_open = false;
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
    if let Some(form) = state
        .compose
        .as_mut()
        .filter(|form| form.is_open_for_edits())
    {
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
    let chipped = !picking
        && field == Field::To
        && state.compose.as_mut().is_some_and(|form| {
            let chip = whole_recipient(&form.to_input);
            let made = chip.is_some();
            form.to.extend(chip);
            if made {
                form.to_input.clear();
                form.suggestions.clear();
                touch(form);
            }
            made
        });
    if picking || chipped {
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

fn suggested(state: &mut State, prefix: &str, hints: Vec<AddressHint>) -> Outcome {
    if let Some(form) = state.compose.as_mut() {
        if fragment(field_text(form, form.suggest_field)) == prefix {
            let typed_in_full = hints
                .iter()
                .any(|hint| hint.address.eq_ignore_ascii_case(prefix));
            form.suggestions = if typed_in_full { Vec::new() } else { hints };
            form.suggestion_chosen = 0;
        }
    }
    nothing()
}

fn filed_in(state: &mut State, places: Vec<(PathBuf, String)>) -> Outcome {
    if let Some(form) = state.compose.as_mut() {
        for (path, folder) in places {
            for file in form.attachments.iter_mut().filter(|file| file.path == path) {
                file.filed_in = Some(folder.clone());
            }
        }
    }
    nothing()
}

fn remove_attachment(state: &mut State, index: usize) -> Outcome {
    if let Some(form) = state.compose.as_mut() {
        if form.is_open_for_edits() && index < form.attachments.len() {
            form.attachments.remove(index);
            touch(form);
        }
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
            Some(form) if form.is_open_for_edits() => typed(form, field, value, ctx),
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
        ComposeMessage::Suggested { prefix, hints } => suggested(state, &prefix, hints),
        ComposeMessage::ToggleFrom => {
            if let Some(form) = state.compose.as_mut() {
                form.from_open = form.is_open_for_edits() && !form.from_open;
            }
            nothing()
        }
        ComposeMessage::RemoveRecipient(index) => {
            if let Some(form) = state
                .compose
                .as_mut()
                .filter(|form| form.is_open_for_edits())
            {
                if index < form.to.len() {
                    form.to.remove(index);
                    touch(form);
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
        ComposeMessage::NextField => {
            quiet(operation::is_focused(Id::new(ID_TEXT)).map(|in_text| {
                Message::Compose(if in_text {
                    ComposeMessage::LeaveForm
                } else {
                    ComposeMessage::FocusNext
                })
            }))
        }
        ComposeMessage::FocusNext => quiet(operation::focus_next()),
        ComposeMessage::LeaveForm => ask_app(Action::LeaveForm),
        ComposeMessage::AddAttachment => ask_app(Action::PickAttachment),
        ComposeMessage::AttachmentPicked(picked) => {
            if let (Some(form), Some(path)) = (state.compose.as_mut(), picked) {
                add_file(form, &path);
            }
            nothing()
        }
        ComposeMessage::AttachFiles(paths) => attach_files(state, &paths),
        ComposeMessage::FiledIn(places) => filed_in(state, places),
        ComposeMessage::RemoveAttachment(index) => remove_attachment(state, index),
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
        ComposeMessage::DraftSaved {
            result,
            then_close,
            revision,
            form_id,
        } => draft_saved(state, result, then_close, (revision, form_id), ctx),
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
        ComposeMessage::Discard => discard(state),
        ComposeMessage::AskCancel => {
            if let Some(form) = state.compose.as_mut() {
                form.ask = None;
            }
            nothing()
        }
        ComposeMessage::OpenSent => open_sent(state, ctx),
        ComposeMessage::OpenAccounts => {
            let account = state.compose.as_ref().map(|form| form.account.clone());
            ask_app(Action::OpenAccounts { account })
        }
    }
}

//! An answer that did not go out: it stays with its text, and the mail it answers shows a box
//! that sends it again or opens the draft.

use iced::Task;
use ncrs_i18n::{Language, Msg};
use ncrs_ui_kit::format::clock_minutes;

use super::state::{Compose, Phase, SendFailureKind};
use super::texts::{draft_place, failure_reason, recipient_label};
use super::update::send;
use crate::ctx::Ctx;
use crate::message::Message;
use crate::source::MailRef;
use crate::state::{Mode, State};
use crate::texts::fill;
use crate::update::Outcome;

/// A failed answer and the form it came from.
#[derive(Debug, Clone)]
pub struct Outbox {
    pub reply_to: MailRef,
    pub form: Compose,
}

/// What the box on the answered mail says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboxWords {
    pub headline: String,
    pub reply_line: String,
    /// The account has to be opened in the settings to send again.
    pub needs_account: bool,
    /// The account answers; when it does not, the strip over the mail list already offers Accounts.
    pub account_ready: bool,
}

/// Puts a failed answer in the outbox; an older one for the same mail is replaced.
pub(in crate::compose) fn keep(state: &mut State, form: Compose) {
    let Some(reply_to) = form.reply_to.clone() else {
        return;
    };
    state.outbox.retain(|entry| entry.reply_to != reply_to);
    state.outbox.push(Outbox { reply_to, form });
}

/// The answer to this mail went out, or was thrown away.
pub(in crate::compose) fn forget(state: &mut State, mail: &MailRef) {
    state.outbox.retain(|entry| entry.reply_to != *mail);
}

fn entry_of_current(state: &State) -> Option<&Outbox> {
    let current = state.current()?;
    state
        .outbox
        .iter()
        .find(|entry| entry.reply_to.id == current.id && entry.reply_to.account == current.account)
}

/// The words of the box for the mail under the cursor, when its answer did not go out.
pub fn outbox_words(state: &State, lang: Language) -> Option<OutboxWords> {
    let entry = entry_of_current(state)?;
    let Phase::NotSent {
        failure,
        draft_folder,
    } = &entry.form.phase
    else {
        return None;
    };
    let path = draft_place(state, &entry.form, draft_folder.as_deref(), lang);
    let time = entry
        .form
        .draft_at
        .map(|at| clock_minutes(Some(at)))
        .unwrap_or_default();
    Some(OutboxWords {
        headline: fill(
            lang,
            Msg::MailViewOutboxKept,
            &[
                (
                    "{reason}",
                    &failure_reason(failure, entry.form.attachments_size(), lang),
                ),
                ("{path}", &path),
            ],
        ),
        reply_line: fill(
            lang,
            Msg::MailViewOutboxReplyLine,
            &[
                ("{name}", &recipient_label(&entry.form, lang)),
                ("{time}", &time),
            ],
        ),
        needs_account: SendFailureKind::needs_account(failure),
        account_ready: state.account_state(&entry.form.account).is_ready(),
    })
}

fn take_for_current(state: &mut State) -> Option<Compose> {
    let current = state.current()?;
    let place = state.outbox.iter().position(|entry| {
        entry.reply_to.id == current.id && entry.reply_to.account == current.account
    })?;
    Some(state.outbox.remove(place).form)
}

fn open_again(state: &mut State, mut form: Compose) {
    form.back = Mode::List;
    form.phase = Phase::Editing;
    state.compose = Some(form);
    state.mode = Mode::Compose;
    state.failure = None;
}

/// "Entwurf öffnen": the form with the text of the answer that did not go out.
pub fn open_draft(state: &mut State) -> Outcome {
    if state.compose.is_some() {
        return (Task::none(), Vec::new());
    }
    let Some(form) = take_for_current(state) else {
        return (Task::none(), Vec::new());
    };
    open_again(state, form);
    (
        Task::done(Message::Compose(super::message::Message::FocusStart)),
        Vec::new(),
    )
}

/// "Erneut senden": the answer goes out again, with the form open to show how it goes.
pub fn resend(state: &mut State, ctx: &Ctx) -> Outcome {
    if state.compose.is_some() {
        return (Task::none(), Vec::new());
    }
    let Some(form) = take_for_current(state) else {
        return (Task::none(), Vec::new());
    };
    open_again(state, form);
    send(state, ctx)
}

/// The mails whose answer did not go out, with the draft folder the answer lies in.
pub fn unsent_drafts(state: &State) -> Vec<(ncrs_index::DocumentId, String)> {
    state
        .outbox
        .iter()
        .filter_map(|entry| match &entry.form.phase {
            Phase::NotSent {
                draft_folder: Some(folder),
                ..
            } => Some((entry.reply_to.id, folder.clone())),
            _ => None,
        })
        .collect()
}

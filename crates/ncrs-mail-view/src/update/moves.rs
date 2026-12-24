//! Delete, move and undo of the marked mails.

use std::collections::HashSet;

use ncrs_i18n::Msg;
use ncrs_index::DocumentId;
use ncrs_ui_kit::kit::Tone;
use ncrs_ui_kit::page::question::Question;

use super::attachments::resolve_conflict;
use super::jobs::{job_task, Job};
use super::{nothing, offline_failure, quiet, show_chosen_mail, Outcome};
use crate::ctx::Ctx;
use crate::message::Done;
use crate::source::{MailItem, MailRef, SourceError};
use crate::state::{ConfirmPurpose, DeleteAsk, Failure, MovePicker, PickerPurpose, State, Undo};

/// The mail is on the server and its account answers: it can be deleted or moved.
pub(in crate::update) fn can_act_on(state: &State, item: &MailItem) -> bool {
    item.gone_since.is_none() && state.account_state(&item.account).is_ready()
}

/// Why nothing happens to a mail that cannot be acted on.
pub(in crate::update) fn refusal(state: &State, item: &MailItem) -> Failure {
    if item.gone_since.is_some() {
        return Failure::Source(SourceError::NotFound);
    }
    offline_failure(state, &item.account).unwrap_or(Failure::Source(SourceError::NotFound))
}

/// How many of `mails` the filter of the list hides right now.
pub(in crate::update) fn hidden_by_filter(state: &State, mails: &[&MailItem]) -> usize {
    let listed: HashSet<DocumentId> = state.stops.iter().map(|stop| stop.key).collect();
    let hidden = mails.iter().filter(|item| !listed.contains(&item.id));
    hidden.count()
}

pub(in crate::update) fn ask_delete(state: &mut State, mails: &[MailItem]) -> Outcome {
    let actionable: Vec<&MailItem> = mails
        .iter()
        .filter(|item| can_act_on(state, item))
        .collect();
    let Some(first) = actionable.first() else {
        state.failure = mails.first().map(|item| refusal(state, item));
        return nothing();
    };
    let question = DeleteAsk {
        mails: actionable.iter().map(|item| item.reference()).collect(),
        hidden: hidden_by_filter(state, &actionable),
        subject: first.subject.clone(),
        account_label: first.account_label.clone(),
        question: Question::new(Tone::Danger),
        purpose: ConfirmPurpose::Delete,
    };
    state.failure = None;
    state.confirm = Some(question);
    nothing()
}

pub(in crate::update) fn ask_move(state: &mut State, mails: &[MailItem]) -> Outcome {
    let Some(first) = mails.iter().find(|item| can_act_on(state, item)) else {
        state.failure = mails.first().map(|item| refusal(state, item));
        return nothing();
    };
    let movable: Vec<MailRef> = mails
        .iter()
        .filter(|item| item.account == first.account && can_act_on(state, item))
        .map(MailItem::reference)
        .collect();
    let folders: Vec<(String, String)> = state
        .mailboxes
        .iter()
        .filter(|mailbox| mailbox.account == first.account && mailbox.folder != first.folder)
        .map(|mailbox| (mailbox.folder.clone(), mailbox.folder_label.clone()))
        .collect();
    if folders.is_empty() {
        return nothing();
    }
    let picker = MovePicker {
        purpose: PickerPurpose::Move(movable),
        folders,
        cursor: 0,
    };
    state.failure = None;
    state.move_picker = Some(picker);
    nothing()
}

pub(in crate::update) fn accept_delete(state: &mut State, ctx: &Ctx) -> Outcome {
    match state.confirm.take() {
        Some(DeleteAsk {
            purpose: ConfirmPurpose::SaveAttachments(save),
            mails,
            ..
        }) => super::attachments::save_confirmed(state, mails, save),
        Some(ask) => {
            state.undo = Some(Undo {
                what: Done::Deleted,
                mails: Vec::new(),
                now_in: None,
            });
            quiet(job_task(ctx, Job::DeleteMany(ask.mails)))
        }
        None => nothing(),
    }
}

/// The key that takes back a delete or move, as the notice names it.
pub(in crate::update) fn undo_key() -> &'static str {
    if cfg!(target_os = "macos") {
        "\u{2318}Z"
    } else {
        "Ctrl+Z"
    }
}

/// ⌘Z: every mail of the last delete or move goes back to the folder it came from.
pub(in crate::update) fn undo(state: &mut State, ctx: &Ctx) -> Outcome {
    let Some(last) = state.undo.take() else {
        return nothing();
    };
    quiet(job_task(ctx, Job::RestoreMany(last.mails, last.now_in)))
}

/// A delete or move went through: the mail is part of what ⌘Z takes back, and the notice says so.
pub(in crate::update) fn remember_undo(state: &mut State, mail: &MailRef, what: Done, ctx: &Ctx) {
    let Some(last) = state.undo.as_mut().filter(|last| last.what == what) else {
        return;
    };
    last.mails.push(mail.clone());
    let count = last.mails.len().to_string();
    let found_subject = state
        .items
        .iter()
        .find(|item| item.id == mail.id)
        .map(|item| item.subject.as_str());
    let notice = match (&last.now_in, found_subject) {
        (None, Some(subject)) if last.mails.len() == 1 => crate::texts::fill(
            ctx.lang,
            Msg::MailViewNoticeDeletedOne,
            &[("{subject}", subject), ("{key}", undo_key())],
        ),
        (None, _) => crate::texts::fill(
            ctx.lang,
            Msg::MailViewNoticeDeleted,
            &[("{count}", &count), ("{key}", undo_key())],
        ),
        (Some(folder), _) => {
            let label = crate::texts::folder_label(&state.mailboxes, &mail.account, folder);
            crate::texts::fill(
                ctx.lang,
                Msg::MailViewNoticeMoved,
                &[
                    ("{count}", &count),
                    ("{folder}", label),
                    ("{key}", undo_key()),
                ],
            )
        }
    };
    state.notice = Some(notice);
}

/// The mails go to `folder`; the undo notice knows where they went.
pub(in crate::update) fn move_mails(
    state: &mut State,
    mails: Vec<MailRef>,
    folder: String,
    ctx: &Ctx,
) -> Outcome {
    state.undo = Some(Undo {
        what: Done::Moved,
        mails: Vec::new(),
        now_in: Some(folder.clone()),
    });
    quiet(job_task(ctx, Job::MoveMany(mails, folder)))
}

/// An entry of the menu over the list was chosen; what it means depends on what the menu asked.
pub(in crate::update) fn pick_folder(state: &mut State, key: String, ctx: &Ctx) -> Outcome {
    let Some(picker) = state.move_picker.take() else {
        return nothing();
    };
    match picker.purpose {
        PickerPurpose::Move(mails) => move_mails(state, mails, key, ctx),
        PickerPurpose::SaveConflict(conflict) => resolve_conflict(state, conflict, &key),
        PickerPurpose::WhichMail(mails) => show_chosen_mail(state, mails, &key, ctx),
    }
}

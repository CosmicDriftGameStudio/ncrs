//! "Ziel wählen…": the targets of the filing as a tree, one is chosen for the attachments of
//! the mails, and the mails may go to a folder afterwards.

use std::path::PathBuf;

use ncrs_i18n::Msg;
use ncrs_ui_kit::format::shown_path;

use super::{ask_move, note_error, nothing, FilingAsk, Outcome};
use crate::action::Action;
use crate::ctx::{Ctx, FilingTarget};
use crate::message::{Message, TargetPickMessage};
use crate::source::{MailRef, SourceError};
use crate::state::State;
use crate::texts::{fill, path_text};

/// The question over the list: where do the attachments of these mails go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetPick {
    pub mails: Vec<MailRef>,
    /// Subject of the first mail.
    pub subject: String,
    /// In the order the tree shows them.
    pub targets: Vec<FilingTarget>,
    pub cursor: usize,
    /// The mails go to `folders[folder_cursor]` after the files are filed.
    pub move_after: bool,
    /// `(folder, label)` of the account of the mails.
    pub folders: Vec<(String, String)>,
    pub folder_cursor: usize,
}

impl TargetPick {
    pub fn current(&self) -> Option<&FilingTarget> {
        self.targets.get(self.cursor)
    }

    /// The target brings its own folder for the mail: the check and the folder follow it.
    fn follow_target(&mut self) {
        let at = self
            .current()
            .and_then(|target| target.mail_folder.clone())
            .and_then(|wanted| {
                self.folders
                    .iter()
                    .position(|(folder, _)| *folder == wanted)
            });
        match at {
            Some(index) => {
                self.folder_cursor = index;
                self.move_after = true;
            }
            None => self.move_after = false,
        }
    }
}

/// Opens the question for the mails of a "Einsortieren…" question; without targets the folders of
/// the account are offered instead.
pub fn open(state: &mut State, ask: FilingAsk, ctx: &Ctx) -> Outcome {
    let Some(first) = ask.mails.first().cloned() else {
        return nothing();
    };
    if ctx.filing_targets.is_empty() {
        return ask_move(state);
    }
    let mut targets = ctx.filing_targets.clone();
    targets.sort_by_key(|target| shown_path(&target.path, &ctx.home));
    let folders = state
        .mailboxes
        .iter()
        .filter(|mailbox| mailbox.account == first.account)
        .map(|mailbox| {
            (
                mailbox.folder.clone(),
                path_text(&mailbox.account_label, &mailbox.folder_label),
            )
        })
        .collect();
    let mut pick = TargetPick {
        mails: ask.mails,
        subject: ask.subject,
        targets,
        cursor: 0,
        move_after: false,
        folders,
        folder_cursor: 0,
    };
    pick.follow_target();
    state.target_pick = Some(pick);
    nothing()
}

pub fn update(state: &mut State, message: TargetPickMessage) -> Outcome {
    if let Some(pick) = state.target_pick.as_mut() {
        match message {
            TargetPickMessage::Cursor(index) => {
                pick.cursor = index.min(pick.targets.len().saturating_sub(1));
                pick.follow_target();
            }
            TargetPickMessage::Folder(index) => {
                pick.folder_cursor = index.min(pick.folders.len().saturating_sub(1));
                pick.move_after = !pick.folders.is_empty();
            }
            TargetPickMessage::ToggleMove => {
                pick.move_after = !pick.move_after && !pick.folders.is_empty();
            }
        }
    }
    nothing()
}

/// The arrows and Enter of the open question.
pub fn key(state: &mut State, message: &Message) -> Outcome {
    let Some(pick) = state.target_pick.as_mut() else {
        return nothing();
    };
    match message {
        Message::MenuUp | Message::MenuDown => {
            let delta = if matches!(message, Message::MenuUp) {
                -1
            } else {
                1
            };
            let last = pick.targets.len().saturating_sub(1);
            pick.cursor = pick.cursor.saturating_add_signed(delta).min(last);
            pick.follow_target();
            nothing()
        }
        Message::MenuEnter => confirm(state),
        _ => nothing(),
    }
}

/// "Ablegen": every mail asks the app to file its attachments into the target.
pub fn confirm(state: &mut State) -> Outcome {
    let Some(pick) = state.target_pick.take() else {
        return nothing();
    };
    let Some(target) = pick.current().map(|chosen| chosen.id.clone()) else {
        return nothing();
    };
    let move_after = pick
        .move_after
        .then(|| {
            pick.folders
                .get(pick.folder_cursor)
                .map(|(folder, _)| folder.clone())
        })
        .flatten();
    let actions = pick
        .mails
        .into_iter()
        .map(|mail| Action::FileMailTo {
            mail,
            target: target.clone(),
            move_after: move_after.clone(),
        })
        .collect();
    (iced::Task::none(), actions)
}

/// The app filed the attachments of a mail: the status bar says what lies where now.
pub fn filed(
    state: &mut State,
    mail: &MailRef,
    result: Result<Vec<PathBuf>, SourceError>,
    ctx: &Ctx,
) -> Outcome {
    match result {
        Ok(placed) => {
            state.notice = placed_text(&placed, ctx);
        }
        Err(error) => note_error(state, Some(&mail.account), error, ctx),
    }
    nothing()
}

/// `PDF → ~/Documents/Rechnungen/2026`, or the count when there are several files.
fn placed_text(placed: &[PathBuf], ctx: &Ctx) -> Option<String> {
    let first = placed.first()?;
    let folder = first.parent().map(|dir| shown_path(dir, &ctx.home))?;
    Some(if placed.len() > 1 {
        fill(
            ctx.lang,
            Msg::MailViewNoticeFiledMany,
            &[("{count}", &placed.len().to_string()), ("{path}", &folder)],
        )
    } else {
        let kind = first
            .extension()
            .map(|extension| extension.to_string_lossy().to_uppercase())
            .unwrap_or_default();
        fill(
            ctx.lang,
            Msg::MailViewNoticeFiledOne,
            &[("{kind}", &kind), ("{path}", &folder)],
        )
    })
}

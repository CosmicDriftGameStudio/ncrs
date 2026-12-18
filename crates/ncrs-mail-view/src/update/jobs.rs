//! The calls on the mail source and how they are run off the interface thread.

use std::sync::Arc;

use iced::Task;
use ncrs_index::DocumentId;

use crate::compose::Message as ComposeMessage;
use crate::ctx::Ctx;
use crate::message::{Done, Message};
use crate::source::{MailItem, MailRef, MailSource, SourceError};

/// One call on the mail source, run off the interface thread.
#[derive(Debug, Clone)]
pub enum Job {
    Boxes,
    /// How many mails the filing moved by itself since this time.
    FiledToday(std::time::SystemTime),
    List {
        generation: u64,
        /// `(account, folder)` of every folder the list shows.
        folders: Vec<(String, String)>,
    },
    Body(DocumentId),
    Delete(MailRef),
    Move(MailRef, String),
    /// Puts a mail back; the second is where it lies now, `None` for the trash.
    Restore(MailRef, Option<String>),
    Seen(MailRef),
    /// `Delete` for several mails over one connection per account.
    DeleteMany(Vec<MailRef>),
    /// `Move` for several mails over one connection per account.
    MoveMany(Vec<MailRef>, String),
    /// `Restore` for several mails over one connection per account.
    RestoreMany(Vec<MailRef>, Option<String>),
    /// The folders below each target, for the tree of "Ziel wählen…".
    TargetFolders(Vec<(ncrs_index::TargetId, std::path::PathBuf)>),
    /// Proposals for the address typed in the form.
    Suggest(String),
    /// The rules of the filing that would move these mails.
    Filing {
        round: u64,
        mails: Vec<MailRef>,
        facts: crate::source::FilingFacts,
    },
    /// "Als Entwurf": the mail of the form goes to the drafts folder.
    Draft {
        outgoing: ncrs_mail::Outgoing,
        then_close: bool,
        revision: u64,
        form_id: u64,
    },
}

/// Runs a job and says what came of it. The tab runs it on a worker; a test runs it in place.
pub fn run_job(source: &dyn MailSource, job: Job) -> Message {
    match job {
        Job::Boxes => Message::BoxesLoaded(source.mailboxes()),
        Job::FiledToday(since) => Message::FiledToday(source.automatic_filed_since(since)),
        Job::List {
            generation,
            folders,
        } => Message::Listed {
            generation,
            result: list_folders(source, &folders),
        },
        Job::Body(id) => Message::BodyLoaded {
            id,
            result: source.read(id).map(Box::new),
        },
        Job::Delete(mail) => {
            let result = source.delete(&mail);
            Message::Finished {
                mail,
                what: Done::Deleted,
                result,
            }
        }
        Job::Move(mail, folder) => {
            let result = source.move_to(&mail, &folder);
            Message::Finished {
                mail,
                what: Done::Moved,
                result,
            }
        }
        Job::Restore(mail, now_in) => {
            let result = source.restore(&mail, now_in.as_deref());
            Message::Finished {
                mail,
                what: Done::Restored,
                result,
            }
        }
        Job::DeleteMany(mails) => {
            let results = source.delete_many(&mails);
            finished_many(mails, Done::Deleted, results)
        }
        Job::MoveMany(mails, folder) => {
            let results = source.move_many(&mails, &folder);
            finished_many(mails, Done::Moved, results)
        }
        Job::RestoreMany(mails, now_in) => {
            let results = source.restore_many(&mails, now_in.as_deref());
            finished_many(mails, Done::Restored, results)
        }
        Job::Seen(mail) => {
            let result = source.mark_seen(&mail);
            Message::Finished {
                mail,
                what: Done::Seen,
                result,
            }
        }
        Job::TargetFolders(targets) => Message::TargetFoldersListed(
            targets
                .into_iter()
                .map(|(id, folder)| {
                    let below = ncrs_fs::subfolders(&folder, TARGET_TREE_DEPTH);
                    (id, below)
                })
                .collect(),
        ),
        Job::Filing {
            round,
            mails,
            facts,
        } => Message::FilingSuggested {
            round,
            result: source.suggest_filing(&mails, &facts),
        },
        Job::Suggest(prefix) => {
            let hints = source.address_suggestions(&prefix).unwrap_or_default();
            Message::Compose(ComposeMessage::Suggested { prefix, hints })
        }
        Job::Draft {
            outgoing,
            then_close,
            revision,
            form_id,
        } => Message::Compose(ComposeMessage::DraftSaved {
            result: source.save_draft(&outgoing),
            then_close,
            revision,
            form_id,
        }),
    }
}

/// The mails of the folders together, the newest first. A folder that cannot be read is
/// left out as long as another one can.
pub(in crate::update) fn list_folders(
    source: &dyn MailSource,
    folders: &[(String, String)],
) -> Result<Vec<MailItem>, SourceError> {
    let mut items: Vec<MailItem> = Vec::new();
    let mut first_error: Option<SourceError> = None;
    let mut any_read = folders.is_empty();
    for (account, folder) in folders {
        match source.list(account, folder) {
            Ok(mut listed) => {
                any_read = true;
                items.append(&mut listed);
            }
            Err(error) => {
                first_error.get_or_insert(error);
            }
        }
    }
    match (any_read, first_error) {
        (false, Some(error)) => Err(error),
        _ => {
            items.sort_by_key(|mail| std::cmp::Reverse(mail.sent_at));
            Ok(items)
        }
    }
}

pub(in crate::update) fn failed_message(job: &Job, error: SourceError) -> Message {
    match job {
        Job::Boxes => Message::BoxesLoaded(Err(error)),
        Job::FiledToday(_) => Message::FiledToday(0),
        Job::List { generation, .. } => Message::Listed {
            generation: *generation,
            result: Err(error),
        },
        Job::Body(id) => Message::BodyLoaded {
            id: *id,
            result: Err(error),
        },
        Job::Delete(mail) => finished_with(mail, Done::Deleted, error),
        Job::Move(mail, _) => finished_with(mail, Done::Moved, error),
        Job::DeleteMany(mails) => failed_many(mails, Done::Deleted, error),
        Job::MoveMany(mails, _) => failed_many(mails, Done::Moved, error),
        Job::RestoreMany(mails, _) => failed_many(mails, Done::Restored, error),
        Job::Seen(mail) => finished_with(mail, Done::Seen, error),
        Job::Restore(mail, _) => finished_with(mail, Done::Restored, error),
        Job::TargetFolders(_) => Message::TargetFoldersListed(Vec::new()),
        Job::Filing { round, .. } => Message::FilingSuggested {
            round: *round,
            result: Err(error),
        },
        Job::Suggest(prefix) => Message::Compose(ComposeMessage::Suggested {
            prefix: prefix.clone(),
            hints: Vec::new(),
        }),
        Job::Draft {
            then_close,
            revision,
            form_id,
            ..
        } => Message::Compose(ComposeMessage::DraftSaved {
            result: Err(error),
            then_close: *then_close,
            revision: *revision,
            form_id: *form_id,
        }),
    }
}

/// The answers in the order of `mails`; a source that answered fewer leaves the rest interrupted.
fn finished_many(
    mails: Vec<MailRef>,
    what: Done,
    results: Vec<Result<(), SourceError>>,
) -> Message {
    let mut answers = results.into_iter();
    Message::FinishedMany {
        what,
        results: mails
            .into_iter()
            .map(|mail| {
                (
                    mail,
                    answers.next().unwrap_or(Err(SourceError::Interrupted)),
                )
            })
            .collect(),
    }
}

fn failed_many(mails: &[MailRef], what: Done, error: SourceError) -> Message {
    Message::FinishedMany {
        what,
        results: mails
            .iter()
            .map(|mail| (mail.clone(), Err(error.clone())))
            .collect(),
    }
}

pub(in crate::update) fn finished_with(mail: &MailRef, what: Done, error: SourceError) -> Message {
    Message::Finished {
        mail: mail.clone(),
        what,
        result: Err(error),
    }
}

/// How many levels below a target the choice of a folder shows.
const TARGET_TREE_DEPTH: usize = 2;

pub fn job_task(ctx: &Ctx, job: Job) -> Task<Message> {
    let source = Arc::clone(&ctx.source);
    let fallback = failed_message(&job, SourceError::Interrupted);
    Task::perform(
        async move { tokio::task::spawn_blocking(move || run_job(source.as_ref(), job)).await },
        move |joined| joined.unwrap_or_else(|_| fallback.clone()),
    )
}

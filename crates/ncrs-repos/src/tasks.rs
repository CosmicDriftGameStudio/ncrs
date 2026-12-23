//! The blocking work of the tab, started on the blocking pool.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use iced::Task;
use ncrs_git::RepoSummary;
use ncrs_i18n::{Language, Msg};

use crate::bulk::{self, BulkAction, Executed, Outcome};
use crate::message::{Done, Message};
use crate::scan::{self, ScanRequest};
use crate::summary::{self, Reading};

pub fn read(path: PathBuf, stop: Arc<AtomicBool>) -> Task<Message> {
    let cleanable = crate::cleanup_tasks::cleanable(path.clone(), Arc::clone(&stop));
    let summary = Task::perform(
        async move {
            let to_read = path.clone();
            let reading = tokio::task::spawn_blocking(move || summary::read(&to_read, &stop))
                .await
                .unwrap_or_else(|error| Reading::Unreadable(error.to_string()));
            (path, reading)
        },
        |(root, reading)| Message::Done(Done::SummaryRead(root, Box::new(reading))),
    );
    Task::batch([summary, cleanable])
}

pub fn scan(request: ScanRequest) -> Task<Message> {
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || scan::scan(&request))
                .await
                .unwrap_or_default()
        },
        |result| Message::Done(Done::Scanned(Box::new(result))),
    )
}

/// One repository of a run. `known` is what the list knows of it; without it the repository is
/// read first: it may not have been yet, or may be back.
fn run_one(
    action: BulkAction,
    path: &Path,
    known: Option<RepoSummary>,
    job: u64,
    lang: Language,
    stop: &Arc<AtomicBool>,
) -> Executed {
    let is_news = known.is_none();
    let reading = known.map_or_else(
        || summary::read(path, stop),
        |summary| Reading::Read(Box::new(summary)),
    );
    let last_line = match &reading {
        Reading::Read(before) => {
            let main = before.main_worktree.as_deref();
            let is_worktree = main.is_some_and(|folder| folder != path);
            let executed = bulk::execute(action, path, before, is_worktree, job, stop);
            let read_first = || is_news.then(|| reading.clone());
            return Executed {
                after: executed.after.or_else(read_first),
                ..executed
            };
        }
        Reading::Unreadable(why) => why.clone(),
        Reading::Gone => lang.text(Msg::ReposFolderGone).to_owned(),
    };
    Executed {
        outcome: Outcome::Failed { last_line },
        ran: Vec::new(),
        after: Some(reading),
    }
}

pub fn step(
    action: BulkAction,
    path: PathBuf,
    known: Option<RepoSummary>,
    job: u64,
    lang: Language,
    stop: Arc<AtomicBool>,
) -> Task<Message> {
    Task::perform(
        async move {
            let to_run = path.clone();
            let executed = tokio::task::spawn_blocking(move || {
                run_one(action, &to_run, known, job, lang, &stop)
            })
            .await
            .unwrap_or_else(|error| Executed {
                outcome: Outcome::Failed {
                    last_line: error.to_string(),
                },
                ran: Vec::new(),
                after: None,
            });
            (path, executed)
        },
        move |(root, executed)| Message::Done(Done::StepDone(job, root, Box::new(executed))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_repository_that_was_not_read_yet_is_read_before_it_runs() {
        let folder = tempfile::tempdir().unwrap();
        let run = |action, path: &Path| {
            let stop = Arc::new(AtomicBool::new(false));
            run_one(action, path, None, 0, Language::English, &stop)
        };
        let gone = run(BulkAction::Fetch, &folder.path().join("gone"));
        assert_eq!(gone.after, Some(Reading::Gone));
        let reason = Language::English.text(Msg::ReposFolderGone).to_owned();
        assert_eq!(gone.outcome, Outcome::Failed { last_line: reason });

        let init = std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(folder.path())
            .status();
        assert!(init.unwrap().success());
        for action in [BulkAction::Fetch, BulkAction::Push] {
            let after = run(action, folder.path()).after;
            assert!(matches!(after, Some(Reading::Read(_))), "{action:?}");
        }
    }
}

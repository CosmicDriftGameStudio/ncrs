//! What can be done with a commit of the list: which actions work, and what each starts.

use iced::widget::operation;
use iced::Task;
use ncrs_git::{ResetMode, EMPTY_TREE};
use ncrs_i18n::{Language, Msg};

use crate::actions::{Dialog, MenuAction, MenuTarget, Question, TagDraft};
use crate::ctx::Ctx;
use crate::handlers;
use crate::job::Job;
use crate::load;
use crate::message::Message;
use crate::state::{Area, DiffState, State, Subject};
use crate::update::{failed, quiet, reload_diff, Outcome};
use crate::view::TAG_ID;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommitAction {
    CopySha,
    Checkout,
    NewBranch,
    Tag,
    CherryPick,
    Revert,
    Reset(ResetMode),
    CompareWorking,
    CompareMarked,
}

/// Whether git may be written to right now.
fn writable(state: &State) -> bool {
    let actions = &state.actions;
    actions.unavailable.is_none() && actions.busy.is_none() && actions.merge.is_none()
}

/// Whether the entry works on the commit of `row`. Copying the SHA and
/// comparing only read, so they work in the sandbox too.
pub fn enabled(state: &State, row: usize, action: CommitAction) -> bool {
    let Some(commit) = state.commit_at(row) else {
        return false;
    };
    match action {
        CommitAction::CopySha | CommitAction::CompareWorking => true,
        CommitAction::CompareMarked => state
            .marked_commit
            .as_ref()
            .is_some_and(|marked| *marked != commit.id),
        CommitAction::CherryPick | CommitAction::Revert => writable(state) && !commit.is_merge,
        CommitAction::Checkout
        | CommitAction::NewBranch
        | CommitAction::Tag
        | CommitAction::Reset(_) => writable(state),
    }
}

/// The branch HEAD is on, or the word for a detached HEAD: never empty.
pub fn branch_label(state: &State, lang: Language) -> String {
    let name = handlers::current_branch(state);
    if name.is_empty() {
        lang.text(Msg::GitViewDetachedHead).to_owned()
    } else {
        name
    }
}

/// The row of the open commit menu, else the commit under the cursor of the list.
fn target_row(state: &State) -> Option<usize> {
    match &state.actions.menu {
        Some(MenuTarget::Commit(sha)) => state.row_of_commit(sha),
        Some(_) => None,
        None => (state.has_keys(Area::Commits) && !state.list_is_covered())
            .then(|| state.commit_place()),
    }
}

/// The key for "check out" or "new branch" in the commit list means the commit under the cursor.
pub fn of_shortcut(state: &State, action: MenuAction) -> Option<CommitAction> {
    let on_commit = state.actions.menu.is_none()
        && state.has_keys(Area::Commits)
        && !state.list_is_covered()
        && state.commit_under_cursor().is_some();
    match action {
        MenuAction::Checkout if on_commit => Some(CommitAction::Checkout),
        MenuAction::NewBranchFrom if on_commit => Some(CommitAction::NewBranch),
        _ => None,
    }
}

pub fn handle(state: &mut State, message: Message, ctx: &Ctx) -> Outcome {
    match message {
        Message::CommitAction(action) => act(state, action),
        Message::MarkCommit => {
            let id = state.commit_under_cursor().map(|commit| commit.id.clone());
            if id.is_some() {
                state.marked_commit = if state.marked_commit == id { None } else { id };
            }
            quiet(Task::none())
        }
        Message::TagNameChanged(name) => {
            if let Some(Dialog::Tag(draft)) = state.actions.dialog.as_mut() {
                draft.problem = name
                    .contains(char::is_whitespace)
                    .then(|| ctx.lang.text(Msg::GitViewNewBranchSpaces).to_owned());
                draft.name = name;
            }
            quiet(Task::none())
        }
        Message::CreateTag => {
            let Some(Dialog::Tag(draft)) = &state.actions.dialog else {
                return quiet(Task::none());
            };
            let name = draft.name.trim().to_owned();
            if name.is_empty() || draft.problem.is_some() {
                return quiet(Task::none());
            }
            let job = Job::CreateTag {
                name,
                sha: draft.sha.clone(),
            };
            handlers::start(state, job)
        }
        Message::ResetLossLoaded(sha, loss) => match *loss {
            Ok(lost) => {
                let branch = branch_label(state, ctx.lang);
                handlers::ask(
                    state,
                    Some(Question::ResetHard {
                        branch,
                        sha,
                        commits: lost.commits,
                        changed_files: lost.changed_files + lost.overwritten_untracked,
                    }),
                )
            }
            Err(error) => {
                let job = Job::Reset {
                    mode: ResetMode::Hard,
                    sha,
                };
                handlers::report(state, ctx, job, error);
                quiet(Task::none())
            }
        },
        Message::CompareLoaded(generation, subject, files) => {
            if !state.loads.diff.is_current(generation) {
                return quiet(Task::none());
            }
            match *files {
                Ok(differing) => {
                    state.files.start_over();
                    state.diff = Some(DiffState {
                        subject,
                        files: differing,
                        file: 0,
                        diff: None,
                        unified: false,
                        ignore_whitespace: false,
                        hunk: 0,
                        preview: None,
                    });
                    quiet(reload_diff(state))
                }
                Err(reason) => failed(state, ctx, &reason),
            }
        }
        _ => quiet(Task::none()),
    }
}

pub fn act(state: &mut State, action: CommitAction) -> Outcome {
    let Some(row) = target_row(state) else {
        return quiet(Task::none());
    };
    if !enabled(state, row, action) {
        return quiet(Task::none());
    }
    let Some(commit) = state.commit_at(row) else {
        return quiet(Task::none());
    };
    let (id, short) = (commit.id.clone(), commit.short.clone());
    state.close_menu();
    match action {
        CommitAction::CopySha => {
            state.copied_sha = Some(short);
            quiet(iced::clipboard::write(id))
        }
        CommitAction::Checkout => handlers::start(state, Job::CheckoutDetached(id)),
        CommitAction::NewBranch => handlers::begin_new_branch(state, id),
        CommitAction::Tag => {
            state.actions.dialog = Some(Dialog::Tag(TagDraft {
                name: String::new(),
                sha: id,
                problem: None,
            }));
            quiet(operation::focus(TAG_ID))
        }
        CommitAction::CherryPick => handlers::start(state, Job::CherryPick(id)),
        CommitAction::Revert => handlers::start(state, Job::Revert(id)),
        CommitAction::Reset(ResetMode::Hard) => {
            let Some(root) = state.root.clone() else {
                return quiet(Task::none());
            };
            quiet(load::reset_loss(root, id))
        }
        CommitAction::Reset(mode) => handlers::start(state, Job::Reset { mode, sha: id }),
        CommitAction::CompareWorking => quiet(load::compare_files(state, id, None)),
        CommitAction::CompareMarked => {
            let Some(marked) = state.marked_commit.clone() else {
                return quiet(Task::none());
            };
            quiet(load::compare_files(state, marked, Some(id)))
        }
    }
}

/// The two ends of a comparison as the header names them: short ids.
pub fn compare_ends(subject: &Subject) -> Option<(String, Option<String>)> {
    let short = |sha: &str| sha.chars().take(7).collect::<String>();
    match subject {
        Subject::Compare { from, to } => {
            let start = if from == EMPTY_TREE {
                "\u{2013}".to_owned()
            } else {
                short(from)
            };
            Some((start, to.as_deref().map(short)))
        }
        Subject::Working | Subject::Commit(_) | Subject::Stash(_) => None,
    }
}

//! The notice that says why a job did not work.

use ncrs_git::ActionError;
use ncrs_i18n::{fill_template, Language, Msg};

use crate::actions::Notice;
use crate::handlers::current_branch;
use crate::state::State;

pub fn notice_of(state: &State, error: ActionError) -> Notice {
    match error {
        ActionError::Rejected { behind } => Notice::PushRejected {
            branch: current_branch(state),
            behind,
        },
        ActionError::AuthFailed { remote, git_output } => Notice::AuthFailed {
            remote,
            output: git_output,
            details_open: false,
        },
        ActionError::NetworkFailed { git_output } => Notice::NetworkFailed {
            output: git_output,
            details_open: false,
        },
        ActionError::BranchNotMerged { branch } => Notice::BranchNotMerged { branch },
        ActionError::NothingToCommit => Notice::NothingToCommit,
        ActionError::NeedsPullStrategy { .. } | ActionError::NotFastForward { .. } => {
            Notice::NeedsPullStrategy
        }
        ActionError::LeaseRejected => Notice::LeaseRejected,
        ActionError::UnresolvedConflicts { count } => Notice::UnresolvedConflicts { count },
        ActionError::UndoNotSafe(_) => Notice::UndoNotSafe,
        ActionError::InvalidName { name } => Notice::InvalidName { name },
        ActionError::DiscardFolder { path } => Notice::DiscardFolder { path },
        ActionError::DiscardWouldLose { path } => Notice::DiscardWouldLose { path },
        ActionError::DiscardRolledBack { cause } => Notice::DiscardRolledBack {
            output: cause.to_string(),
            details_open: false,
        },
        ActionError::DiscardNotRestored {
            files,
            conflicts,
            kept_in,
            ..
        } => Notice::DiscardNotRestored {
            files,
            conflicts,
            kept_in: kept_in.map(|folder| folder.display().to_string()),
        },
        ActionError::SwitchRolledBack { cause } => Notice::SwitchRolledBack {
            output: cause.to_string(),
            details_open: false,
        },
        ActionError::StashKept { cause, stash } => Notice::StashKept {
            stash,
            output: cause.to_string(),
            details_open: false,
        },
        ActionError::Other { git_output } => Notice::Other {
            output: git_output,
            details_open: false,
        },
        ActionError::GitNotFound
        | ActionError::DisabledInSandbox
        | ActionError::Io(_)
        | ActionError::Read(_) => Notice::Other {
            output: error.to_string(),
            details_open: false,
        },
    }
}

/// The text of a discard that did not put everything back: one sentence for each
/// thing there is to say.
pub fn not_restored_text(
    lang: Language,
    files: &[String],
    conflicts: &[String],
    kept_in: Option<&str>,
) -> String {
    let mut sentences = vec![lang.text(Msg::GitViewDiscardNotRestoredText).to_owned()];
    let named = |msg: Msg, names: &[String]| {
        (!names.is_empty())
            .then(|| fill_template(lang.text(msg), &[("{files}", &names.join(", "))]))
    };
    sentences.extend(named(Msg::GitViewDiscardNotRestoredFiles, files));
    sentences.extend(named(Msg::GitViewDiscardNotRestoredConflicts, conflicts));
    sentences.extend(kept_in.map(|folder| {
        fill_template(
            lang.text(Msg::GitViewDiscardNotRestoredCopies),
            &[("{folder}", folder)],
        )
    }));
    sentences.join(" ")
}

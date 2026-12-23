//! Sorting files from the sources into the targets: what would go where
//! (`plan`), carrying it out (`run`), the watched sources (`run_watched`) and
//! the questions they leave (`open_questions`). Where a file belongs is only
//! ever decided by `ncrs_intake::decide`.

mod access;
mod decider;
mod error;
mod mail_sorting;
mod mail_suggest;
mod plan_run;
mod questions;
mod read_unknown;
mod ready;
mod run;
mod run_log;
mod suggest;
mod suggest_file;
mod suggest_material;
mod suggest_scheme;
mod suggest_store;
mod watched;

pub use access::SortingAccess;
pub use error::SortError;
pub use mail_sorting::{
    attachments_per_rule, automatic_entries, file_mail_once, plan_mail, planned_files, reread_mail,
    rules_on_the_same_mail, run_mail, try_mail_rule, undo_mail_run, AttachmentRow, MailOutcome,
    MailPlan, MailPlanRow, MailRunAttachment, MailRunEntry, MailRunReport, MailRunRequest,
    MailServer, MailServerError, MailTry, MailUndoReport, NameAnswer, PlannedFile, TriedMail,
};
pub use mail_suggest::{
    sender_parts, suggest_mail_rules, MailExample, MailMisfit, MailSuggestion, MailSuggestions,
    MisfitReason,
};
pub use ncrs_intake::ReadProblem;
pub use plan_run::{
    plan, plan_as, PlanFiles, PlanHow, PlanRequest, PlanRow, RowPlace, RowState, SortPlan, Taken,
};
pub use questions::{answer, leave, open_questions, question_count, Question, QuestionKind};
pub use read_unknown::ReadUnknown;
pub use ready::{is_on_own_volume, TargetState, WaitReason};
pub use run::{
    run, EntryReport, PlaceOutcome, PlaceReport, RunEntry, RunPlace, RunRequest, SortReport,
};
pub use suggest::{ModelNote, RuleForFile, Suggested, Suggestions};
pub use suggest_file::suggest_rule_for;
pub use suggest_scheme::suggest_scheme;
pub use suggest_store::{
    adopt, adopt_mail_suggestions, decide_mail_suggestion, dismiss, suggest_mail_again,
};
pub use watched::{
    forget_backlog, run_watched, SourceWait, WatchedFiles, WatchedReport, WatchedSkip,
};

#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
#[cfg(test)]
mod tests;

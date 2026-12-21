//! Sorting files from the sources into the targets: what would go where
//! (`plan`), carrying it out (`run`), the watched sources (`run_watched`) and
//! the questions they leave (`open_questions`). Where a file belongs is only
//! ever decided by `ncrs_intake::decide`.

mod access;
mod mail_sorting;
mod mail_suggest;
mod mail_suggest_store;
mod plan_run;
mod questions;
mod read_unknown;
mod ready;
mod run;
mod suggest;
mod suggest_file;
mod suggest_material;
mod suggest_scheme;
mod suggest_store;
mod watched;

pub use access::SortingAccess;
pub use mail_sorting::planned_files;
pub use mail_sorting::{
    attachments_per_rule, automatic_entries, file_mail_once, plan_mail, reread_mail,
    rules_on_the_same_mail, run_mail, undo_mail_item, undo_mail_run, AttachmentRow, FileOnceError,
    MailOutcome, MailPlan, MailPlanRow, MailRunAttachment, MailRunEntry, MailRunReport,
    MailRunRequest, MailServer, MailServerError, MailUndoReport, NameAnswer, PlannedFile,
};
pub use mail_sorting::{plan_mail_with, try_mail_rule, MailCandidate, MailTry, TriedMail};
pub use mail_suggest::{
    sender_parts, suggest_mail_rules, MailDecided, MailExample, MailMisfit, MailSuggestion,
    MailSuggestions, MisfitReason,
};
pub use mail_suggest_store::{
    adopt_mail_suggestions, dismiss_mail_suggestions, mark_mail_suggestion_taken,
    never_suggest_mail, suggest_mail_again,
};
#[cfg(any(test, feature = "test-support"))]
pub use plan_run::plan_at;
pub use plan_run::{
    plan, plan_with_rules, PlanError, PlanFiles, PlanRequest, PlanRow, RowPlace, RowState,
    SortCounts, SortPlan, Taken,
};
pub use questions::{answer, leave, open_questions, question_count, Question, QuestionKind};
pub use read_unknown::{ReadProblem, ReadUnknown};
pub use ready::{is_on_own_volume, TargetState, WaitReason};
pub use run::{
    run, EntryReport, PlaceOutcome, PlaceReport, RunEntry, RunError, RunPlace, RunRequest,
    SortReport,
};
pub use suggest::{ModelNote, RuleForFile, SuggestError, Suggested, Suggestions};
pub use suggest_file::suggest_rule_for;
pub use suggest_scheme::suggest_scheme;
pub use suggest_store::{adopt, dismiss};
pub use watched::{
    forget_backlog, run_watched, SourceWait, WatchedFiles, WatchedReport, WatchedSkip,
};

#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
#[cfg(test)]
mod tests;

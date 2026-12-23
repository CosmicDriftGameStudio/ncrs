//! Sorting: sources, targets and the one decision where a file goes.

mod decide;
mod extension;
mod model;

pub use decide::{decide, rule_of_mail, Place, ReadProblem, RowState, Subject, TakenBy, Words};
pub use extension::file_name_with_extension;
pub use model::{
    LocationTransfer, MailSortSource, OnNoText, OnSeveralTargets, SortSource, SortTarget,
};

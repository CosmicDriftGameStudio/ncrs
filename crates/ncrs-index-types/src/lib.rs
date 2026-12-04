//! The plain data types of the document index that other crates show or
//! compare: amounts, document kinds, rule condition kinds, status counts. No
//! database: `ncrs-index` re-exports them, so the UI crates need not build it.

mod amount;
mod condition_kind;
pub mod kinds;
mod mail;
mod mailbox_name;
mod names;
mod status_counts;
mod target;

pub use amount::{amount_digits, amount_text, Amount, Currency, MINOR_UNITS_PER_UNIT};
pub use condition_kind::ConditionKind;
pub use kinds::{
    CustomKind, KindCatalog, KindEntry, KindLanguage, KindSkip, Kinds, MAX_FREE_KIND_CHARS,
};
pub use mail::{MailFacts, MailPlace, MailSyncState, Origin};
pub use mailbox_name::decode_mailbox_name;
pub use names::{name_key, tag_name};
pub use status_counts::StatusCounts;
pub use target::{InvalidTargetId, TargetId};

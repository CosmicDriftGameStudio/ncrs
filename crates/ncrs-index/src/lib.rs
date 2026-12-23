//! Encrypted workspace index: a SQLCipher database whose key lives in the
//! operating system's credential store.

#[macro_use]
mod rows;
mod backup;
mod condition_store;
mod documents;
mod error;
#[cfg(test)]
mod eval_seed;
mod filed_inbox;
mod hermes_column;
mod hermes_counts;
mod index;
mod journal;
mod key;
mod key_store;
use ncrs_index_types::kinds;
mod locations;
mod mail;
mod mail_account_stats;
mod mail_filing;
mod mail_learning;
mod mail_sent;
mod mail_state;
mod mail_suggestion;
mod migrations;
mod model;
mod names;
#[cfg(test)]
mod origin_migration_tests;
mod query_hit;
mod regex_limits;
mod review;
mod rule_mail;
mod rule_suggestions;
#[cfg(test)]
mod rule_target_tests;
mod rules;
mod saved_queries;
mod search_index;
mod sender_aliases;
mod source_backlog;
mod tags;
#[cfg(test)]
mod test_support;

pub use backup::{migration_backups, set_aside_path};
pub use documents::{SNIPPET_MARK_END, SNIPPET_MARK_START};
pub use error::{IndexError, KeyStoreError, RecoveryKeyError};
pub use hermes_column::{FileTags, IncludeOutcome, PathState};
pub use index::Index;
pub use journal::{
    BatchInfo, BatchKind, JournalItem, JournalState, NewJournalItem, SourceRoot, Transfer,
};
pub use key::RecoveryKey;
pub use key_store::{FileKeyStore, InMemoryKeyStore, KeyStore, KeyringKeyStore};
pub use kinds::{
    CustomKind, KindCatalog, KindEntry, KindLanguage, KindSkip, Kinds, MAX_FREE_KIND_CHARS,
};
pub use mail::{
    InsertedMail, MailAttachmentInfo, MailHeader, MailHit, MailInFolder, MailQuery, MailRecognised,
    NewMail,
};
pub use mail_account_stats::{MailAccountStats, MailFolderStat};
pub use mail_filing::{MailMove, NewMailMove, RuleMailTally};
pub use mail_learning::MailLearningStats;
pub use mail_sent::AddressSuggestion;
pub use mail_state::MailFilingRun;
pub use mail_suggestion::{
    MailAttachmentHash, MailSuggestionKey, MailSuggestionRecord, MailSuggestionState,
    SuggestionMail,
};
pub use model::{amount_digits, amount_text, MINOR_UNITS_PER_UNIT};
pub use model::{iban_is_valid, is_iban_separator, is_tax_id_separator, tag_name};
pub use model::{
    Amount, BatchId, Combinator, Condition, ConditionKind, ContentHash, Currency, Document,
    DocumentFields, DocumentId, DocumentSource, DocumentStatus, Field, FieldOrigin, FieldOrigins,
    FileStamp, HermesCounts, MailFacts, MailPlace, MailSyncState, NewDocument, Origin, QuerySpec,
    ReviewEntry, ReviewEntryId, ReviewReason, Rule, RuleConditions, RuleEvidence, RuleId,
    RuleOrigin, RuleSpec, RuleSuggestion, SavedQuery, SavedQueryId, SenderAlias, SenderAliasKind,
    SenderAliasState, SenderAliases, StatusCounts, SubtreePattern, TargetId,
};
pub use ncrs_index_types::decode_mailbox_name;
pub use query_hit::{MailOrigin, QueryHit};
pub use regex_limits::compile_bounded_regex;
pub use rule_mail::{RuleMail, RuleStage, UNCHANGED_OKS_FOR_AUTOMATIC};
pub use search_index::{FileProvenance, SearchIndex};
pub use tags::{TagGroup, TagTally};

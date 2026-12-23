//! What the AI proposes for the rules of a target: a scheme for a whole
//! target, the rules a target with rules still lacks, and one rule for a file
//! no rule takes. Documents are grouped without a model, one model call per
//! group at most writes the pattern, and every candidate is tested by deciding
//! with it. Nothing is saved before `adopt`: a model never files and never
//! saves a rule of its own.

use std::path::PathBuf;

use ncrs_ai::{AiError, ChatModel};
use ncrs_index::{DocumentFields, RuleSpec, TargetId};

/// What the model did for a result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelNote {
    /// At least one pattern or rule came from the model.
    Used,
    /// There is no model: the result comes from the documents alone.
    NotAvailable,
    /// The model failed once and was not asked again; the reason is its own.
    Failed(String),
}

/// The model of one look at the documents, asked until it fails once.
pub struct Asked<'a> {
    pub model: Option<&'a dyn ChatModel>,
    pub note: ModelNote,
}

impl<'a> Asked<'a> {
    pub fn new(model: Option<&'a dyn ChatModel>) -> Self {
        Self {
            model,
            note: ModelNote::NotAvailable,
        }
    }

    pub fn ask<T>(
        &mut self,
        question: impl FnOnce(&dyn ChatModel) -> Result<Option<T>, AiError>,
    ) -> Option<T> {
        let answer = question(self.model?);
        self.note = match &answer {
            Ok(_) => ModelNote::Used,
            Err(error) => ModelNote::Failed(error.to_string()),
        };
        if answer.is_err() {
            self.model = None;
        }
        answer.ok().flatten()
    }
}

/// One proposed rule. Not stored anywhere.
#[derive(Debug, Clone, PartialEq)]
pub struct Suggested {
    pub name: String,
    /// Unconfirmed; `adopt` confirms.
    pub spec: RuleSpec,
    /// A path the rule gives one of the documents it is for.
    pub example: Option<String>,
    /// The documents the rule files.
    pub files: usize,
    /// The documents of the group the rule is for.
    pub group_documents: u32,
    /// The documents of other groups the rule takes too.
    pub elsewhere: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Suggestions {
    /// The documents with text that were looked at.
    pub files_read: usize,
    /// The sources of the target that were read.
    pub sources_read: usize,
    /// The rules the target had before.
    pub rules_existing: usize,
    /// Of `files_read`, the ones the suggested rules file.
    pub fit_suggested: usize,
    /// Of `files_read`, the ones neither the target's rules nor the suggested
    /// ones file.
    pub fit_none: usize,
    pub items: Vec<Suggested>,
    pub model: ModelNote,
}

/// One suggested rule for one file, and what else it would take.
#[derive(Debug, Clone, PartialEq)]
pub struct RuleForFile {
    pub target: TargetId,
    pub rule: Suggested,
    /// What the index knows of the file.
    pub fields: DocumentFields,
    /// Other documents no rule takes yet that the rule would file.
    pub also: Vec<PathBuf>,
    pub model: ModelNote,
}

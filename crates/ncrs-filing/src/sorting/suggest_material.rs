//! What the suggestions read: the documents the index knows below a target and
//! below its sources, the words that tell groups of them apart, and the test of
//! a candidate rule by deciding with it, exactly as a run would.

use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use ncrs_index::{
    Condition, ConditionKind, ContentHash, DocumentFields, Field, FieldOrigin, FieldOrigins,
    MailFacts, Rule, RuleConditions, RuleId, RuleOrigin, RuleSpec, TargetId,
};
use ncrs_intake::{decide, Place, SortTarget, Subject, Words};

use super::access::SortingAccess;
use super::error::SortError;
use super::plan_run::source_root;
use super::RowState;
use crate::reading_support::is_stopped;

/// A word must be this long to tell documents apart.
const MIN_WORD_CHARS: usize = 5;
/// The share of its group a condition has to take in.
pub const MIN_SHARE_IN_GROUP_PERCENT: usize = 80;
/// A group with fewer documents proves nothing.
pub const MIN_GROUP_DOCUMENTS: usize = 3;
/// How many words are tried per group.
const WORDS_TRIED: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Home {
    Target,
    Source,
}

pub struct Doc {
    pub path: PathBuf,
    /// Below the root of the target or source it lies in.
    pub relative: PathBuf,
    pub hash: ContentHash,
    pub fields: DocumentFields,
    pub origins: FieldOrigins,
    pub text: String,
    pub home: Home,
}

pub struct Material {
    pub docs: Vec<Doc>,
    /// The sources of the target that were read.
    pub sources: usize,
    pub words: Words,
    pub target: SortTarget,
    /// The enabled, confirmed rules the target has.
    pub rules: Vec<Rule>,
}

pub fn go_on(stop: Option<&AtomicBool>) -> Result<(), SortError> {
    if is_stopped(stop) {
        return Err(SortError::Stopped);
    }
    Ok(())
}

/// The documents with text below the target and below each source that files
/// into it; a content known in both counts once, as the target's. Reads the
/// index only.
pub fn load(
    access: &SortingAccess,
    target: &TargetId,
    stop: Option<&AtomicBool>,
) -> Result<Material, SortError> {
    let sort_target = access.target(target).ok_or(SortError::NoTarget)?;
    let mut places = vec![(sort_target.path.clone(), Home::Target)];
    for entry in &access.sources {
        if entry.source.targets.contains(target) {
            places.extend(source_root(&entry.source).map(|root| (root, Home::Source)));
        }
    }
    access.with_index(|index| {
        let mut docs = Vec::new();
        let mut seen = HashSet::new();
        for (root, home) in &places {
            for (id, path) in index.documents_under(root)? {
                go_on(stop)?;
                let Ok(relative) = path.strip_prefix(root).map(Path::to_path_buf) else {
                    continue;
                };
                if index.is_excluded(&path)? {
                    continue;
                }
                let (Some(document), Some(text)) = (index.document(id)?, index.document_text(id)?)
                else {
                    continue;
                };
                if text.trim().is_empty() || !seen.insert(document.hash) {
                    continue;
                }
                docs.push(Doc {
                    relative,
                    path,
                    hash: document.hash,
                    fields: document.fields,
                    origins: index.field_origins(id)?,
                    text,
                    home: *home,
                });
            }
        }
        let mut rules = index.rules_of(target)?;
        rules.retain(|rule| rule.spec.enabled && rule.spec.confirmed);
        Ok(Material {
            docs,
            sources: places.len() - 1,
            words: access.words(index)?,
            target: sort_target,
            rules,
        })
    })
}

impl Material {
    /// What the target would do with the document under these rules; the rules
    /// for a document that came with a mail may look at the mail.
    pub fn decide(&self, doc: &Doc, rules: &[Rule], mail: Option<&MailFacts>) -> RowState {
        let subject = Subject {
            relative: &doc.relative,
            text: Some(&doc.text),
            fields: &doc.fields,
            origins: &doc.origins,
            known_at: &[],
            mail,
        };
        let wanted = std::slice::from_ref(&self.target.id);
        let targets = [(&self.target, rules)];
        decide(&subject, &self.target.path, wanted, targets, &self.words)
    }

    /// Whether the saved rules of the target take the document in.
    pub fn is_covered(&self, doc: &Doc) -> bool {
        !matches!(
            self.decide(doc, &self.rules, None),
            RowState::NoRule | RowState::NoText | RowState::NotRead(_)
        )
    }

    pub fn docs_at<'m>(&'m self, at: &'m [usize]) -> impl Iterator<Item = &'m Doc> {
        at.iter().filter_map(|index| self.docs.get(*index))
    }
}

/// A rule that only exists to be tried.
pub fn candidate(target: &TargetId, name: &str, conditions: RuleConditions, pattern: &str) -> Rule {
    Rule {
        id: RuleId::unused_in(&[]),
        position: 1,
        origin: RuleOrigin::Suggestion,
        target: target.clone(),
        spec: RuleSpec {
            name: Some(name.to_owned()),
            conditions,
            extract_number: None,
            extract_date: None,
            extract_amount: None,
            kind: None,
            tags: BTreeSet::new(),
            filing_pattern: pattern.to_owned(),
            confirmed: true,
            enabled: true,
        },
    }
}

pub fn condition(kind: ConditionKind, value: &str) -> RuleConditions {
    RuleConditions::all_of(vec![Condition::new(kind, value)])
}

/// The words of the text that tell documents apart, in lower case.
fn words_of(content: &str) -> HashSet<String> {
    content
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|word| word.chars().count() >= MIN_WORD_CHARS)
        .filter(|word| word.chars().any(char::is_alphabetic))
        .map(str::to_lowercase)
        .collect()
}

/// Per document the words it has; computed once for all groups.
pub struct WordIndex {
    per_doc: Vec<HashSet<String>>,
}

impl WordIndex {
    pub fn of(docs: &[Doc]) -> Self {
        Self {
            per_doc: docs.iter().map(|doc| words_of(&doc.text)).collect(),
        }
    }

    pub fn has(&self, doc: usize, word: &str) -> bool {
        self.per_doc
            .get(doc)
            .is_some_and(|words| words.contains(word))
    }

    /// The words that at least `MIN_SHARE_IN_GROUP_PERCENT` of `group` have,
    /// the ones the rest of the documents have least first.
    pub fn words_of_group(&self, group: &[usize], others: &[usize]) -> Vec<String> {
        let mut inside: HashMap<&str, usize> = HashMap::new();
        for &doc in group {
            for word in self.per_doc.get(doc).into_iter().flatten() {
                *inside.entry(word.as_str()).or_default() += 1;
            }
        }
        let mut found: Vec<(&str, usize, usize)> = inside
            .into_iter()
            .filter(|(_, count)| count * 100 >= group.len() * MIN_SHARE_IN_GROUP_PERCENT)
            .map(|(word, count)| {
                let elsewhere = others.iter().filter(|&&doc| self.has(doc, word)).count();
                (word, count, elsewhere)
            })
            .collect();
        // Compared as fractions of the same denominator.
        let share = |elsewhere: usize| {
            elsewhere
                .saturating_mul(1000)
                .div_euclid(others.len().max(1))
        };
        found.sort_by_key(|(word, count, elsewhere)| {
            let length = Reverse(word.chars().count());
            (share(*elsewhere), Reverse(*count), length, *word)
        });
        let best = found.into_iter().take(WORDS_TRIED);
        best.map(|(word, ..)| word.to_owned()).collect()
    }
}

/// What a candidate rule does to all documents.
#[derive(Default)]
pub struct Tried {
    /// Documents the rule files, by index into the material.
    pub filed: Vec<usize>,
    /// The first place a document of the group got.
    pub example: Option<Place>,
    /// A document of the group the rule takes but cannot name.
    pub group_unrenderable: bool,
}

/// Decides with the candidate over the documents that have `word`, as a run
/// would; `group` is the group the rule is for.
pub fn try_word(
    material: &Material,
    words: &WordIndex,
    word: &str,
    candidate_rule: &Rule,
    group: &[usize],
) -> Tried {
    let rules = std::slice::from_ref(candidate_rule);
    let in_group: HashSet<usize> = group.iter().copied().collect();
    let mut tried = Tried::default();
    for (at, doc) in material.docs.iter().enumerate() {
        if !words.has(at, word) {
            continue;
        }
        let is_in_group = in_group.contains(&at);
        match material.decide(doc, rules, None) {
            RowState::Place(place) => {
                tried.filed.push(at);
                if is_in_group {
                    tried.example.get_or_insert(place);
                }
            }
            RowState::MissingValue { .. } | RowState::BadName { .. } if is_in_group => {
                tried.group_unrenderable = true;
            }
            _ => {}
        }
    }
    tried
}

/// The path as the user reads it, whatever the system.
pub fn slashed(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// Whether a sender was not read by a model, so a condition may rest on it.
pub fn sender_is_firm(doc: &Doc) -> bool {
    doc.fields.sender.is_some() && !matches!(doc.origins.of(Field::Sender), FieldOrigin::Ai { .. })
}

//! One rule for one file no rule takes: the condition rests on what the file
//! shows and the pattern on what the target does with documents like it.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use ncrs_ai::{AiError, ChatModel, ContextDocument};
use ncrs_index::{ConditionKind, RuleConditions, RuleSpec, TargetId};
use ncrs_intake::{canonical_path, SortSource};

use super::access::SortingAccess;
use super::error::SortError;
use super::suggest::{Asked, RuleForFile, Suggested};
use super::suggest_material::{
    candidate, condition, go_on, load, sender_is_firm, slashed, Doc, Home, Material, WordIndex,
};
use super::suggest_scheme::first_new;
use super::RowState;

/// The documents of the target the model sees.
const CONTEXT_DOCUMENTS: usize = 12;

/// A rule for `path`, a file of `source`; the rule files into the first
/// target of the source that exists. The file has to be known to the index:
/// nothing is read here. `also` lists the other documents without a rule that
/// the rule would file.
pub fn suggest_rule_for(
    access: &SortingAccess,
    model: Option<&dyn ChatModel>,
    source: &SortSource,
    path: &Path,
    stop: Option<&AtomicBool>,
) -> Result<RuleForFile, SortError> {
    let mut targets = source.targets.iter();
    let target = targets
        .find(|id| access.target(id).is_some())
        .ok_or(SortError::NoSource)?;
    let material = load(access, target, stop)?;
    let spelled = spelled_path(path);
    let mut docs = material.docs.iter().enumerate();
    let (at, doc) = docs
        .find(|(_, doc)| doc.path == spelled || doc.path == path)
        .ok_or(SortError::NotKnown)?;
    if doc.text.trim().is_empty() {
        return Err(SortError::NoText);
    }
    let conditions = conditions_for(&material, at, doc);

    let mut asked = Asked::new(model);
    let mut patterns = Vec::from_iter(asked.ask(|chat| model_pattern(chat, &material, doc)));
    patterns.extend(fallback_patterns(&material, doc));

    for pattern in &patterns {
        for tried_conditions in &conditions {
            go_on(stop)?;
            if let Some((rule, also)) =
                try_rule(access, &material, target, doc, tried_conditions, pattern)?
            {
                return Ok(RuleForFile {
                    target: target.clone(),
                    rule,
                    fields: doc.fields.clone(),
                    also,
                    model: asked.note,
                });
            }
        }
    }
    Err(SortError::NoPattern)
}

/// The path the way the index spells it: the folder resolved, the name kept.
fn spelled_path(path: &Path) -> PathBuf {
    let resolved = path.parent().and_then(|parent| canonical_path(parent).ok());
    match (resolved, path.file_name()) {
        (Some(folder), Some(name)) => folder.join(name),
        _ => path.to_path_buf(),
    }
}

/// The conditions to try, best first: the sender when no model read it, then
/// the words of the file the other documents have least.
fn conditions_for(material: &Material, at: usize, doc: &Doc) -> Vec<RuleConditions> {
    let named = doc.fields.sender.as_deref();
    let sender = named.filter(|_| sender_is_firm(doc));
    let others: Vec<usize> = (0..material.docs.len())
        .filter(|&other| other != at)
        .collect();
    let rare_words = WordIndex::of(&material.docs).words_of_group(&[at], &others);
    let words = rare_words
        .iter()
        .map(|word| condition(ConditionKind::Word, word));
    let mut list = Vec::from_iter(sender.map(|name| condition(ConditionKind::Sender, name)));
    list.extend(words);
    list
}

/// The patterns that are tried when no model wrote one: the pattern of the
/// folder of the target that holds documents of the same sender or kind, then
/// what the fields give.
fn fallback_patterns(material: &Material, doc: &Doc) -> Vec<String> {
    let mut patterns = Vec::new();
    let same_sender =
        |other: &Doc| doc.fields.sender.is_some() && other.fields.sender == doc.fields.sender;
    let same_kind = |other: &Doc| doc.fields.kind.is_some() && other.fields.kind == doc.fields.kind;
    let sibling = material
        .docs
        .iter()
        .filter(|other| other.home == Home::Target)
        .find(|other| same_sender(other) || same_kind(other));
    if let Some(folder) = sibling.and_then(|other| other.relative.components().next()) {
        if let Some(name) = folder.as_os_str().to_str() {
            if doc.fields.date.is_some() {
                patterns.push(format!("{name}/{{year}}/"));
            }
            patterns.push(format!("{name}/"));
        }
    }
    if doc.fields.kind.is_some() {
        patterns.push("{kind}/{year}/".to_owned());
    }
    if doc.fields.sender.is_some() {
        patterns.push("{sender}/{year}/".to_owned());
    }
    patterns.push("{year}/".to_owned());
    patterns
}

/// One model call: the rule the file describes, of which only the pattern
/// is taken; the condition is always one the text proves.
fn model_pattern(
    model: &dyn ChatModel,
    material: &Material,
    doc: &Doc,
) -> Result<Option<String>, AiError> {
    let context: Vec<ContextDocument> = material
        .docs
        .iter()
        .filter(|other| other.home == Home::Target)
        .take(CONTEXT_DOCUMENTS)
        .map(|other| {
            let folder = other.relative.parent().map(slashed);
            ContextDocument {
                fields: other.fields.clone(),
                folder: folder.filter(|path| !path.is_empty()),
            }
        })
        .collect();
    let spec = model.generate_rule(&description_of(doc), &context, &material.words.kinds)?;
    Ok(Some(spec.filing_pattern).filter(|pattern| !pattern.trim().is_empty()))
}

fn description_of(doc: &Doc) -> String {
    let mut parts = vec!["File this document like the ones already filed.".to_owned()];
    if let Some(sender) = &doc.fields.sender {
        parts.push(format!("Sender: {sender}."));
    }
    if let Some(kind) = &doc.fields.kind {
        parts.push(format!("Kind: {kind}."));
    }
    parts.join(" ")
}

/// Tests the rule on every document it could take; it counts when it files
/// the document, names it completely and is not one the user turned down.
fn try_rule(
    access: &SortingAccess,
    material: &Material,
    target: &TargetId,
    doc: &Doc,
    conditions: &RuleConditions,
    pattern: &str,
) -> Result<Option<(Suggested, Vec<PathBuf>)>, SortError> {
    let fields = &doc.fields;
    let name = match fields.sender.as_ref().or(fields.kind.as_ref()) {
        Some(name) => name.clone(),
        None => {
            let stem = doc.path.file_stem().unwrap_or_default();
            stem.to_string_lossy().into_owned()
        }
    };
    let rule = candidate(target, &name, conditions.clone(), pattern);
    let rules = std::slice::from_ref(&rule);
    let RowState::Place(place) = material.decide(doc, rules, None) else {
        return Ok(None);
    };
    let filed: Vec<&Doc> = material
        .docs
        .iter()
        .filter(|other| other.hash != doc.hash)
        .filter(|other| matches!(material.decide(other, rules, None), RowState::Place(_)))
        .collect();
    let also: Vec<PathBuf> = filed
        .iter()
        .filter(|other| !material.is_covered(other))
        .map(|other| other.path.clone())
        .collect();
    let suggested = Suggested {
        name,
        spec: RuleSpec {
            confirmed: false,
            ..rule.spec
        },
        example: Some(slashed(&place.relative)),
        files: filed.len() + 1,
        group_documents: 1,
        elsewhere: u32::try_from(filed.len() - also.len()).unwrap_or(0),
    };
    first_new(access, target, vec![(suggested, also)], 0)
}

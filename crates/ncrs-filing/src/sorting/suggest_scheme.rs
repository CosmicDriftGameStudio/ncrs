//! The scheme of a target: the folders of the documents it holds, and the
//! documents of its sources that no rule takes, become suggested rules.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::AtomicBool;

use ncrs_ai::{folder_depth, pattern_mismatches, AiError, ChatModel};
use ncrs_index::{ConditionKind, DocumentFields, RuleSpec, TargetId};
use ncrs_intake::{learn_archive, ArchiveDocument};

use super::access::SortingAccess;
use super::error::SortError;
use super::suggest::{Asked, Suggested, Suggestions};
use super::suggest_material::{
    candidate, condition, go_on, load, slashed, try_word, Home, Material, WordIndex,
    MIN_GROUP_DOCUMENTS, MIN_SHARE_IN_GROUP_PERCENT,
};

/// The files of a group the model sees.
const MODEL_SAMPLE: usize = 12;
/// A pattern the model wrote may miss this share of the group's paths.
const MODEL_MISS_PERCENT: usize = 20;
/// Documents without a folder of their own are grouped by kind with this pattern.
const KIND_PATTERN: &str = "{kind}/{year}/";

struct Group {
    name: String,
    docs: Vec<usize>,
    /// What the folders already say, without a model.
    structural: Option<String>,
    /// Whether the documents lie in the target, so the model can read their
    /// folders.
    in_target: bool,
}

/// Rules for the documents of `target` and its sources that no rule takes.
/// `again` asks for another proposal than the ones before: the n-th word that
/// tells the group apart is taken. The pattern `wish` of the user comes first
/// wherever every document of a group gets a place from it. Models run here,
/// never on the UI thread; `stop` ends the work between two groups.
pub fn suggest_scheme(
    access: &SortingAccess,
    model: Option<&dyn ChatModel>,
    target: &TargetId,
    wish: Option<&str>,
    again: usize,
    stop: Option<&AtomicBool>,
) -> Result<Suggestions, SortError> {
    let material = load(access, target, stop)?;
    let covered: Vec<bool> = material
        .docs
        .iter()
        .map(|doc| !material.rules.is_empty() && material.is_covered(doc))
        .collect();
    let words = WordIndex::of(&material.docs);
    let groups = groups_of(&material, &covered);
    // A document lies in one group at most.
    let owner: HashMap<usize, usize> = groups
        .iter()
        .enumerate()
        .flat_map(|(at, group)| group.docs.iter().map(move |doc| (*doc, at)))
        .collect();

    let mut asked = Asked::new(model);
    let mut items = Vec::new();
    let mut filed: HashSet<usize> = HashSet::new();
    for (at, group) in groups.iter().enumerate() {
        go_on(stop)?;
        let mut patterns: Vec<String> = wish
            .filter(|pattern| !leads_into_another_group(pattern, group, &groups))
            .map(str::to_owned)
            .into_iter()
            .collect();
        if group.in_target {
            patterns.extend(asked.ask(|model| model_pattern(model, &material, &group.docs)));
        }
        patterns.extend(group.structural.clone());
        let others: Vec<usize> = (0..material.docs.len())
            .filter(|doc| owner.get(doc) != Some(&at))
            .collect();
        let ranked = words.words_of_group(&group.docs, &others);
        for pattern in &patterns {
            let accepted = accepted_for(&material, &words, &groups, &owner, at, &ranked, pattern);
            if let Some((suggested, hits)) = first_new(access, target, accepted, again)? {
                filed.extend(hits);
                items.push(suggested);
                break;
            }
        }
    }

    let covered_before = covered.iter().filter(|&&is_covered| is_covered).count();
    let files_read = material.docs.len();
    Ok(Suggestions {
        files_read,
        sources_read: material.sources,
        rules_existing: material.rules.len(),
        fit_suggested: filed.len(),
        fit_none: files_read.saturating_sub(covered_before + filed.len()),
        items,
        model: asked.note,
    })
}

/// A pattern that starts with the folder of another group would mix the two.
fn leads_into_another_group(pattern: &str, group: &Group, groups: &[Group]) -> bool {
    let first = pattern.trim_start_matches('/').split('/').next();
    groups
        .iter()
        .filter(|other| other.in_target && other.name != group.name)
        .any(|other| first == Some(other.name.as_str()))
}

/// The documents of the target by their first folder, and the documents of
/// the sources by their kind; only what no rule takes yet.
fn groups_of(material: &Material, covered: &[bool]) -> Vec<Group> {
    let mut folders: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let mut kinds: BTreeMap<String, (String, Vec<usize>)> = BTreeMap::new();
    for (at, doc) in material.docs.iter().enumerate() {
        if covered.get(at).copied().unwrap_or(false) {
            continue;
        }
        match doc.home {
            Home::Target => {
                let mut parts = doc.relative.components();
                let first = parts.next();
                if parts.next().is_none() {
                    continue;
                }
                if let Some(folder) = first.and_then(|part| part.as_os_str().to_str()) {
                    folders.entry(folder.to_owned()).or_default().push(at);
                }
            }
            Home::Source => {
                if let Some(kind) = doc.fields.kind.as_deref().filter(|kind| !kind.is_empty()) {
                    kinds
                        .entry(kind.to_lowercase())
                        .or_insert_with(|| (kind.to_owned(), Vec::new()))
                        .1
                        .push(at);
                }
            }
        }
    }
    let from_folders = folders.into_iter().map(|(name, docs)| Group {
        structural: dominant_pattern(material, &docs),
        name,
        docs,
        in_target: true,
    });
    let from_kinds = kinds.into_values().map(|(name, docs)| Group {
        name,
        docs,
        structural: Some(KIND_PATTERN.to_owned()),
        in_target: false,
    });
    from_folders
        .chain(from_kinds)
        .filter(|group| group.docs.len() >= MIN_GROUP_DOCUMENTS)
        .collect()
}

/// The pattern most of the documents of the folder follow.
fn dominant_pattern(material: &Material, group: &[usize]) -> Option<String> {
    let archive: Vec<ArchiveDocument> = material
        .docs_at(group)
        .map(|doc| ArchiveDocument {
            relative_path: doc.relative.clone(),
            date: doc.fields.date,
        })
        .collect();
    learn_archive(&archive)
        .into_iter()
        .filter(|learned| learned.pattern.is_some())
        .max_by_key(|learned| learned.documents)?
        .pattern
}

/// One model call: the levels that wrote the paths of the folder. `None` when
/// the pattern misses too many of the folder's paths.
pub fn model_pattern(
    model: &dyn ChatModel,
    material: &Material,
    docs: &[usize],
) -> Result<Option<String>, AiError> {
    let all: Vec<(String, DocumentFields)> = material
        .docs_at(docs)
        .map(|doc| (slashed(&doc.relative), doc.fields.clone()))
        .collect();
    let depth = folder_depth(all.iter().map(|(path, _)| path.as_str()));
    let shown = all.get(..MODEL_SAMPLE).unwrap_or(&all);
    let kinds = &material.words.kinds;
    let pattern = model.recognize_levels(shown, kinds, depth)?.pattern();
    let misses = pattern_mismatches(&pattern, &all, kinds).len();
    Ok((misses * 100 <= all.len() * MODEL_MISS_PERCENT).then_some(pattern))
}

/// The words of the group that make a rule which files the group completely
/// and takes no other group in for the most part, best first.
fn accepted_for(
    material: &Material,
    words: &WordIndex,
    groups: &[Group],
    owner: &HashMap<usize, usize>,
    at: usize,
    ranked: &[String],
    pattern: &str,
) -> Vec<(Suggested, Vec<usize>)> {
    let Some(group) = groups.get(at) else {
        return Vec::new();
    };
    let accepted = |word: &String| {
        let conditions = condition(ConditionKind::Word, word);
        let rule = candidate(&material.target.id, &group.name, conditions, pattern);
        let tried = try_word(material, words, word, &rule, &group.docs);
        let mut taken_of: BTreeMap<usize, usize> = BTreeMap::new();
        for group_at in tried.filed.iter().filter_map(|doc| owner.get(doc)) {
            *taken_of.entry(*group_at).or_default() += 1;
        }
        let own = taken_of.remove(&at).unwrap_or(0);
        let takes_most_of_another = taken_of.iter().any(|(other, count)| {
            groups
                .get(*other)
                .is_some_and(|other_group| count * 2 > other_group.docs.len())
        });
        let is_complete = own * 100 >= group.docs.len() * MIN_SHARE_IN_GROUP_PERCENT;
        let example = tried.example?;
        if tried.group_unrenderable || !is_complete || takes_most_of_another {
            return None;
        }
        let suggested = Suggested {
            name: group.name.clone(),
            spec: RuleSpec {
                confirmed: false,
                ..rule.spec
            },
            example: Some(slashed(&example.relative)),
            files: tried.filed.len(),
            group_documents: count_of(group.docs.len()),
            elsewhere: count_of(tried.filed.len() - own),
        };
        Some((suggested, tried.filed))
    };
    ranked.iter().filter_map(accepted).collect()
}

pub fn count_of(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

/// The `again`-th of the accepted ones, or the next after it, that is no rule
/// already and that the user did not turn down before.
pub fn first_new<T>(
    access: &SortingAccess,
    target: &TargetId,
    mut accepted: Vec<(Suggested, T)>,
    again: usize,
) -> Result<Option<(Suggested, T)>, SortError> {
    let count = accepted.len().max(1);
    accepted.rotate_left(again % count);
    access.with_index(|index| {
        for (suggested, hits) in accepted {
            if index.is_new_suggestion(&suggested.spec, target)? {
                return Ok(Some((suggested, hits)));
            }
        }
        Ok(None)
    })
}

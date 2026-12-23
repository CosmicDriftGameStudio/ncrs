//! The work behind the rules page: reading the confirmed rules with their hits,
//! switching, moving and deleting one. It blocks, so `App` runs it on a
//! blocking thread, never in `update`.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use ncrs_index::{
    Index, IndexError, Rule, RuleId, RuleMail, RuleOrigin, RuleSpec, RuleStage, TargetId,
};

use ncrs_core::INDEX_NOT_OPEN;

/// What to write to the index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuleSave {
    Create {
        spec: RuleSpec,
        origin: RuleOrigin,
        /// Appended to the rules of this target.
        target: TargetId,
    },
    /// With a target, the rule goes there as its last.
    Update(RuleId, RuleSpec, Option<TargetId>),
    /// The suggestion becomes a confirmed rule with these values.
    ConfirmSuggestion(RuleId, RuleSpec, Option<TargetId>),
}

/// Another confirm or a discard got to the suggestion first.
const NO_SUCH_SUGGESTION: &str = "the suggested rule is not there any more";

type IndexSlot = Arc<Mutex<Option<Index>>>;

/// A confirmed rule as the page lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedRule {
    pub rule: Rule,
    /// Where the rule stands among all rules, suggestions included: the
    /// index orders them together.
    pub global_index: usize,
    pub hits: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RulesLoad {
    pub rules: Vec<ListedRule>,
}

/// What the user asked to change about one rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleChange {
    SetEnabled {
        id: RuleId,
        enabled: bool,
    },
    /// `to_index` counts in the order of all rules.
    Move {
        id: RuleId,
        to_index: usize,
    },
    Delete {
        id: RuleId,
    },
}

/// The rule the form describes, to try against the documents.
#[derive(Debug, Clone, PartialEq)]
pub struct RuleTry {
    /// The stored rule the candidate takes the place of; `None` for a rule
    /// that is appended.
    pub replaces: Option<RuleId>,
    pub spec: RuleSpec,
}

/// A file sorting renames or moves within its target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveMove {
    pub from: PathBuf,
    pub to: PathBuf,
    /// Another file is at `to`: the move can only run after that one left.
    pub is_held: bool,
}

#[derive(Clone)]
pub struct RulesAccess {
    slot: IndexSlot,
}

impl std::fmt::Debug for RulesAccess {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RulesAccess").finish_non_exhaustive()
    }
}

impl RulesAccess {
    pub fn new(slot: IndexSlot) -> Self {
        Self { slot }
    }

    pub fn load(&self) -> Result<RulesLoad, String> {
        self.with_index(|index| {
            let hits = index.rule_hits()?;
            let rules = index
                .rules()?
                .into_iter()
                .enumerate()
                .filter(|(_, rule)| rule.spec.confirmed)
                .map(|(global_index, rule)| ListedRule {
                    hits: hits.get(&rule.id).copied().unwrap_or(0),
                    global_index,
                    rule,
                })
                .collect();
            Ok(RulesLoad { rules })
        })
    }

    /// What each rule has filed; rules without hits are absent.
    pub fn hits(&self) -> Result<HashMap<RuleId, u64>, String> {
        self.with_index(|index| index.rule_hits())
    }

    pub fn apply(&self, change: RuleChange) -> Result<(), String> {
        self.with_index(|index| match change {
            RuleChange::SetEnabled { id, enabled } => {
                index.set_rule_enabled(id, enabled).map(|_| ())
            }
            RuleChange::Move { id, to_index } => index.move_rule(id, to_index),
            RuleChange::Delete { id } => index.delete_rule(id).map(|_| ()),
        })
    }

    /// Deletes every rule of a removed target; how many went.
    pub fn delete_rules_of(&self, target: &TargetId) -> Result<usize, String> {
        self.with_index(|index| index.delete_rules_of(target))
    }

    /// Index refusals, such as a regex that does not compile, come back as
    /// the text of the error. The rule that was made or changed comes back.
    pub fn save(&self, save: RuleSave) -> Result<RuleId, String> {
        let written = self.with_index(|index| match save {
            RuleSave::Create {
                spec,
                origin,
                target,
            } => index.create_rule_in(&spec, origin, &target).map(Some),
            RuleSave::Update(id, spec, target) => {
                index.update_rule(id, &spec)?;
                if let Some(new_target) = target {
                    index.set_rule_target(id, &new_target)?;
                }
                Ok(Some(id))
            }
            RuleSave::ConfirmSuggestion(id, spec, target) => {
                if !index.confirm_suggested_rule(id, &spec)? {
                    return Ok(None);
                }
                if let Some(new_target) = target {
                    index.set_rule_target(id, &new_target)?;
                }
                Ok(Some(id))
            }
        });
        let saved = written?;
        saved.ok_or_else(|| NO_SUCH_SUGGESTION.to_owned())
    }

    /// The mail part of every rule; the defaults for one that has none.
    pub fn rule_mails(&self) -> Result<Vec<(RuleId, RuleMail)>, String> {
        self.with_index(|index| {
            index
                .rules()?
                .into_iter()
                .map(|rule| Ok((rule.id, index.rule_mail(rule.id)?)))
                .collect()
        })
    }

    /// `None` or an empty name leaves the mail where it is.
    pub fn set_rule_mail_move_to(&self, id: RuleId, folder: Option<&str>) -> Result<(), String> {
        self.with_index(|index| index.set_rule_mail_move_to(id, folder))
    }

    pub fn set_rule_stage(&self, id: RuleId, stage: RuleStage) -> Result<(), String> {
        self.with_index(|index| index.set_rule_stage(id, stage))
    }

    /// What a rule made from the document starts with; `None` when the index
    /// does not know the document.
    pub fn document_for_rule(
        &self,
        id: ncrs_index::DocumentId,
    ) -> Result<Option<DocumentForRule>, String> {
        self.with_index(|index| {
            let Some(document) = index.document(id)? else {
                return Ok(None);
            };
            Ok(Some(DocumentForRule {
                sender: document.fields.sender.clone().unwrap_or_default(),
                kind: document.fields.kind.clone().unwrap_or_default(),
                tags: document.fields.tags.clone(),
                text: index.document_text(id)?,
            }))
        })
    }

    fn with_index<T>(
        &self,
        work: impl FnOnce(&mut Index) -> Result<T, IndexError>,
    ) -> Result<T, String> {
        let mut guard = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        let index = guard.as_mut().ok_or_else(|| INDEX_NOT_OPEN.to_owned())?;
        work(index).map_err(|err| err.to_string())
    }
}

/// The facts of a filed document a new rule is made from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentForRule {
    pub sender: String,
    pub kind: String,
    pub tags: std::collections::BTreeSet<String>,
    pub text: Option<String>,
}

/// Puts the rule that is tried in the place of the one it replaces, or behind
/// all when there is none, as a confirmed rule; the id it has there.
pub fn with_candidate(rules: &mut Vec<Rule>, target: &TargetId, tried: &RuleTry) -> RuleId {
    let spec = RuleSpec {
        confirmed: true,
        enabled: true,
        ..tried.spec.clone()
    };
    if let Some(rule) = rules
        .iter_mut()
        .find(|rule| Some(rule.id) == tried.replaces)
    {
        rule.spec = spec;
        return rule.id;
    }
    let id = RuleId::unused_in(rules);
    let last = rules.iter().map(|rule| rule.position).max();
    rules.push(Rule {
        id,
        position: last.map_or(1, |position| position.saturating_add(1)),
        origin: RuleOrigin::Hand,
        target: target.clone(),
        spec,
    });
    id
}

#[cfg(test)]
mod tests;

mod sort_try;
pub use sort_try::{try_in_target, SortTry, SortTryRow, SortTryState, MAX_SORT_TRY_ROWS};

/// The moves that can run, in their order. A name that two files want goes to
/// the first, and a swap or a circle of renames has no first step. A move
/// whose target is the source of another move waits for that one.
pub fn order_moves(mut moves: Vec<ArchiveMove>) -> Vec<ArchiveMove> {
    moves.sort_by(|left, right| left.from.cmp(&right.from));
    let mut wanted: HashSet<PathBuf> = HashSet::new();
    moves.retain(|found| wanted.insert(found.to.clone()));
    let mut ordered: Vec<ArchiveMove> = Vec::with_capacity(moves.len());
    let mut gone: HashSet<PathBuf> = HashSet::new();
    loop {
        let leaving: HashSet<PathBuf> = moves.iter().map(|found| found.from.clone()).collect();
        let (ready, waiting): (Vec<_>, Vec<_>) = moves.into_iter().partition(|found| {
            !leaving.contains(&found.to) && (!found.is_held || gone.contains(&found.to))
        });
        if ready.is_empty() {
            return ordered;
        }
        gone.extend(ready.iter().map(|found| found.from.clone()));
        ordered.extend(ready);
        moves = waiting;
    }
}

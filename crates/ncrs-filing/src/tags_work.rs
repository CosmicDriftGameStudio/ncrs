//! The work behind the tags page: reading the tags and the exceptions of the
//! file list from the index and changing them. It blocks, so `App` runs it on a
//! blocking thread, never in `update`.

use std::sync::{Arc, Mutex, PoisonError};

use ncrs_index::{
    tag_name, ConditionKind, Index, IndexError, RuleId, RuleSpec, TagGroup, TagTally,
};

use ncrs_config::file_list_tags::TagExceptions;
use ncrs_core::INDEX_NOT_OPEN;

type IndexSlot = Arc<Mutex<Option<Index>>>;

/// What the page shows: every tag with its documents, and the tags that differ
/// from the default of their group.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TagsLoaded {
    pub tally: TagTally,
    pub exceptions: TagExceptions,
}

/// Why a change did not happen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TagsFailure {
    /// The tag is a condition of these rules, which have to change first.
    InUse(Vec<(RuleId, RuleSpec)>),
    Other(String),
}

/// What the tags page may do with the index.
#[derive(Clone)]
pub struct TagsAccess {
    slot: IndexSlot,
}

impl std::fmt::Debug for TagsAccess {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TagsAccess").finish_non_exhaustive()
    }
}

impl TagsAccess {
    pub fn new(slot: IndexSlot) -> Self {
        Self { slot }
    }

    pub fn load(&self) -> Result<TagsLoaded, TagsFailure> {
        self.with_index(|_| Ok(()))
    }

    /// The tags the file list shows against their group, and nothing else.
    pub fn exceptions(&self) -> Result<TagExceptions, String> {
        let guard = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        let index = guard.as_ref().ok_or_else(|| INDEX_NOT_OPEN.to_owned())?;
        index.file_list_tag_exceptions().map_err(failure_text)
    }

    /// `None` makes the tag follow its group again.
    pub fn set_shown(
        &self,
        group: TagGroup,
        tag: &str,
        shown: Option<bool>,
    ) -> Result<TagsLoaded, TagsFailure> {
        self.with_index(|index| index.set_file_list_tag(group, tag, shown))
    }

    pub fn clear_exceptions(
        &self,
        group: TagGroup,
        tags: &[String],
    ) -> Result<TagsLoaded, TagsFailure> {
        self.with_index(|index| index.clear_file_list_tags(group, tags))
    }

    pub fn rename(&self, old_name: &str, new_name: &str) -> Result<TagsLoaded, TagsFailure> {
        self.with_index(|index| index.rename_own_tag(old_name, new_name))
    }

    pub fn delete(&self, name: &str) -> Result<TagsLoaded, TagsFailure> {
        self.with_index(|index| index.delete_own_tag(name))
    }

    /// Takes the condition on the tag out of every rule that asks for it, then
    /// deletes the tag. No rule changes unless each of them keeps another
    /// condition, since a rule needs one.
    pub fn release_from_rules_and_delete(&self, name: &str) -> Result<TagsLoaded, TagsFailure> {
        let tag = tag_name(name);
        self.with_index(|index| {
            let asking = match index.delete_own_tag(&tag) {
                Err(IndexError::TagInUse { rules }) => rules,
                other => return other,
            };
            let mut released = Vec::new();
            for id in asking {
                let Some(rule) = index.rule(id)? else {
                    continue;
                };
                let spec = spec_without_tag(&rule.spec, &tag);
                if spec.conditions.list.is_empty() {
                    return Err(IndexError::RuleWithoutCondition);
                }
                released.push((id, spec));
            }
            for (id, spec) in &released {
                index.update_rule(*id, spec)?;
            }
            index.delete_own_tag(&tag)
        })
    }

    /// Runs `change`, then reads what the page shows. A tag that rules ask for
    /// comes back with those rules.
    fn with_index(
        &self,
        change: impl FnOnce(&mut Index) -> Result<(), IndexError>,
    ) -> Result<TagsLoaded, TagsFailure> {
        let mut guard = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        let index = guard
            .as_mut()
            .ok_or_else(|| TagsFailure::Other(INDEX_NOT_OPEN.to_owned()))?;
        match change(index) {
            Ok(()) => {}
            Err(IndexError::TagInUse { rules }) => {
                let specs = rules
                    .into_iter()
                    .filter_map(|id| index.rule(id).ok().flatten())
                    .map(|rule| (rule.id, rule.spec))
                    .collect();
                return Err(TagsFailure::InUse(specs));
            }
            Err(err) => return Err(TagsFailure::Other(failure_text(err))),
        }
        Ok(TagsLoaded {
            tally: index
                .tag_tally()
                .map_err(|err| TagsFailure::Other(failure_text(err)))?,
            exceptions: index
                .file_list_tag_exceptions()
                .map_err(|err| TagsFailure::Other(failure_text(err)))?,
        })
    }
}

/// The rule without the conditions that ask for the tag.
pub fn spec_without_tag(spec: &RuleSpec, tag: &str) -> RuleSpec {
    let wanted = tag_name(tag);
    let mut released = spec.clone();
    released.conditions.list.retain(|condition| {
        condition.kind != ConditionKind::Tag || tag_name(&condition.value) != wanted
    });
    released
}

/// Whether a condition of the rule asks for the tag.
pub fn spec_asks_for_tag(spec: &RuleSpec, tag: &str) -> bool {
    let wanted = tag_name(tag);
    spec.conditions.list.iter().any(|condition| {
        condition.kind == ConditionKind::Tag && tag_name(&condition.value) == wanted
    })
}

fn failure_text(err: IndexError) -> String {
    err.to_string()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use ncrs_index::{Condition, RuleConditions};

    use super::*;

    fn rule_asking_for_the_tag(conditions: Vec<Condition>) -> RuleSpec {
        RuleSpec {
            name: None,
            conditions: RuleConditions::all_of(conditions),
            extract_number: None,
            extract_date: None,
            extract_amount: None,
            kind: None,
            tags: BTreeSet::new(),
            filing_pattern: "{year}".to_owned(),
            confirmed: false,
            enabled: true,
        }
    }

    fn access_with(specs: &[RuleSpec]) -> (tempfile::TempDir, TagsAccess, Vec<RuleId>) {
        let dir = tempfile::TempDir::new().unwrap();
        let mut index = Index::create_plain(&dir.path().join("index.db")).unwrap();
        let ids = specs
            .iter()
            .map(|spec| index.create_rule(spec).unwrap())
            .collect();
        let access = TagsAccess::new(Arc::new(Mutex::new(Some(index))));
        (dir, access, ids)
    }

    fn conditions_of(access: &TagsAccess, id: RuleId) -> Vec<Condition> {
        let guard = access.slot.lock().unwrap();
        guard
            .as_ref()
            .unwrap()
            .rule(id)
            .unwrap()
            .unwrap()
            .spec
            .conditions
            .list
    }

    #[test]
    fn a_tag_that_rules_ask_for_is_released_from_them_and_then_deleted() {
        let sender = Condition::new(ConditionKind::Sender, "Tax office");
        let asks = Condition::new(ConditionKind::Tag, "Steuer");
        let (_dir, access, ids) = access_with(&[
            rule_asking_for_the_tag(vec![sender.clone(), asks.clone()]),
            rule_asking_for_the_tag(vec![asks, sender.clone()]),
        ]);

        let Err(TagsFailure::InUse(rules)) = access.delete("steuer") else {
            panic!("the tag is in use");
        };
        assert_eq!(rules.iter().map(|(id, _)| *id).collect::<Vec<_>>(), ids);

        access.release_from_rules_and_delete("steuer").unwrap();

        for id in ids {
            assert_eq!(conditions_of(&access, id), std::slice::from_ref(&sender));
        }
        access.delete("steuer").unwrap();
    }

    #[test]
    fn no_rule_changes_when_one_of_them_would_be_left_without_a_condition() {
        let sender = Condition::new(ConditionKind::Sender, "Tax office");
        let asks = Condition::new(ConditionKind::Tag, "steuer");
        let (_dir, access, ids) = access_with(&[
            rule_asking_for_the_tag(vec![sender, asks.clone()]),
            rule_asking_for_the_tag(vec![asks.clone()]),
        ]);

        let result = access.release_from_rules_and_delete("steuer");

        assert!(matches!(result, Err(TagsFailure::Other(_))), "{result:?}");
        assert_eq!(conditions_of(&access, ids[0]).len(), 2);
        assert_eq!(conditions_of(&access, ids[1]), [asks]);
    }
}

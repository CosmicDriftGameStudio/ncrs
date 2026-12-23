//! Saving and forgetting suggestions. The index remembers what was turned down,
//! for a target or for a sender of an account, so a suggestion does not come
//! back unless the user asks for it.

use ncrs_index::{
    MailSuggestionKey, MailSuggestionState, RuleEvidence, RuleId, RuleOrigin, RuleSpec, RuleStage,
    RuleSuggestion, TargetId,
};

use super::access::SortingAccess;
use super::error::SortError;
use super::mail_suggest::MailSuggestion;
use super::suggest::Suggested;

fn evidence_of(suggested: &Suggested) -> RuleEvidence {
    RuleEvidence {
        matching_in_folder: u32::try_from(suggested.files).unwrap_or(u32::MAX),
        folder_documents: suggested.group_documents,
        matching_elsewhere: suggested.elsewhere,
        subtree: None,
    }
}

fn confirmed(spec: &RuleSpec) -> RuleSpec {
    RuleSpec {
        confirmed: true,
        ..spec.clone()
    }
}

/// Saves the suggestions as confirmed rules, last in the order of the
/// target; the ids of the rules that were made. A suggestion that has a rule
/// already is skipped.
pub fn adopt(
    access: &SortingAccess,
    target: &TargetId,
    suggestions: &[Suggested],
) -> Result<Vec<RuleId>, SortError> {
    let _work = access.index_work.begin();
    access.with_index(|index| {
        let mut made = Vec::new();
        for suggested in suggestions {
            let spec = &suggested.spec;
            match index.suggest_rule_in(spec, evidence_of(suggested), target)? {
                RuleSuggestion::Created(id) | RuleSuggestion::Refreshed(id) => {
                    if index.confirm_suggested_rule(id, spec)? {
                        made.push(id);
                    }
                }
                RuleSuggestion::AlreadyConfirmed(_) => {}
                // The user asks for it now: a former "no" does not count.
                RuleSuggestion::Discarded => {
                    let origin = RuleOrigin::Suggestion;
                    made.push(index.create_rule_in(&confirmed(spec), origin, target)?);
                }
            }
        }
        Ok(made)
    })
}

/// Remembers that the user does not want these for the target.
pub fn dismiss(
    access: &SortingAccess,
    target: &TargetId,
    suggestions: &[Suggested],
) -> Result<(), SortError> {
    let _work = access.index_work.begin();
    access.with_index(|index| {
        for suggested in suggestions {
            let stored = index.suggest_rule_in(&suggested.spec, evidence_of(suggested), target)?;
            if let RuleSuggestion::Created(id) | RuleSuggestion::Refreshed(id) = stored {
                index.discard_rule_suggestion(id)?;
            }
        }
        Ok(())
    })
}

/// Makes a rule of each suggestion: confirmed, last in its target, "with OK"
/// and with the folder the mail moves to afterwards. The ids of the rules.
pub fn adopt_mail_suggestions(
    access: &SortingAccess,
    suggestions: &[MailSuggestion],
) -> Result<Vec<RuleId>, SortError> {
    let _work = access.index_work.begin();
    access.with_index(|index| {
        let mut made = Vec::new();
        for suggestion in suggestions {
            let spec = confirmed(&suggestion.spec);
            let id = index.create_rule_in(&spec, RuleOrigin::Suggestion, &suggestion.target)?;
            index.set_rule_mail_move_to(id, suggestion.move_to_folder.as_deref())?;
            index.set_rule_stage(id, RuleStage::WithOk)?;
            let (key, name) = (&suggestion.key, &suggestion.name);
            index.set_mail_suggestion_state(key, name, MailSuggestionState::Taken, Some(id))?;
            made.push(id);
        }
        Ok(made)
    })
}

/// Remembers what the user decided about the mail of a sender: `Taken` for a
/// rule made by hand from the suggestion, `Dismissed` for "Verwerfen", `Never`
/// for "Nie mehr vorschlagen".
pub fn decide_mail_suggestion(
    access: &SortingAccess,
    key: &MailSuggestionKey,
    name: &str,
    state: MailSuggestionState,
) -> Result<(), SortError> {
    let _work = access.index_work.begin();
    access.with_index(|index| Ok(index.set_mail_suggestion_state(key, name, state, None)?))
}

/// "Wieder vorschlagen": the next look at the mail finds the sender again.
pub fn suggest_mail_again(
    access: &SortingAccess,
    key: &MailSuggestionKey,
) -> Result<(), SortError> {
    let _work = access.index_work.begin();
    access.with_index(|index| Ok(index.forget_mail_suggestion(key).map(|_| ())?))
}

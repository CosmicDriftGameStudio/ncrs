//! Saving what the user does with the rules suggested from past mail. The
//! index remembers every decision per account and sender, so a suggestion that
//! was turned down does not come back unless the user asks for it.

use ncrs_index::{MailSuggestionKey, MailSuggestionState, RuleId, RuleOrigin, RuleSpec, RuleStage};

use super::access::{text, SortingAccess};
use super::mail_suggest::MailSuggestion;
use super::suggest::SuggestError;

/// Makes a rule of each suggestion: confirmed, last in its target, "with OK"
/// and with the folder the mail moves to afterwards. The ids of the rules.
pub fn adopt_mail_suggestions(
    access: &SortingAccess,
    suggestions: &[MailSuggestion],
) -> Result<Vec<RuleId>, SuggestError> {
    let _work = access.index_work.begin();
    access
        .with_index_mut(|index| {
            let mut made = Vec::new();
            for suggestion in suggestions {
                let spec = RuleSpec {
                    confirmed: true,
                    ..suggestion.spec.clone()
                };
                let id = index
                    .create_rule_in(&spec, RuleOrigin::Suggestion, &suggestion.target)
                    .map_err(text)?;
                index
                    .set_rule_mail_move_to(id, suggestion.move_to_folder.as_deref())
                    .map_err(text)?;
                index.set_rule_stage(id, RuleStage::WithOk).map_err(text)?;
                index
                    .set_mail_suggestion_state(
                        &suggestion.key,
                        &suggestion.name,
                        MailSuggestionState::Taken,
                        Some(id),
                    )
                    .map_err(text)?;
                made.push(id);
            }
            Ok(made)
        })
        .map_err(SuggestError::Index)
}

/// Remembers that a rule the user made by hand from a suggestion is that
/// suggestion's rule: the sender is not suggested again.
pub fn mark_mail_suggestion_taken(
    access: &SortingAccess,
    suggestion: &MailSuggestion,
) -> Result<(), SuggestError> {
    decide(
        access,
        &suggestion.key,
        &suggestion.name,
        MailSuggestionState::Taken,
    )
}

/// "Verwerfen": the suggestions are not offered again.
pub fn dismiss_mail_suggestions(
    access: &SortingAccess,
    suggestions: &[MailSuggestion],
) -> Result<(), SuggestError> {
    for suggestion in suggestions {
        decide(
            access,
            &suggestion.key,
            &suggestion.name,
            MailSuggestionState::Dismissed,
        )?;
    }
    Ok(())
}

/// "Nie mehr vorschlagen": not offered again and not listed either.
pub fn never_suggest_mail(
    access: &SortingAccess,
    key: &MailSuggestionKey,
    name: &str,
) -> Result<(), SuggestError> {
    decide(access, key, name, MailSuggestionState::Never)
}

/// "Wieder vorschlagen": the next look at the mail finds the sender again.
pub fn suggest_mail_again(
    access: &SortingAccess,
    key: &MailSuggestionKey,
) -> Result<(), SuggestError> {
    let _work = access.index_work.begin();
    access
        .with_index_mut(|index| index.forget_mail_suggestion(key).map(|_| ()).map_err(text))
        .map_err(SuggestError::Index)
}

fn decide(
    access: &SortingAccess,
    key: &MailSuggestionKey,
    name: &str,
    state: MailSuggestionState,
) -> Result<(), SuggestError> {
    let _work = access.index_work.begin();
    access
        .with_index_mut(|index| {
            index
                .set_mail_suggestion_state(key, name, state, None)
                .map_err(text)
        })
        .map_err(SuggestError::Index)
}

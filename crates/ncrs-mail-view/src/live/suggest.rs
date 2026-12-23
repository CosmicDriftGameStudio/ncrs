//! The rules of the filing that would move mails, read from the plan of their folder.

use ncrs_filing::sorting::{plan_mail, planned_files};

use crate::source::{FilingFacts, FilingSuggestion, MailRef, SourceError};

pub fn suggest(
    mails: &[MailRef],
    facts: &FilingFacts,
) -> Result<Vec<FilingSuggestion>, SourceError> {
    let Some(access) = &facts.access else {
        return Ok(Vec::new());
    };
    let names = access.rule_names().map_err(SourceError::Failed)?;
    let mut folders: Vec<(&str, &str)> = Vec::new();
    let mut suggestions = Vec::new();
    for mail in mails {
        let place = (mail.account.as_str(), mail.folder.as_str());
        if folders.contains(&place) {
            continue;
        }
        folders.push(place);
        let Some(source) = facts
            .sources
            .iter()
            .find(|source| source.account == mail.account && source.folder == mail.folder)
        else {
            continue;
        };
        let plan =
            plan_mail(access, source).map_err(|error| SourceError::Failed(error.to_string()))?;
        for row in plan.rows {
            if !mails.iter().any(|asked| asked.id == row.mail) {
                continue;
            }
            let (Some(rule), Some(folder)) = (row.rule, row.rule_mail.move_to_folder.clone())
            else {
                continue;
            };
            let files = planned_files(access, &row.attachments);
            suggestions.push(FilingSuggestion {
                mail: row.mail,
                rule,
                rule_name: names.get(&rule).cloned().unwrap_or_default(),
                folder,
                stage: row.rule_mail.stage,
                unchanged_oks: row.rule_mail.unchanged_oks,
                files,
            });
        }
    }
    Ok(suggestions)
}

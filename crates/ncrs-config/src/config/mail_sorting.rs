//! `[[modules.filing.mail_sources]]`: folders of a mail account that filing takes
//! mails and their attachments from. Checked like the sources of folders: a
//! mistake in one entry pauses that entry with its reason.

use super::*;
use ncrs_fs::search::PathFilter;
use ncrs_index::TargetId;
use ncrs_intake::MailSortSource;

/// One `[[modules.filing.mail_sources]]` table, unchecked.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MailSourceEntry {
    /// The id of an account in `[[mail.account]]`.
    pub account: Spanned<String>,
    pub folder: String,
    /// Globs on attachment names, `;` separated.
    #[serde(default)]
    pub include: String,
    #[serde(default)]
    pub exclude: String,
    #[serde(default)]
    pub targets: Vec<String>,
    /// `watch` or `once`; `once` without the key.
    #[serde(default)]
    pub when: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailSourceSetting {
    pub source: MailSortSource,
    pub paused: Option<PauseReason>,
}

pub fn resolve_mail_sources(
    section: &FilingSection,
    targets: &[TargetSetting],
) -> Vec<MailSourceSetting> {
    let entries = section
        .mail_sources
        .as_ref()
        .map_or(&[][..], |listed| listed.get_ref().as_slice());
    let mut resolved: Vec<MailSourceSetting> = Vec::new();
    for entry in entries {
        let mut ids: Vec<TargetId> = Vec::new();
        let mut unknown = None;
        for text in &entry.targets {
            let known = TargetId::new(text.trim())
                .filter(|id| targets.iter().any(|candidate| &candidate.target.id == id));
            match known {
                Some(id) if !ids.contains(&id) => ids.push(id),
                Some(_) => {}
                None => {
                    unknown.get_or_insert_with(|| text.clone());
                }
            }
        }
        let (watch, word_problem) = match mail_when(entry.when.as_deref()) {
            Ok(watch) => (watch, None),
            Err(problem) => (false, Some(problem)),
        };
        let account = entry.account.get_ref().trim().to_owned();
        let same_as_earlier = resolved.iter().any(|earlier| {
            earlier.paused.is_none()
                && earlier.source.account == account
                && earlier.source.folder == entry.folder
        });
        let paused = unknown
            .map(PauseReason::UnknownTarget)
            .or(word_problem)
            .or_else(|| {
                PathFilter::new(PathBuf::from("/"), &entry.include, &entry.exclude, false)
                    .err()
                    .map(|problem| PauseReason::InvalidGlob(problem.to_string()))
            })
            .or_else(|| same_as_earlier.then_some(PauseReason::SamePath));
        resolved.push(MailSourceSetting {
            source: MailSortSource {
                account,
                folder: entry.folder.clone(),
                include: entry.include.clone(),
                exclude: entry.exclude.clone(),
                targets: ids,
                watch,
            },
            paused,
        });
    }
    resolved
}

fn mail_when(text: Option<&str>) -> Result<bool, PauseReason> {
    match text.map(str::trim) {
        None => Ok(false),
        Some(given) if given.eq_ignore_ascii_case(WHEN_ONCE) => Ok(false),
        Some(given) if given.eq_ignore_ascii_case(WHEN_WATCH) => Ok(true),
        Some(given) => Err(PauseReason::UnknownValue(format!("when = \"{given}\""))),
    }
}

/// Pauses the mail sources whose account is not in `[[mail.account]]`; an
/// entry that is paused for another reason keeps that one.
pub fn pause_unknown_accounts(mail_sources: &mut [MailSourceSetting], accounts: &[MailAccount]) {
    for setting in mail_sources {
        let known = accounts
            .iter()
            .any(|account| account.id == setting.source.account);
        if !known && setting.paused.is_none() {
            setting.paused = Some(PauseReason::UnknownAccount(setting.source.account.clone()));
        }
    }
}

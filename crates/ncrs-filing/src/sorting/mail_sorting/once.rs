//! Files the attachments of one mail into a target the user picked, without a rule.

use std::path::PathBuf;

use ncrs_fs::transfer::Counting;
use ncrs_index::{DocumentId, TargetId};
use ncrs_intake::MailSortSource;

use super::{
    plan_mail, run_mail, MailOutcome, MailRunAttachment, MailRunEntry, MailRunRequest, MailServer,
};
use crate::sorting::access::SortingAccess;
use crate::sorting::plan_run::RowState;

/// Why a mail was not filed by hand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileOnceError {
    /// The mail is not in the folder any more, or changed since it was looked at.
    NotFound,
    Failed(String),
}

/// The attachments of `mail`, which lies in `folder` of `account`, filed into `target` by their
/// own names; the mail goes to `move_after` afterwards when that is set. The files as they lie now.
pub fn file_mail_once(
    access: &SortingAccess,
    server: &dyn MailServer,
    (account, folder, mail): (&str, &str, DocumentId),
    target: &TargetId,
    move_after: Option<String>,
    run_name: String,
) -> Result<Vec<PathBuf>, FileOnceError> {
    let source = MailSortSource {
        account: account.to_owned(),
        folder: folder.to_owned(),
        include: String::new(),
        exclude: String::new(),
        targets: vec![target.clone()],
        watch: false,
    };
    let plan = plan_mail(access, &source).map_err(|err| FileOnceError::Failed(err.to_string()))?;
    let row = plan
        .rows
        .iter()
        .find(|row| row.mail == mail)
        .ok_or(FileOnceError::NotFound)?;
    let attachments = row
        .attachments
        .iter()
        .filter(|attachment| !matches!(attachment.state, RowState::AlreadyThere { .. }))
        .map(|attachment| {
            let relative = match &attachment.state {
                RowState::Place(place) | RowState::NameTaken { place, .. } => {
                    place.relative.clone()
                }
                _ => PathBuf::from(&attachment.file_name),
            };
            MailRunAttachment {
                document: attachment.document,
                part: attachment.part.clone(),
                hash: attachment.hash,
                places: vec![(target.clone(), relative)],
            }
        })
        .collect();
    let request = MailRunRequest {
        name: run_name,
        source,
        automatic: false,
        entries: vec![MailRunEntry {
            mail,
            place: row.place.clone(),
            rule: None,
            changed: true,
            attachments,
            move_to_folder: move_after,
        }],
    };
    let report = run_mail(access, server, &request, &mut Counting)
        .map_err(|err| FileOnceError::Failed(err.to_string()))?;
    match report
        .entries
        .into_iter()
        .next()
        .map(|(_, outcome)| outcome)
    {
        Some(MailOutcome::Filed { placed, .. }) => Ok(placed),
        Some(MailOutcome::MoveFailed(reason)) => Err(FileOnceError::Failed(reason)),
        Some(MailOutcome::ServerFailed(err)) => Err(FileOnceError::Failed(err.to_string())),
        Some(MailOutcome::Incomplete(outcome)) => {
            Err(FileOnceError::Failed(format!("{outcome:?}")))
        }
        Some(MailOutcome::ChangedSincePlan) | None => Err(FileOnceError::NotFound),
    }
}

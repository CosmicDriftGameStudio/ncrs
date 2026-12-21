//! Files the attachments of one mail into a target the user picked, without a rule.

use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

use ncrs_fs::transfer::Counting;
use ncrs_index::{DocumentId, TargetId};
use ncrs_intake::{sanitise_value, MailSortSource};

use super::planned_file::written_place;
use super::{
    plan_mail, run_mail, MailOutcome, MailRunAttachment, MailRunEntry, MailRunRequest, MailServer,
    NameAnswer,
};
use crate::sorting::access::SortingAccess;
use crate::sorting::plan_run::RowState;
use crate::sorting::run::RunPlace;

/// Why a mail was not filed by hand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileOnceError {
    /// The mail is not in the folder any more, or changed since it was looked at.
    NotFound,
    Failed(String),
}

/// The attachments of `mail`, which lies in `folder` of `account`, filed into `subfolder` of `target` (the target itself when it is empty) by their
/// own names; the mail goes to `move_after` afterwards when that is set. The files as they lie now.
pub fn file_mail_once(
    access: &SortingAccess,
    server: &dyn MailServer,
    (account, folder, mail): (&str, &str, DocumentId),
    (target, subfolder): (&TargetId, &Path),
    move_after: Option<String>,
    run_name: String,
) -> Result<Vec<PathBuf>, FileOnceError> {
    if !stays_below_target(subfolder) {
        return Err(FileOnceError::Failed(format!(
            "the subfolder {} is not below the target",
            subfolder.display()
        )));
    }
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
    let mut taken_names: HashSet<String> = HashSet::new();
    let mut attachments = Vec::new();
    for attachment in row
        .attachments
        .iter()
        .filter(|attachment| !matches!(attachment.state, RowState::AlreadyThere { .. }))
    {
        let relative = written_place(attachment).map_or_else(
            || PathBuf::from(attachment_file_name(&attachment.file_name)),
            |(_, relative)| relative.to_path_buf(),
        );
        let placed = distinct_path(&mut taken_names, subfolder.join(relative));
        attachments.push(MailRunAttachment {
            document: attachment.document,
            part: attachment.part.clone(),
            hash: attachment.hash,
            places: vec![RunPlace {
                target: target.clone(),
                relative: placed,
                rule: None,
            }],
            // A file of the target that holds the name already stays; the attachment lies beside it.
            on_taken: Some(NameAnswer::Suffix),
        });
    }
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
        Some(
            MailOutcome::MovedAway | MailOutcome::GoneOnServer | MailOutcome::AttachmentChanged,
        )
        | None => Err(FileOnceError::NotFound),
    }
}

/// A subfolder only names folders below the target: no root, drive, `..`.
fn stays_below_target(subfolder: &Path) -> bool {
    subfolder
        .components()
        .all(|part| matches!(part, Component::Normal(_) | Component::CurDir))
}

/// The sender picks the attachment name: only its last part names the file, so a name with
/// separators makes no folders below the target.
fn last_name_part(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or(name)
}

/// The name of the file an attachment is filed under: the last part of the sender's name, without
/// control or direction characters.
fn attachment_file_name(name: &str) -> String {
    sanitise_value(last_name_part(name)).unwrap_or_else(|| "attachment".to_owned())
}

/// `wanted`, or `name (2).ext`, `name (3).ext` beside it when an attachment of the same mail
/// took the name already. Names compare without case, as the volumes of the targets may.
fn distinct_path(taken: &mut HashSet<String>, wanted: PathBuf) -> PathBuf {
    let stem = wanted
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let extension = wanted
        .extension()
        .map(|extension| format!(".{}", extension.to_string_lossy()))
        .unwrap_or_default();
    let numbered =
        (2..).map(|number: u32| wanted.with_file_name(format!("{stem} ({number}){extension}")));
    std::iter::once(wanted.clone())
        .chain(numbered)
        .find(|candidate| taken.insert(candidate.to_string_lossy().to_lowercase()))
        .unwrap_or(wanted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_subfolder_must_stay_below_the_target() {
        for fine in ["", "Wohnung", "Wohnung/Nebenkosten", "./a"] {
            assert!(stays_below_target(Path::new(fine)), "{fine}");
        }
        for escaping in ["/etc", "..", "a/../..", "../x", "a/../../b"] {
            assert!(!stays_below_target(Path::new(escaping)), "{escaping}");
        }
    }

    #[test]
    fn an_attachment_name_makes_no_folders() {
        assert_eq!(last_name_part("Rechnung.pdf"), "Rechnung.pdf");
        assert_eq!(last_name_part("Steuern/2025/x.pdf"), "x.pdf");
        assert_eq!(last_name_part("a\\b.pdf"), "b.pdf");
        assert_eq!(last_name_part("../../x.pdf"), "x.pdf");
    }

    #[test]
    fn a_name_the_mail_took_already_gets_a_number() {
        let mut taken = HashSet::new();
        let names: Vec<PathBuf> = ["a/image.png", "a/IMAGE.png", "a/image.png", "a/other"]
            .into_iter()
            .map(|wanted| distinct_path(&mut taken, PathBuf::from(wanted)))
            .collect();
        assert_eq!(
            names,
            [
                PathBuf::from("a/image.png"),
                PathBuf::from("a/IMAGE (2).png"),
                PathBuf::from("a/image (3).png"),
                PathBuf::from("a/other"),
            ]
        );
    }

    #[test]
    fn a_sender_name_loses_direction_characters() {
        assert_eq!(attachment_file_name("x/\u{202E}fdp.exe"), "fdp.exe");
        assert_eq!(attachment_file_name("..."), "attachment");
    }
}

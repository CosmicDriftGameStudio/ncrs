//! Where the plan of a mail puts an attachment: the one answer the move writes by and the
//! preview shows.

use std::path::{Path, PathBuf};

use ncrs_index::TargetId;

use super::{AttachmentRow, MailPlanRow};
use crate::sorting::access::SortingAccess;
use crate::sorting::plan_run::RowState;

/// A file a move of the mail would write, or finds in the target already.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedFile {
    /// On disk, with the target folder in front.
    pub file: PathBuf,
    /// The same bytes lie there already; nothing is written.
    pub already_there: bool,
    /// The target the file lies in: its name and its folder.
    pub target_name: String,
    pub target_folder: PathBuf,
}

/// The place below its target that a move writes the attachment to.
pub(in crate::sorting::mail_sorting) fn written_place(
    attachment: &AttachmentRow,
) -> Option<(&TargetId, &Path)> {
    match &attachment.state {
        RowState::Place(place) | RowState::NameTaken { place, .. } => {
            Some((&place.target, place.relative.as_path()))
        }
        _ => None,
    }
}

/// The files the move of this mail writes by its plan, in the order of its attachments.
pub fn planned_files(access: &SortingAccess, row: &MailPlanRow) -> Vec<PlannedFile> {
    row.attachments
        .iter()
        .filter_map(|attachment| {
            let (target, file, already_there) = match &attachment.state {
                RowState::AlreadyThere { target, path } => {
                    (access.target(target)?, path.clone(), true)
                }
                _ => {
                    let (target, relative) = written_place(attachment)?;
                    let place_target = access.target(target)?;
                    let file = place_target.path.join(relative);
                    (place_target, file, false)
                }
            };
            Some(PlannedFile {
                file,
                already_there,
                target_name: target.name,
                target_folder: target.path,
            })
        })
        .collect()
}

//! Folders by their purpose (trash, drafts, all mail), as the server marks them.

use async_imap::types::NameAttribute;
use futures_util::TryStreamExt as _;

use crate::connect::protocol_error;
use crate::error::MailError;
use crate::folder_name::FolderName;

use super::session::ImapSession;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpecialFolder {
    Trash,
    Drafts,
    Sent,
    /// Gmail's `All Mail`, where every mail is once.
    AllMail,
}

impl SpecialFolder {
    fn marks(self, attribute: &NameAttribute<'_>) -> bool {
        matches!(
            (self, attribute),
            (Self::Trash, NameAttribute::Trash)
                | (Self::Drafts, NameAttribute::Drafts)
                | (Self::Sent, NameAttribute::Sent)
                | (Self::AllMail, NameAttribute::All)
        )
    }
}

/// Every folder a mail can be in, with the purposes the server marked it for.
pub async fn list_selectable(
    session: &mut ImapSession,
) -> Result<Vec<(FolderName, Vec<SpecialFolder>)>, MailError> {
    let listed: Vec<_> = session
        .list(Some(""), Some("*"))
        .await
        .map_err(protocol_error)?
        .try_collect()
        .await
        .map_err(protocol_error)?;
    Ok(listed
        .iter()
        .filter(|name| !name.attributes().contains(&NameAttribute::NoSelect))
        .map(|name| {
            let purposes = [
                SpecialFolder::Trash,
                SpecialFolder::Drafts,
                SpecialFolder::Sent,
                SpecialFolder::AllMail,
            ]
            .into_iter()
            .filter(|purpose| name.attributes().iter().any(|mark| purpose.marks(mark)))
            .collect();
            (FolderName::from_raw(name.name()), purposes)
        })
        .collect())
}

/// The raw name of the folder the server marked for `purpose`.
pub async fn find_special_folder(
    session: &mut ImapSession,
    purpose: SpecialFolder,
) -> Result<Option<String>, MailError> {
    Ok(list_selectable(session)
        .await?
        .into_iter()
        .find(|(_name, purposes)| purposes.contains(&purpose))
        .map(|(name, _purposes)| name.raw))
}

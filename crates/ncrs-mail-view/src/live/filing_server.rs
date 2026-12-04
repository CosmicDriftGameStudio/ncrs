//! What the filing of mail asks of the server: an attachment's bytes and moving a mail on, by
//! the place the plan saw. A folder that was renumbered since then answers `Gone`.

use ncrs_config::config::MailKind;
use ncrs_filing::sorting::{MailServer, MailServerError};
use ncrs_index::{DocumentId, Index, MailPlace};
use ncrs_mail::{find_special_folder, open_session, ImapSession, MailError, SpecialFolder};

use super::actions::{block_on, secret_of};
use super::LiveSource;
use crate::source::SourceError;

fn is_current(server_validity: Option<u32>, place: &MailPlace) -> Result<(), MailServerError> {
    if server_validity == Some(place.uidvalidity) {
        Ok(())
    } else {
        Err(MailServerError::Gone)
    }
}

fn server_error(error: &MailError) -> MailServerError {
    match error {
        MailError::PasswordRejected(_)
        | MailError::LoginExpired
        | MailError::AccessDenied
        | MailError::NotConfigured
        | MailError::Unreachable(_)
        | MailError::HostNotFound(_)
        | MailError::Refused(_)
        | MailError::TimedOut => MailServerError::Unreachable(error.to_string()),
        MailError::LoginCancelled
        | MailError::Protocol(_)
        | MailError::Keychain(_)
        | MailError::Index(_) => MailServerError::Failed(error.to_string()),
    }
}

fn source_failed(error: &SourceError) -> MailServerError {
    match error {
        SourceError::NotFound => MailServerError::Gone,
        SourceError::PasswordRejected
        | SourceError::SignInExpired
        | SourceError::Unreachable { .. }
        | SourceError::NoIndex
        | SourceError::KeychainRefused
        | SourceError::Interrupted => MailServerError::Unreachable(format!("{error:?}")),
        SourceError::Failed(reason) => MailServerError::Failed(reason.clone()),
    }
}

fn index_failed(error: &ncrs_index::IndexError) -> MailServerError {
    MailServerError::Failed(error.to_string())
}

/// The mail of the index that lies at `place`.
fn document_at(index: &Index, place: &MailPlace) -> Result<Option<DocumentId>, MailServerError> {
    let found = index
        .mails_in(&place.account, &place.folder)
        .map_err(|error| index_failed(&error))?;
    Ok(found
        .into_iter()
        .find(|mail| mail.place == *place)
        .map(|mail| mail.header.id))
}

impl LiveSource {
    /// Signs in to the account of `place` and runs `act` on the session, with the folder checked
    /// against the place. For Gmail the place is the one in `All Mail`, where the uid of a label
    /// place is valid.
    fn on_place<T>(
        &self,
        place: &MailPlace,
        act: impl AsyncFnOnce(&mut ImapSession, &MailPlace) -> Result<T, MailServerError>,
    ) -> Result<T, MailServerError> {
        let account = self
            .account(&place.account)
            .map_err(|error| source_failed(&error))?;
        let index = self.index().map_err(|error| source_failed(&error))?;
        let secret = secret_of(self, account).map_err(|error| server_error(&error))?;
        let is_gmail = account.kind == MailKind::Gmail;
        let siblings = match document_at(&index, place)? {
            Some(mail) if is_gmail => index
                .mail_places(mail)
                .map_err(|error| index_failed(&error))?,
            _ => Vec::new(),
        };
        block_on(async {
            let mut session = open_session(account, &secret.credential())
                .await
                .map_err(|error| server_error(&error))?;
            let mut chosen = place.clone();
            if is_gmail {
                let all_mail = find_special_folder(&mut session, SpecialFolder::AllMail)
                    .await
                    .map_err(|error| server_error(&error))?;
                if let Some(found) = siblings
                    .iter()
                    .find(|sibling| Some(&sibling.folder) == all_mail.as_ref())
                {
                    chosen = found.clone();
                }
            }
            let mailbox = session
                .examine(&chosen.folder)
                .await
                .map_err(|error| MailServerError::Failed(error.to_string()))?;
            is_current(mailbox.uid_validity, &chosen)?;
            act(&mut session, &chosen).await
        })
        .map_err(|error| source_failed(&error))?
    }
}

impl MailServer for LiveSource {
    fn fetch_attachment(&self, place: &MailPlace, part: &str) -> Result<Vec<u8>, MailServerError> {
        self.on_place(place, async |session, chosen| {
            ncrs_mail::fetch_attachment(session, chosen, part)
                .await
                .map_err(|error| server_error(&error))
        })
    }

    fn move_mail(
        &self,
        place: &MailPlace,
        to_folder: &str,
    ) -> Result<Option<MailPlace>, MailServerError> {
        self.on_place(place, async |session, chosen| {
            ncrs_mail::move_to(session, &chosen.folder, chosen.uid, to_folder)
                .await
                .map_err(|error| server_error(&error))
        })?;
        // As `move_to` of the tab does: the mail left the folder, so the next sync must not see
        // it there as gone and somewhere else as new.
        let index = self.index().map_err(|error| source_failed(&error))?;
        if let Some(mail) = document_at(&index, place)? {
            let places = index
                .mail_places(mail)
                .map_err(|error| index_failed(&error))?;
            for left in places
                .iter()
                .filter(|found| found.account == place.account && found.folder == place.folder)
            {
                index
                    .remove_location(mail, left)
                    .map_err(|error| index_failed(&error))?;
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(validity: u32) -> MailPlace {
        MailPlace {
            account: "a".to_owned(),
            folder: "INBOX".to_owned(),
            uidvalidity: validity,
            uid: 7,
        }
    }

    #[test]
    fn a_renumbered_folder_is_gone() {
        assert_eq!(is_current(Some(5), &place(5)), Ok(()));
        assert_eq!(is_current(Some(6), &place(5)), Err(MailServerError::Gone));
        assert_eq!(is_current(None, &place(5)), Err(MailServerError::Gone));
    }
}

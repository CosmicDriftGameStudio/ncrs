//! Reads the attachments of one mail again from the server: the index then holds what the
//! server holds now, and a new plan replaces the old one for the mail.

use ncrs_index::{DocumentId, MailPlace};
use ncrs_intake::{hash_path, ChainReading};

use super::run::Staging;
use super::{MailServer, MailServerError};
use crate::sorting::access::{text, SortingAccess};

/// Fetches every attachment of `mail` at `place` and writes hash and text into the index again.
/// Returns how many attachments were read. Nothing is filed.
pub fn reread_mail(
    access: &SortingAccess,
    server: &dyn MailServer,
    place: &MailPlace,
    mail: DocumentId,
) -> Result<usize, String> {
    let _work = access.index_work.begin();
    let attachments = access.with_index(|index| index.attachments_of(mail).map_err(text))?;
    let mut staging = Staging::new()?;
    let mut read = 0;
    for attachment in attachments {
        let bytes = server
            .fetch_attachment(place, &attachment.part)
            .map_err(|err| match err {
                MailServerError::Gone => "the mail is gone from the server".to_owned(),
                other => other.to_string(),
            })?;
        let hash = hash_path(&staging.put(&bytes)?).map_err(text)?;
        let digits: String = hash.0.iter().map(|byte| format!("{byte:02x}")).collect();
        let name = match attachment.file_name.rsplit_once('.') {
            Some((_, extension))
                if !extension.is_empty()
                    && extension.chars().all(|c| c.is_ascii_alphanumeric()) =>
            {
                format!("{digits}.{extension}")
            }
            _ => digits,
        };
        let content = match access.text_chain.read_bytes(&name, &bytes) {
            Ok(ChainReading::Text(found)) => found,
            Ok(ChainReading::NoText { .. }) | Err(_) => String::new(),
        };
        let size = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        access.with_index_mut(|index| {
            index
                .link_attachment(
                    mail,
                    &attachment.part,
                    &attachment.file_name,
                    &hash,
                    size,
                    &content,
                )
                .map(|_| ())
                .map_err(text)
        })?;
        read += 1;
    }
    Ok(read)
}

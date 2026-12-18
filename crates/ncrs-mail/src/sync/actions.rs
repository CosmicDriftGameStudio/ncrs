//! What the user does to a mail on the server. The caller names the place of the mail; for a Gmail
//! account that is the place in `All Mail`, because the uid of a label place is the one of
//! `All Mail`.

use std::time::Duration;

use futures_util::TryStreamExt as _;
use ncrs_index::MailPlace;

use crate::error::MailError;

use super::command;
use super::folder::SILENCE;
use super::read_mail::part_bytes;
use super::session::ImapSession;
use super::special::{find_special_folder, SpecialFolder};

/// A whole mail comes down in one answer, so this is not the silence of a single message.
const FETCH_ATTACHMENT_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// An upload of a big message takes longer than a command that only talks.
const APPEND_TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// Selects the folder of `place` and refuses when the server renumbered it since the place was
/// read: the uid then names another mail.
async fn select_current(session: &mut ImapSession, place: &MailPlace) -> Result<(), MailError> {
    let mailbox = command(SILENCE, session.select(&place.folder)).await?;
    if mailbox.uid_validity != Some(place.uidvalidity) {
        return Err(MailError::Protocol(
            "the folder was renumbered since the mail was read".to_owned(),
        ));
    }
    Ok(())
}

pub async fn mark_seen(session: &mut ImapSession, place: &MailPlace) -> Result<(), MailError> {
    select_current(session, place).await?;
    store_flags(session, place.uid, "+FLAGS (\\Seen)").await
}

/// `MOVE` where the server has it, else a copy, a `\Deleted` mark and an expunge.
pub async fn move_to(
    session: &mut ImapSession,
    place: &MailPlace,
    to_folder: &str,
) -> Result<(), MailError> {
    select_current(session, place).await?;
    move_selected(session, place.uid, to_folder).await
}

/// Moves a Gmail mail that was acted on in the label `source_folder`, which is the server's own
/// name of it (what `SELECT` takes, not the shown name). The uid is the one in `All Mail`, and a
/// move out of `All Mail` only adds the label of `to_folder`: the label the user acted in stays,
/// so the mail would come back into that folder with the next label refresh. The label goes first:
/// after the move the uid is gone from `All Mail`, so a failing `STORE` would report a failure
/// for a mail that has moved.
pub async fn move_leaving_label(
    session: &mut ImapSession,
    place: &MailPlace,
    source_folder: &str,
    to_folder: &str,
) -> Result<(), MailError> {
    select_current(session, place).await?;
    let Some(label) = label_to_drop(&place.folder, source_folder, to_folder) else {
        return move_selected(session, place.uid, to_folder).await;
    };
    store_flags(session, place.uid, &format!("-X-GM-LABELS ({label})")).await?;
    if let Err(moved) = move_selected(session, place.uid, to_folder).await {
        // Best effort: the mail did not move, so it must keep the label it had.
        let _ignored = store_flags(session, place.uid, &format!("+X-GM-LABELS ({label})")).await;
        return Err(moved);
    }
    Ok(())
}

/// Prefixes of Gmail's system folders; a user label like `[Team] Invoices` is a normal label.
const GMAIL_SYSTEM_PREFIXES: [&str; 2] = ["[Gmail]/", "[Google Mail]/"];

/// The `X-GM-LABELS` argument of the label a move has to take off, `None` when there is none:
/// the mail was acted on in `All Mail` itself, goes to the same folder, the folder is a
/// Gmail system folder (`[Gmail]/…`), which is no label to remove, or its name holds a control
/// character, which must never end up in a command line.
fn label_to_drop(all_mail: &str, source_folder: &str, to_folder: &str) -> Option<String> {
    if source_folder == all_mail
        || source_folder == to_folder
        || GMAIL_SYSTEM_PREFIXES
            .iter()
            .any(|prefix| source_folder.starts_with(prefix))
        || source_folder.chars().any(char::is_control)
    {
        return None;
    }
    if source_folder.eq_ignore_ascii_case("INBOX") {
        return Some("\\Inbox".to_owned());
    }
    let escaped = source_folder.replace('\\', "\\\\").replace('"', "\\\"");
    Some(format!("\"{escaped}\""))
}

/// Moves `uid` out of the folder that is selected.
async fn move_selected(
    session: &mut ImapSession,
    uid: u32,
    to_folder: &str,
) -> Result<(), MailError> {
    let capabilities = command(SILENCE, session.capabilities()).await?;
    let has_move = capabilities.has_str("MOVE");
    let has_uid_expunge = capabilities.has_str("UIDPLUS");
    let uid_text = uid.to_string();
    if has_move {
        return command(SILENCE, session.uid_mv(&uid_text, to_folder)).await;
    }
    command(SILENCE, session.uid_copy(&uid_text, to_folder)).await?;
    delete_selected(session, uid, has_uid_expunge).await
}

/// Marks `uid` of the selected folder deleted and, where the server can name the uid, expunges it.
async fn delete_selected(
    session: &mut ImapSession,
    uid: u32,
    has_uid_expunge: bool,
) -> Result<(), MailError> {
    store_flags(session, uid, "+FLAGS (\\Deleted)").await?;
    // A plain EXPUNGE would also remove every mail another client flagged as deleted in this
    // folder; without UIDPLUS the original stays flagged until the user's mail program expunges.
    if has_uid_expunge {
        let _gone: Vec<_> = command(SILENCE, async {
            session
                .uid_expunge(uid.to_string())
                .await?
                .try_collect()
                .await
        })
        .await?;
    }
    Ok(())
}

/// Moves the mail to the folder the server marks as trash.
pub async fn to_trash(session: &mut ImapSession, place: &MailPlace) -> Result<(), MailError> {
    let trash = find_special_folder(session, SpecialFolder::Trash)
        .await?
        .ok_or_else(|| MailError::Protocol("the server has no trash folder".to_owned()))?;
    move_to(session, place, &trash).await
}

/// A draft on the server: found again by the Message-ID the message was written with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftRef {
    pub folder: String,
    /// Without the angle brackets.
    pub message_id: String,
}

/// Saves `raw`, written with `message_id`, as a draft and then removes the draft `replaces` that
/// an earlier save of the same mail left, so one mail keeps one draft. A draft that cannot be
/// removed stays; the new one is saved either way.
pub async fn replace_draft(
    session: &mut ImapSession,
    raw: &[u8],
    message_id: &str,
    replaces: Option<&DraftRef>,
) -> Result<DraftRef, MailError> {
    let folder = append_draft(session, raw).await?;
    if let Some(old) = replaces {
        let _kept = delete_by_message_id(session, &old.folder, &old.message_id).await;
    }
    Ok(DraftRef {
        folder,
        message_id: message_id.to_owned(),
    })
}

/// Removes the mail with this Message-ID from `folder`; a mail that is not there is done.
pub async fn delete_by_message_id(
    session: &mut ImapSession,
    folder: &str,
    message_id: &str,
) -> Result<(), MailError> {
    let Some(uid) = find_uid_by_message_id(session, folder, message_id).await? else {
        return Ok(());
    };
    let capabilities = command(SILENCE, session.capabilities()).await?;
    delete_selected(session, uid, capabilities.has_str("UIDPLUS")).await
}

/// Saves `raw` (an RFC 822 message) as a draft in the folder the server marks for drafts; returns
/// that folder.
pub async fn append_draft(session: &mut ImapSession, raw: &[u8]) -> Result<String, MailError> {
    let drafts = find_special_folder(session, SpecialFolder::Drafts)
        .await?
        .ok_or_else(|| MailError::Protocol("the server has no drafts folder".to_owned()))?;
    command(
        APPEND_TIMEOUT,
        session.append(&drafts, Some("(\\Draft \\Seen)"), None, raw),
    )
    .await?;
    Ok(drafts)
}

/// Files a sent message in the folder the server marks as sent, as read; returns that folder.
pub async fn append_sent(session: &mut ImapSession, raw: &[u8]) -> Result<String, MailError> {
    let sent = find_special_folder(session, SpecialFolder::Sent)
        .await?
        .ok_or_else(|| MailError::Protocol("the server has no sent folder".to_owned()))?;
    command(
        APPEND_TIMEOUT,
        session.append(&sent, Some("(\\Seen)"), None, raw),
    )
    .await?;
    Ok(sent)
}

/// The bytes of one attachment, fetched from the server when it is needed. `part` is the part
/// number the index holds for the attachment.
pub async fn fetch_attachment(
    session: &mut ImapSession,
    place: &MailPlace,
    part: &str,
) -> Result<Vec<u8>, MailError> {
    let mailbox = command(SILENCE, session.examine(&place.folder)).await?;
    if mailbox.uid_validity != Some(place.uidvalidity) {
        return Err(MailError::Protocol(
            "the folder was renumbered since the mail was read".to_owned(),
        ));
    }
    let fetches: Vec<_> = command(FETCH_ATTACHMENT_TIMEOUT, async {
        session
            .uid_fetch(place.uid.to_string(), "(UID BODY.PEEK[])")
            .await?
            .try_collect()
            .await
    })
    .await?;
    fetches
        .iter()
        .find_map(|fetch| fetch.body())
        .and_then(|raw| part_bytes(raw, part))
        .ok_or_else(|| MailError::Protocol("the server has no such attachment".to_owned()))
}

async fn store_flags(session: &mut ImapSession, uid: u32, change: &str) -> Result<(), MailError> {
    let _changed: Vec<_> = command(SILENCE, async {
        session
            .uid_store(uid.to_string(), change)
            .await?
            .try_collect()
            .await
    })
    .await?;
    Ok(())
}

/// The uid the mail with this Message-ID has in `folder`; `None` when it is not there.
pub async fn find_uid_by_message_id(
    session: &mut ImapSession,
    folder: &str,
    message_id: &str,
) -> Result<Option<u32>, MailError> {
    command(SILENCE, session.select(folder)).await?;
    search_selected(session, message_id).await
}

/// The place the mail with this Message-ID has in `folder` of `account`, with the validity the
/// server has for the folder now; `None` when it is not there. This is how the place after a
/// move is found when the move does not report the new uid.
pub async fn find_place_by_message_id(
    session: &mut ImapSession,
    account: &str,
    folder: &str,
    message_id: &str,
) -> Result<Option<MailPlace>, MailError> {
    let mailbox = command(SILENCE, session.select(folder)).await?;
    let Some(uidvalidity) = mailbox.uid_validity else {
        return Ok(None);
    };
    let found = search_selected(session, message_id).await?;
    Ok(found.map(|uid| MailPlace {
        account: account.to_owned(),
        folder: folder.to_owned(),
        uidvalidity,
        uid,
    }))
}

async fn search_selected(
    session: &mut ImapSession,
    message_id: &str,
) -> Result<Option<u32>, MailError> {
    let clean: String = message_id
        .chars()
        .filter(|character| !character.is_control())
        .collect::<String>()
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    let found = command(
        SILENCE,
        session.uid_search(format!("HEADER Message-ID \"{clean}\"")),
    )
    .await?;
    Ok(found.into_iter().max())
}

/// Moves the mail with this Message-ID from `from_folder` back to `to_folder`. A server with
/// UIDPLUS names the new uid after a move, but not every move path reports it; the search by
/// Message-ID works the same for all of them.
pub async fn restore(
    session: &mut ImapSession,
    from_folder: &str,
    message_id: &str,
    to_folder: &str,
) -> Result<(), MailError> {
    let uid = find_uid_by_message_id(session, from_folder, message_id)
        .await?
        .ok_or_else(|| MailError::Protocol("the mail is not in that folder any more".to_owned()))?;
    // The uid was just found in the folder that is selected now, so there is no older
    // uidvalidity to compare with.
    move_selected(session, uid, to_folder).await
}

/// The folder the server marks as trash.
pub async fn trash_folder(session: &mut ImapSession) -> Result<String, MailError> {
    find_special_folder(session, SpecialFolder::Trash)
        .await?
        .ok_or_else(|| MailError::Protocol("the server has no trash folder".to_owned()))
}

#[cfg(test)]
mod tests {
    use super::label_to_drop;

    const ALL_MAIL: &str = "[Gmail]/All Mail";

    #[test]
    fn a_folder_name_with_a_control_character_is_never_put_into_a_command() {
        for name in ["Ab\r\nc", "Ab\nc", "A\0b", "A\x7fb"] {
            assert_eq!(label_to_drop(ALL_MAIL, name, "Archive"), None, "{name:?}");
        }
    }

    #[test]
    fn the_inbox_is_taken_off_by_its_system_label() {
        assert_eq!(
            label_to_drop(ALL_MAIL, "INBOX", "Rechnungen"),
            Some("\\Inbox".to_owned())
        );
    }

    #[test]
    fn a_user_label_is_quoted_and_escaped() {
        assert_eq!(
            label_to_drop(ALL_MAIL, "Kunden/Mueller", "INBOX"),
            Some("\"Kunden/Mueller\"".to_owned())
        );
        assert_eq!(
            label_to_drop(ALL_MAIL, "a\"b\\c", "INBOX"),
            Some("\"a\\\"b\\\\c\"".to_owned())
        );
    }

    #[test]
    fn a_user_label_starting_with_a_bracket_is_still_a_label() {
        assert_eq!(
            label_to_drop(ALL_MAIL, "[Team] Rechnungen", "INBOX"),
            Some("\"[Team] Rechnungen\"".to_owned())
        );
        assert_eq!(
            label_to_drop(ALL_MAIL, "[Imap]/Archiv", "INBOX"),
            Some("\"[Imap]/Archiv\"".to_owned())
        );
        assert_eq!(label_to_drop(ALL_MAIL, "[Google Mail]/Sent", "INBOX"), None);
    }

    #[test]
    fn nothing_is_taken_off_where_the_mail_stays_or_no_label_exists() {
        assert_eq!(label_to_drop(ALL_MAIL, ALL_MAIL, "INBOX"), None);
        assert_eq!(label_to_drop(ALL_MAIL, "Rechnungen", "Rechnungen"), None);
        assert_eq!(label_to_drop(ALL_MAIL, "[Gmail]/Sent Mail", "INBOX"), None);
    }
}

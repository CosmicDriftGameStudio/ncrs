//! The list, the counts and the text of a mail, read from the index.

use std::time::SystemTime;

use ncrs_config::config::MailAccount;
use ncrs_index::{DocumentId, Index, IndexError, MailHeader};
use ncrs_mail::decode_mailbox_name;

use crate::source::{AccountState, AttachmentItem, MailBody, MailItem, Mailbox, SourceError};

const INBOX: &str = "INBOX";

fn failed(error: IndexError) -> SourceError {
    SourceError::Failed(error.to_string())
}

fn has_flag(flags: &str, flag: &str) -> bool {
    flags.split_whitespace().any(|set| set == flag)
}

pub fn is_inbox(folder: &str) -> bool {
    folder.eq_ignore_ascii_case(INBOX)
}

pub fn folders_of(account: &MailAccount) -> Vec<String> {
    if account.folders.is_empty() {
        vec![INBOX.to_owned()]
    } else {
        account.folders.clone()
    }
}

pub fn mailboxes(accounts: &[MailAccount], index: &Index) -> Result<Vec<Mailbox>, SourceError> {
    let mut boxes = Vec::new();
    for account in accounts {
        for folder in folders_of(account) {
            let mails = index.mails_in(&account.id, &folder).map_err(failed)?;
            let alive = mails.iter().filter(|mail| mail.header.gone_since.is_none());
            let (total, unread) = alive.fold((0, 0), |(total, unread), mail| {
                (
                    total + 1,
                    unread + usize::from(!has_flag(&mail.header.flags, "\\Seen")),
                )
            });
            boxes.push(Mailbox {
                account: account.id.clone(),
                account_label: account.name.clone(),
                address: account.address.clone(),
                folder_label: decode_mailbox_name(&folder),
                is_inbox: is_inbox(&folder),
                folder,
                total,
                unread,
                state: AccountState::Ready,
            });
        }
    }
    Ok(boxes)
}

pub fn list(
    account: &MailAccount,
    folder: &str,
    index: &Index,
) -> Result<Vec<MailItem>, SourceError> {
    index
        .mails_in(&account.id, folder)
        .map_err(failed)?
        .into_iter()
        .map(|mail| {
            let header = mail.header;
            let attachments = index.attachments_of(header.id).map_err(failed)?.len();
            Ok(MailItem {
                id: header.id,
                account: account.id.clone(),
                account_label: account.name.clone(),
                folder: folder.to_owned(),
                unread: !has_flag(&header.flags, "\\Seen"),
                answered: has_flag(&header.flags, "\\Answered"),
                attachments: u32::try_from(attachments).unwrap_or(u32::MAX),
                gone_since: header.gone_since.map(SystemTime::from),
                sent_at: header.sent_at.map(SystemTime::from),
                sender: header.sender,
                subject: header.subject,
                detail: String::new(),
                status: None,
            })
        })
        .collect()
}

/// The text of a mail without the subject and sender lines the index put in front of it for the
/// search.
fn body_text(stored: &str) -> String {
    let mut parts = stored.splitn(4, '\n');
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(_), Some(_), Some(""), Some(text)) => text.to_owned(),
        _ => stored.to_owned(),
    }
}

fn header_of(index: &Index, mail: DocumentId) -> Result<MailHeader, SourceError> {
    for place in index.mail_places(mail).map_err(failed)? {
        let listed = index
            .mails_in(&place.account, &place.folder)
            .map_err(failed)?
            .into_iter()
            .find(|candidate| candidate.header.id == mail);
        if let Some(entry) = listed {
            return Ok(entry.header);
        }
    }
    Err(SourceError::NotFound)
}

pub fn read(index: &Index, mail: DocumentId) -> Result<MailBody, SourceError> {
    let header = header_of(index, mail)?;
    let text = index
        .document_text(mail)
        .map_err(failed)?
        .map(|stored| body_text(&stored))
        .unwrap_or_default();
    let attachments = index
        .attachments_of(mail)
        .map_err(failed)?
        .into_iter()
        .map(|attachment| AttachmentItem {
            part: attachment.part,
            file_name: attachment.file_name,
            size: attachment.size,
            problem: None,
            filed_as: None,
        })
        .collect();
    Ok(MailBody {
        id: mail,
        from: header.sender,
        to: header.recipients,
        text,
        attachments,
        message_id: header.message_id,
        references: Vec::new(),
        sent_at: header.sent_at.map(SystemTime::from),
    })
}

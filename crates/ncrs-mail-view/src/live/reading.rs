//! The list, the counts and the text of a mail, read from the index.

use std::time::SystemTime;

use ncrs_config::config::{MailAccount, MailKind};
use ncrs_i18n::Language;
use ncrs_index::{DocumentId, Index, IndexError, MailHeader};

use ncrs_ui_kit::format::amount_shown;
use ncrs_ui_kit::hermes_state::HermesFileState;

use super::filing_facts::{earlier_from, filing_of, state_of};
use super::second_line::{second_line, SecondLine};
use crate::source::{AccountState, AttachmentItem, MailBody, MailItem, Mailbox, SourceError};
use crate::texts::folder_name_shown;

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

/// The folders of the account by the server's name, which is what the index keeps mail under.
/// The config may name a folder by its shown name; the saved folder list says which it is.
pub fn folders_of(account: &MailAccount, index: &Index) -> Result<Vec<String>, SourceError> {
    if account.folders.is_empty() {
        return Ok(vec![INBOX.to_owned()]);
    }
    let saved = index.mail_server_folders(&account.id).map_err(failed)?;
    let mut folders: Vec<String> = Vec::new();
    for wanted in &account.folders {
        let raw = server_name_of(&saved, wanted);
        if !folders.contains(&raw) {
            folders.push(raw);
        }
    }
    Ok(folders)
}

/// The server name wins over a shown name: a folder can be called like another folder's shown
/// name, and the server name is what the index keeps mail under.
fn server_name_of(saved: &[(String, String)], wanted: &str) -> String {
    saved
        .iter()
        .find(|(raw, _shown)| raw == wanted)
        .or_else(|| saved.iter().find(|(_raw, shown)| shown == wanted))
        .map_or_else(|| wanted.to_owned(), |(raw, _shown)| raw.clone())
}

fn provider_name(kind: MailKind) -> &'static str {
    match kind {
        MailKind::Outlook => "Outlook",
        MailKind::Gmail => "Gmail",
        MailKind::Imap => "IMAP",
    }
}

pub fn mailboxes(
    accounts: &[MailAccount],
    index: &Index,
    lang: Language,
) -> Result<Vec<Mailbox>, SourceError> {
    let mut boxes = Vec::new();
    for account in accounts {
        for folder in folders_of(account, index)? {
            let (total, unread) = index.mail_counts(&account.id, &folder).map_err(failed)?;
            boxes.push(Mailbox {
                account: account.id.clone(),
                account_label: account.name.clone(),
                address: account.address.clone(),
                provider: provider_name(account.kind).to_owned(),
                folder_label: folder_name_shown(&folder, lang),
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
    home: &std::path::Path,
    lang: Language,
) -> Result<Vec<MailItem>, SourceError> {
    let counts = index
        .attachment_counts_in(&account.id, folder)
        .map_err(failed)?;
    index
        .mails_in(&account.id, folder)
        .map_err(failed)?
        .into_iter()
        .map(|mail| {
            let header = mail.header;
            let attachments = counts.get(&header.id).copied().unwrap_or(0);
            // Only a mail with attachments can have a filed copy: the others cost no query.
            let (status, detail) = if attachments == 0 {
                (None, String::new())
            } else {
                filed_line(index, header.id, account, home, lang)?
            };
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
                note: String::new(),
                detail,
                status,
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
    index
        .mail_header(mail)
        .map_err(failed)?
        .ok_or(SourceError::NotFound)
}

/// Headers and text as the index keeps them: no raw message is stored, so this is what can be
/// shown of the source.
fn source_text_of(header: &MailHeader, text: &str) -> String {
    let mut lines = vec![
        format!("From: {}", header.sender),
        format!("To: {}", header.recipients),
        format!("Subject: {}", header.subject),
    ];
    if let Some(sent) = header.sent_at {
        lines.push(format!("Date: {}", sent.to_rfc2822()));
    }
    if let Some(id) = &header.message_id {
        lines.push(format!("Message-ID: {id}"));
    }
    format!("{}\n\n{text}", lines.join("\n"))
}

pub fn read(index: &Index, mail: DocumentId, lang: Language) -> Result<MailBody, SourceError> {
    let header = header_of(index, mail)?;
    let text = index
        .document_text(mail)
        .map_err(failed)?
        .map(|stored| body_text(&stored))
        .unwrap_or_default();
    let mut attachments = Vec::new();
    for attachment in index.attachments_of(mail).map_err(failed)? {
        let filed = index
            .filed_copy_of_attachment(attachment.document)
            .map_err(failed)?;
        attachments.push(AttachmentItem {
            part: attachment.part,
            file_name: attachment.file_name,
            size: attachment.size,
            problem: None,
            filed_state: filed.as_ref().and_then(|file| state_of(file.status)),
            filed_as: filed.map(|file| file.path),
        });
    }
    let filing = filing_of(index, mail, lang)?;
    let earlier = earlier_from(index, &header)?;
    let source_text = source_text_of(&header, &text);
    Ok(MailBody {
        id: mail,
        from: header.sender,
        to: header.recipients,
        text,
        attachments,
        message_id: header.message_id,
        references: header.references.clone().unwrap_or_default(),
        sent_at: header.sent_at.map(SystemTime::from),
        filing,
        earlier,
        source_text,
        // The live source reads plain text only; remote images need an HTML view, which does not
        // exist yet, so the allow-images flow has nothing to report here.
        remote_images: 0,
    })
}

/// What the list says about a mail that has filed attachments: the state of the first filed copy
/// and the line under the state word, with the home folder written as "~".
fn filed_line(
    index: &Index,
    mail: DocumentId,
    account: &MailAccount,
    home: &std::path::Path,
    lang: Language,
) -> Result<(Option<HermesFileState>, String), SourceError> {
    for attachment in index.attachments_of(mail).map_err(failed)? {
        let Some(copy) = index
            .filed_copy_of_attachment(attachment.document)
            .map_err(failed)?
        else {
            continue;
        };
        let run = index.latest_filing_run_of_mail(mail).map_err(failed)?;
        let moved_to = run
            .as_ref()
            .map(|found| folder_name_shown(&found.to_folder, lang));
        let line = second_line(
            &SecondLine {
                recognized: [
                    copy.fields
                        .kind
                        .as_deref()
                        .map(|kind| lang.kind_label(index.kinds(), kind).into_owned()),
                    copy.fields
                        .amount
                        .as_ref()
                        .map(|amount| amount_shown(amount, lang)),
                ]
                .into_iter()
                .flatten()
                .collect(),
                rule_name: run.as_ref().and_then(|found| found.rule_name.as_deref()),
                file: &copy.path,
                mail_moved_to: moved_to
                    .as_deref()
                    .map(|folder| (account.name.as_str(), folder)),
            },
            home,
            lang,
        );
        return Ok((state_of(copy.status), line));
    }
    Ok((None, String::new()))
}

#[cfg(test)]
mod tests {
    use super::server_name_of;

    fn saved() -> Vec<(String, String)> {
        vec![
            ("Archiv".to_owned(), "Alt".to_owned()),
            ("Neu".to_owned(), "Archiv".to_owned()),
        ]
    }

    #[test]
    fn the_server_name_wins_when_another_folder_is_shown_under_it() {
        assert_eq!(server_name_of(&saved(), "Archiv"), "Archiv");
    }

    #[test]
    fn the_shown_name_is_the_fallback() {
        assert_eq!(server_name_of(&saved(), "Alt"), "Archiv");
    }

    #[test]
    fn an_unknown_name_stays_as_it_is() {
        assert_eq!(server_name_of(&saved(), "Sonst"), "Sonst");
    }
}

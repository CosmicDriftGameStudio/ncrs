//! Putting one fetched mail, and the text of its attachments, into the index.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use ncrs_config::config::MailAccount;
use ncrs_index::{Index, MailPlace, NewMail};
use ncrs_intake::{ChainReading, TextChain};

use crate::error::MailError;

use super::read_mail::{attachments_of, hash_of, parse_mail, read_name, truncated};
use super::{index_error, AttachmentFailure, SyncReport};

/// What the server lists for a mail without its body.
pub struct Listed {
    pub uid: u32,
    /// The flags that are kept: `\Seen \Answered \Flagged \Draft`, separated by spaces.
    pub flags: String,
    /// `RFC822.SIZE`: what the whole mail takes when it is fetched.
    pub size: u64,
    /// Gmail only: the folders the labels stand for.
    pub labels: Vec<String>,
}

pub struct Body<'a> {
    pub uid: u32,
    pub received: Option<DateTime<Utc>>,
    pub raw: &'a [u8],
}

pub struct StoreContext<'a> {
    pub account: &'a MailAccount,
    pub folder: &'a str,
    pub validity: u32,
    pub gmail: bool,
    pub now: DateTime<Utc>,
    pub text_chain: &'a Arc<TextChain>,
}

impl StoreContext<'_> {
    pub(super) fn place(&self, folder: &str, uid: u32) -> MailPlace {
        MailPlace {
            account: self.account.id.clone(),
            folder: folder.to_owned(),
            uidvalidity: self.validity,
            uid,
        }
    }
}

pub async fn store_mail(
    index: &mut Index,
    context: &StoreContext<'_>,
    entry: &Listed,
    body: &Body<'_>,
    report: &mut SyncReport,
) -> Result<(), MailError> {
    let Some(parsed) = parse_mail(body.raw) else {
        report.unreadable += 1;
        return Ok(());
    };
    let hash = hash_of(body.raw);
    let received_at = body.received.or(parsed.sent_at).unwrap_or(context.now);
    let inserted = index
        .insert_mail(&NewMail {
            hash,
            place: context.place(context.folder, entry.uid),
            message_id: parsed.message_id,
            references: parsed.references,
            sender: parsed.sender,
            recipients: parsed.recipients,
            subject: parsed.subject,
            sent_at: parsed.sent_at,
            flags: entry.flags.clone(),
            received_at,
            text: parsed.text,
        })
        .map_err(index_error)?;
    if context.gmail {
        for label in &entry.labels {
            index
                .add_location(inserted.id, &context.place(label, entry.uid))
                .map_err(index_error)?;
        }
    }
    if !inserted.is_new {
        report.known += 1;
        return Ok(());
    }
    report.added += 1;
    if context.account.skip_attachments {
        return Ok(());
    }
    for attachment in attachments_of(body.raw) {
        let attachment_hash = hash_of(&attachment.bytes);
        let attachment_len = attachment.bytes.len() as u64;
        let (text, failure) = read_attachment(
            context.text_chain,
            &read_name(&attachment_hash, &attachment.file_name),
            attachment.bytes,
        )
        .await;
        index
            .link_attachment(
                inserted.id,
                &attachment.part,
                &attachment.file_name,
                &attachment_hash,
                attachment_len,
                &text,
            )
            .map_err(index_error)?;
        if let Some(reason) = failure {
            report.attachment_failures.push(AttachmentFailure {
                mail: inserted.id,
                file_name: attachment.file_name,
                reason,
            });
        }
    }
    Ok(())
}

/// The text of the attachment, and why there is none when reading failed. Runs on the blocking
/// pool: PDF and OCR take their time.
async fn read_attachment(
    chain: &Arc<TextChain>,
    name: &str,
    bytes: Vec<u8>,
) -> (String, Option<String>) {
    let owned_chain = Arc::clone(chain);
    let owned_name = name.to_owned();
    let read =
        tokio::task::spawn_blocking(move || owned_chain.read_bytes(&owned_name, &bytes)).await;
    match read {
        Ok(Ok(ChainReading::Text(text))) => (truncated(text), None),
        Ok(Ok(ChainReading::NoText { .. })) => (String::new(), None),
        Ok(Err(error)) => (String::new(), Some(error.to_string())),
        Err(_stopped) => (
            String::new(),
            Some("the reading of the attachment was cut off".to_owned()),
        ),
    }
}

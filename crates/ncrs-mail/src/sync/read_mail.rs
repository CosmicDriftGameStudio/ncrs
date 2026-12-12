//! A raw message as the fields the index keeps. No HTML is kept: the text body is the readable
//! text of the message.

use std::fmt::Write as _;

use chrono::{DateTime, Utc};
use ncrs_index::ContentHash;
use ncrs_intake::MAX_TEXT_BYTES;
use sha2::{Digest as _, Sha256};

use mail_parser::{AddressList, Mailbox, MessageParser};

pub struct ParsedMail {
    pub message_id: Option<String>,
    /// The ids of the References header, oldest first. Without that header, the In-Reply-To id
    /// when it names exactly one mail (RFC 5322 3.6.4); empty otherwise.
    pub references: Vec<String>,
    pub sender: String,
    pub recipients: String,
    pub subject: String,
    pub sent_at: Option<DateTime<Utc>>,
    pub text: String,
}

pub struct ParsedAttachment {
    /// The part number in the message, stable for the same bytes of the message.
    pub part: String,
    pub file_name: String,
    pub bytes: Vec<u8>,
}

const UNNAMED_ATTACHMENT: &str = "attachment";

pub fn hash_of(bytes: &[u8]) -> ContentHash {
    ContentHash(Sha256::digest(bytes).into())
}

pub fn parse_mail(raw: &[u8]) -> Option<ParsedMail> {
    let message = MessageParser::new().parse(raw)?;
    let recipients = [message.to(), message.cc()]
        .into_iter()
        .map(format_addresses)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    let text = message
        .body_text(0)
        .map(|body| truncated(body.into_owned()))
        .unwrap_or_default();
    Some(ParsedMail {
        message_id: message.message_id().map(str::to_owned),
        references: references_of(&message),
        sender: format_addresses(message.from()),
        recipients,
        subject: message.subject().unwrap_or_default().to_owned(),
        sent_at: message
            .date()
            .and_then(|date| DateTime::from_timestamp(date.to_timestamp(), 0)),
        text,
    })
}

fn references_of(message: &mail_parser::Message<'_>) -> Vec<String> {
    let references: Vec<String> = message
        .references()
        .map(|ids| ids.iter().map(str::to_owned).collect())
        .unwrap_or_default();
    if !references.is_empty() {
        return references;
    }
    let parents: Vec<&str> = message
        .in_reply_to()
        .map(|ids| ids.iter().collect())
        .unwrap_or_default();
    match parents.as_slice() {
        [only] => vec![(*only).to_owned()],
        _ => Vec::new(),
    }
}

/// The References chain out of the header lines a `HEADER.FIELDS (REFERENCES IN-REPLY-TO)` fetch
/// returns.
pub fn references_in_header(header: &[u8]) -> Vec<String> {
    MessageParser::new()
        .parse_headers(header)
        .map(|message| references_of(&message))
        .unwrap_or_default()
}

pub fn attachments_of(raw: &[u8]) -> Vec<ParsedAttachment> {
    let Some(message) = MessageParser::new().parse(raw) else {
        return Vec::new();
    };
    message
        .attachments()
        .map(|part| ParsedAttachment {
            part: part.id().to_string(),
            file_name: part
                .attachment_name()
                .unwrap_or(UNNAMED_ATTACHMENT)
                .to_owned(),
            bytes: part.decoded().into_owned(),
        })
        .collect()
}

/// The decoded bytes of one part, for fetching an attachment again.
pub fn part_bytes(raw: &[u8], part: &str) -> Option<Vec<u8>> {
    let id: u32 = part.parse().ok()?;
    let message = MessageParser::new().parse(raw)?;
    message.part(id).map(|found| found.decoded().into_owned())
}

/// The name the text chain reads an attachment under: the same bytes always get the same name, and
/// the extension picks the kind.
pub fn read_name(hash: &ContentHash, file_name: &str) -> String {
    let mut digits = String::with_capacity(hash.0.len() * 2);
    for byte in hash.0 {
        // Writing to a String does not fail.
        let _written = write!(digits, "{byte:02x}");
    }
    match file_name.rsplit_once('.') {
        Some((_stem, extension))
            if !extension.is_empty() && extension.chars().all(|c| c.is_ascii_alphanumeric()) =>
        {
            format!("{digits}.{extension}")
        }
        _ => digits,
    }
}

pub fn truncated(mut text: String) -> String {
    if text.len() > MAX_TEXT_BYTES {
        let mut end = MAX_TEXT_BYTES;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
    }
    text
}

fn format_addresses(list: Option<AddressList<'_>>) -> String {
    list.map(|addresses| {
        addresses
            .mailboxes()
            .map(format_mailbox)
            .filter(|shown| !shown.is_empty())
            .collect::<Vec<_>>()
            .join(", ")
    })
    .unwrap_or_default()
}

fn format_mailbox(mailbox: Mailbox<'_>) -> String {
    match (mailbox.name(), mailbox.address()) {
        (Some(name), Some(address)) => format!("{name} <{address}>"),
        (None, Some(address)) => address.to_owned(),
        (Some(name), None) => name.to_owned(),
        (None, None) => String::new(),
    }
}

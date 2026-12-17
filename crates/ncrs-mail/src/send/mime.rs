//! The message as it goes over the wire and into the Sent or Drafts folder.

use std::path::Path;

use mail_builder::headers::address::Address as BuilderAddress;
use mail_builder::headers::content_type::ContentType;
use mail_builder::MessageBuilder;

use ncrs_config::config::MailAccount;

use crate::error::MailError;
use crate::random::{RandomSource as _, SystemRandom};

use super::{Address, Outgoing};

const OCTET_STREAM: &str = "application/octet-stream";

/// The MIME type a file name says; what it does not know is a plain byte stream.
pub(in crate::send) fn mime_type_of(file_name: &str) -> &'static str {
    let extension = Path::new(file_name)
        .extension()
        .and_then(|found| found.to_str())
        .map(str::to_ascii_lowercase);
    match extension.as_deref() {
        Some("pdf") => "application/pdf",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("png") => "image/png",
        Some("txt") => "text/plain",
        _ => OCTET_STREAM,
    }
}

fn header_addresses(addresses: &[Address]) -> BuilderAddress<'static> {
    BuilderAddress::new_list(
        addresses
            .iter()
            .map(|entry| BuilderAddress::new_address(entry.name.clone(), entry.address.clone()))
            .collect(),
    )
}

fn bare_id(id: &str) -> String {
    id.trim().trim_matches(['<', '>']).to_owned()
}

/// A Message-ID that carries the domain of the sender's address.
pub(in crate::send) fn message_id(account: &MailAccount, now: i64) -> Result<String, MailError> {
    let mut bytes: [u8; 12] = [0; 12];
    SystemRandom.fill(&mut bytes)?;
    let random: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    let domain = account
        .address
        .rsplit_once('@')
        .map_or("localhost", |(_user, domain)| domain);
    Ok(format!("{now:x}.{random}@{domain}"))
}

/// Reads the attachments from disk, so run it where blocking is fine. Bcc is not in the
/// message, only in the envelope.
pub(in crate::send) fn build(
    account: &MailAccount,
    outgoing: &Outgoing,
    now: i64,
    message_id: &str,
) -> Result<Vec<u8>, MailError> {
    let mut builder = MessageBuilder::new()
        .from(BuilderAddress::new_address(
            Some(account.name.clone()),
            account.address.clone(),
        ))
        .subject(outgoing.subject.clone())
        .date(now)
        .message_id(message_id)
        .text_body(outgoing.text.clone());
    if !outgoing.to.is_empty() {
        builder = builder.to(header_addresses(&outgoing.to));
    }
    if !outgoing.cc.is_empty() {
        builder = builder.cc(header_addresses(&outgoing.cc));
    }
    if let Some(replied) = &outgoing.in_reply_to {
        builder = builder.in_reply_to(bare_id(replied));
    }
    if !outgoing.references.is_empty() {
        let references: Vec<String> = outgoing
            .references
            .iter()
            .map(|reference| bare_id(reference))
            .collect();
        builder = builder.references(references);
    }
    for path in &outgoing.attachments {
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("attachment")
            .to_owned();
        let bytes = std::fs::read(path).map_err(|error| {
            MailError::Protocol(format!("attachment {file_name} cannot be read: {error}"))
        })?;
        builder = builder.attachment(ContentType::new(mime_type_of(&file_name)), file_name, bytes);
    }
    builder
        .write_to_vec()
        .map_err(|error| MailError::Protocol(format!("the message cannot be written: {error}")))
}

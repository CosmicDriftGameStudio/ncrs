//! Writing mail: sending, the draft and the proposals for recipients.

use ncrs_mail::{NotSent, Outgoing, SendFailure, Sent};

use super::actions::{block_on, secret_of};
use super::errors::source_error;
use super::LiveSource;
use crate::source::{AddressHint, SourceError};

const SUGGESTIONS_SHOWN: usize = 6;

fn failure_of(error: SourceError) -> SendFailure {
    match error {
        SourceError::PasswordRejected => SendFailure::PasswordRejected,
        SourceError::SignInExpired => SendFailure::SignInExpired,
        SourceError::Unreachable { host } => SendFailure::Unreachable(host),
        SourceError::NotFound => SendFailure::AccountMissing,
        SourceError::NoIndex => SendFailure::NoIndex,
        SourceError::Failed(reason) => SendFailure::Other(reason),
        SourceError::Interrupted => SendFailure::Interrupted,
        SourceError::KeychainRefused => SendFailure::Other("keychain".to_owned()),
    }
}

/// Nothing reached the server, so the draft an earlier save left there is still the one to
/// replace or remove.
fn before_the_server(error: SourceError, outgoing: &Outgoing) -> NotSent {
    NotSent {
        failure: failure_of(error),
        draft: outgoing.replaces_draft.clone(),
    }
}

/// The recipient as the sent files show it: the name of the first one, else its address.
fn first_recipient(outgoing: &Outgoing) -> Option<String> {
    outgoing.to.first().map(|address| {
        address
            .name
            .clone()
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| address.address.clone())
    })
}

fn record_sent_files(source: &LiveSource, outgoing: &Outgoing, sent: &Sent) {
    let (Some(recipient), Ok(index)) = (first_recipient(outgoing), source.index()) else {
        return;
    };
    let files: Vec<(std::path::PathBuf, String, i64)> = outgoing
        .attachments
        .iter()
        .map(|path| (path.clone(), recipient.clone(), sent.at))
        .collect();
    if files.is_empty() {
        return;
    }
    // The mail is gone; a note that could not be written must not turn it into a failure.
    let _ignored = index.record_sent_files(&outgoing.account, &files);
}

pub(in crate::live) fn send(
    source: &LiveSource,
    outgoing: &Outgoing,
    progress: &mut (dyn FnMut(u64, u64) + Send),
) -> Result<Sent, NotSent> {
    let account = source
        .account(&outgoing.account)
        .map_err(|error| before_the_server(error, outgoing))?;
    let secret = secret_of(source, account)
        .map_err(|error| before_the_server(source_error(&error, account), outgoing))?;
    let answer = block_on(ncrs_mail::send(
        account,
        &secret.credential(),
        outgoing,
        progress,
    ))
    .map_err(|error| before_the_server(error, outgoing))?;
    let sent = answer?;
    record_sent_files(source, outgoing, &sent);
    Ok(sent)
}

pub(in crate::live) fn save_draft(
    source: &LiveSource,
    outgoing: &Outgoing,
) -> Result<ncrs_mail::DraftRef, SourceError> {
    let account = source.account(&outgoing.account)?;
    let secret = secret_of(source, account).map_err(|error| source_error(&error, account))?;
    block_on(ncrs_mail::save_draft(
        account,
        &secret.credential(),
        outgoing,
    ))?
    .map_err(|error| source_error(&error, account))
}

pub(in crate::live) fn address_suggestions(
    source: &LiveSource,
    prefix: &str,
) -> Result<Vec<AddressHint>, SourceError> {
    let found = source
        .index()?
        .address_suggestions(prefix, SUGGESTIONS_SHOWN)
        .map_err(|error| SourceError::Failed(error.to_string()))?;
    Ok(found
        .into_iter()
        .map(|suggestion| AddressHint {
            name: suggestion.name.unwrap_or_default(),
            address: suggestion.address,
            mails: suggestion.mails,
        })
        .collect())
}

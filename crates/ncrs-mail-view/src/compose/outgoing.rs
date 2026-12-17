//! The mail the form stands for, as the mail backend takes it.

use ncrs_mail::{Address, Outgoing, SendFailure};

use super::addresses::{parse_lenient, parse_list, Recipient};
use super::message::Message as ComposeMessage;
use super::state::{Compose, SendFailureKind, SendResult};
use crate::message::Message;
use crate::source::MailSource;
use crate::state::State;

/// Why the form cannot be sent as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    NoRecipient,
    /// The first piece that is no address.
    Invalid(String),
}

fn addresses(parsed: Vec<Recipient>) -> Vec<Address> {
    parsed
        .into_iter()
        .map(|recipient| Address {
            name: recipient.name,
            address: recipient.address,
        })
        .collect()
}

fn recipients(text: &str, strict: bool) -> Result<Vec<Address>, Problem> {
    if strict {
        parse_list(text).map(addresses).map_err(Problem::Invalid)
    } else {
        Ok(addresses(parse_lenient(text)))
    }
}

/// The chips, then whatever is typed after them: that has to be a whole address on a send.
fn to_recipients(compose: &Compose, strict: bool) -> Result<Vec<Address>, Problem> {
    let mut found = addresses(compose.to.clone());
    found.extend(recipients(&compose.to_input, strict)?);
    Ok(found)
}

/// The text with the answered mail below it, every line of it behind "> ".
fn text_with_quote(compose: &Compose) -> String {
    let mut text = compose.text();
    if let Some(quote) = &compose.quote {
        if !text.is_empty() {
            text.push_str("\n\n");
        }
        text.push_str(&quote.header);
        for line in quote.body.lines() {
            text.push('\n');
            text.push_str(if line.is_empty() { ">" } else { "> " });
            text.push_str(line);
        }
    }
    text
}

/// `strict`: a send needs a valid recipient; a draft takes what is there.
pub fn build(compose: &Compose, strict: bool) -> Result<Outgoing, Problem> {
    let to = to_recipients(compose, strict)?;
    if strict && to.is_empty() {
        return Err(Problem::NoRecipient);
    }
    Ok(Outgoing {
        account: compose.account.clone(),
        to,
        cc: recipients(&compose.cc, strict)?,
        bcc: recipients(&compose.bcc, strict)?,
        subject: compose.subject.trim().to_owned(),
        text: text_with_quote(compose),
        attachments: compose
            .attachments
            .iter()
            .map(|file| file.path.clone())
            .collect(),
        in_reply_to: compose.in_reply_to.clone(),
        references: compose.references.clone(),
        replaces_draft: compose.draft.clone(),
    })
}

fn kind_of(failure: SendFailure) -> SendFailureKind {
    match failure {
        SendFailure::PasswordRejected => SendFailureKind::PasswordRejected,
        SendFailure::SignInExpired => SendFailureKind::SignInExpired,
        SendFailure::Unreachable(host) => SendFailureKind::Unreachable(host),
        SendFailure::TooLarge => SendFailureKind::TooLarge,
        SendFailure::Rejected(reason) => SendFailureKind::Rejected(reason),
        SendFailure::AccountMissing => SendFailureKind::AccountMissing,
        SendFailure::NoIndex => SendFailureKind::NoIndex,
        SendFailure::Interrupted => SendFailureKind::Interrupted,
        SendFailure::Other(reason) => SendFailureKind::Other(reason),
    }
}

/// Sends the mail and says how it ended. The tab runs it on a thread of its own; a test runs
/// it in place.
pub fn run_send(
    source: &dyn MailSource,
    outgoing: &Outgoing,
    mut on_progress: impl FnMut(u64, u64) + Send,
) -> Message {
    let result = match source.send(outgoing, &mut on_progress) {
        Ok(sent) => SendResult::Sent {
            at: sent.at,
            sent_folder: sent.sent_folder,
        },
        Err(refused) => SendResult::NotSent {
            failure: kind_of(refused.failure),
            draft: refused.draft,
        },
    };
    Message::Compose(ComposeMessage::SendFinished(result))
}

/// The mail that is on its way, while the form is sending.
pub fn sending(state: &State) -> Option<Outgoing> {
    let compose = state.compose.as_ref().filter(|form| form.is_sending())?;
    build(compose, true).ok()
}

//! A mail backend with one account and one mail, for the tests of the mail tab in the app.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::futures::stream::BoxStream;
use iced::futures::StreamExt as _;
use ncrs_index::{DocumentId, RuleId};
use ncrs_mail_view::{
    AccountState, AddressHint, FilingFacts, FilingSuggestion, MailBody, MailEvent, MailItem,
    MailRef, MailSource, Mailbox, SourceError,
};

pub(in crate::app) const ACCOUNT: &str = "privat";
pub(in crate::app) const INBOX: &str = "INBOX";

#[derive(Debug)]
pub(in crate::app) struct OneMailSource {
    /// The mail carries two attachments, and fetching one writes a file into the folder.
    with_attachments: bool,
}

pub(in crate::app) fn one_mail_source() -> Arc<dyn MailSource> {
    Arc::new(OneMailSource {
        with_attachments: false,
    })
}

pub(in crate::app) fn mail_source_with_two_attachments() -> Arc<dyn MailSource> {
    Arc::new(OneMailSource {
        with_attachments: true,
    })
}

pub(in crate::app) const ATTACHMENT_NAMES: [&str; 2] = ["Rechnung.pdf", "Anlage.txt"];

pub(in crate::app) fn the_mail() -> MailItem {
    MailItem {
        id: DocumentId::from_number(1),
        account: ACCOUNT.to_owned(),
        account_label: "Privat".to_owned(),
        folder: INBOX.to_owned(),
        sender: "Stadtwerke Nord".to_owned(),
        subject: "Ihre Abschlagsrechnung Dezember".to_owned(),
        sent_at: None,
        unread: true,
        answered: false,
        attachments: 0,
        gone_since: None,
        note: String::new(),
        detail: String::new(),
        status: None,
    }
}

impl MailSource for OneMailSource {
    fn mailboxes(&self) -> Result<Vec<Mailbox>, SourceError> {
        Ok(vec![Mailbox {
            account: ACCOUNT.to_owned(),
            account_label: "Privat".to_owned(),
            address: "privat@example.test".to_owned(),
            provider: "IMAP".to_owned(),
            folder: INBOX.to_owned(),
            folder_label: "Posteingang".to_owned(),
            is_inbox: true,
            total: 1,
            unread: 1,
            state: AccountState::Ready,
        }])
    }

    fn list(&self, _account: &str, _folder: &str) -> Result<Vec<MailItem>, SourceError> {
        let mut mail = the_mail();
        if self.with_attachments {
            mail.attachments = 2;
        }
        Ok(vec![mail])
    }

    fn read(&self, mail: DocumentId) -> Result<MailBody, SourceError> {
        Ok(MailBody {
            id: mail,
            from: "Stadtwerke Nord <rechnung@example.test>".to_owned(),
            to: "privat@example.test".to_owned(),
            text: "Anbei der Abschlag.".to_owned(),
            attachments: if self.with_attachments {
                ATTACHMENT_NAMES
                    .iter()
                    .enumerate()
                    .map(|(place, name)| ncrs_mail_view::AttachmentItem {
                        part: format!("{}", place + 1),
                        file_name: (*name).to_owned(),
                        size: 10,
                        problem: None,
                        filed_as: None,
                        filed_state: None,
                    })
                    .collect()
            } else {
                Vec::new()
            },
            message_id: None,
            references: Vec::new(),
            sent_at: None,
            filing: None,
            earlier: Vec::new(),
            source_text: String::new(),
            remote_images: 0,
        })
    }

    fn fetch_attachment(
        &self,
        _mail: &MailRef,
        part: &str,
        folder: &Path,
    ) -> Result<PathBuf, SourceError> {
        let name = part
            .parse::<usize>()
            .ok()
            .and_then(|number| number.checked_sub(1))
            .and_then(|place| ATTACHMENT_NAMES.get(place))
            .filter(|_| self.with_attachments)
            .ok_or(SourceError::NotFound)?;
        let path = folder.join(name);
        std::fs::write(&path, b"data").map_err(|error| SourceError::Failed(error.to_string()))?;
        Ok(path)
    }

    fn delete(&self, _mail: &MailRef) -> Result<(), SourceError> {
        Ok(())
    }

    fn move_to(&self, _mail: &MailRef, _folder: &str) -> Result<(), SourceError> {
        Ok(())
    }

    fn restore(&self, _mail: &MailRef, _now_in: Option<&str>) -> Result<(), SourceError> {
        Ok(())
    }

    fn mark_seen(&self, _mail: &MailRef) -> Result<(), SourceError> {
        Ok(())
    }

    fn suggest_filing(
        &self,
        mails: &[MailRef],
        _facts: &FilingFacts,
    ) -> Result<Vec<FilingSuggestion>, SourceError> {
        Ok(mails
            .iter()
            .map(|mail| FilingSuggestion {
                mail: mail.id,
                rule: RuleId::unused_in(&[]),
                rule_name: "Stadtwerke".to_owned(),
                folder: "Rechnungen".to_owned(),
                stage: ncrs_index::RuleStage::WithOk,
                unchanged_oks: 2,
                files: Vec::new(),
            })
            .collect())
    }

    fn send(
        &self,
        _outgoing: &ncrs_mail::Outgoing,
        _progress: &mut (dyn FnMut(u64, u64) + Send),
    ) -> Result<ncrs_mail::Sent, ncrs_mail::NotSent> {
        Err(ncrs_mail::NotSent {
            failure: ncrs_mail::SendFailure::AccountMissing,
            draft: None,
        })
    }

    fn save_draft(
        &self,
        _outgoing: &ncrs_mail::Outgoing,
    ) -> Result<ncrs_mail::DraftRef, SourceError> {
        Ok(ncrs_mail::DraftRef {
            folder: "Entwürfe".to_owned(),
            message_id: "draft@example.test".to_owned(),
        })
    }

    fn address_suggestions(&self, _prefix: &str) -> Result<Vec<AddressHint>, SourceError> {
        Ok(Vec::new())
    }

    fn watch(&self, _account: &str, _folder: &str) -> BoxStream<'static, MailEvent> {
        iced::futures::stream::empty().boxed()
    }
}

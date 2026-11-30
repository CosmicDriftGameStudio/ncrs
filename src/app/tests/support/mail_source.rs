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
pub(in crate::app) struct OneMailSource;

pub(in crate::app) fn one_mail_source() -> Arc<dyn MailSource> {
    Arc::new(OneMailSource)
}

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
        Ok(vec![the_mail()])
    }

    fn read(&self, mail: DocumentId) -> Result<MailBody, SourceError> {
        Ok(MailBody {
            id: mail,
            from: "Stadtwerke Nord <rechnung@example.test>".to_owned(),
            to: "privat@example.test".to_owned(),
            text: "Anbei der Abschlag.".to_owned(),
            attachments: Vec::new(),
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
        _part: &str,
        _folder: &Path,
    ) -> Result<PathBuf, SourceError> {
        Err(SourceError::NotFound)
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
            draft_folder: None,
        })
    }

    fn save_draft(&self, _outgoing: &ncrs_mail::Outgoing) -> Result<String, SourceError> {
        Ok("Entwürfe".to_owned())
    }

    fn address_suggestions(&self, _prefix: &str) -> Result<Vec<AddressHint>, SourceError> {
        Ok(Vec::new())
    }

    fn watch(&self, _account: &str, _folder: &str) -> BoxStream<'static, MailEvent> {
        iced::futures::stream::empty().boxed()
    }
}

//! The mail source of the app: the list and the text come from the index, what the user does
//! to a mail goes to the server over IMAP, and the watch is the sync of `ncrs-mail`.

mod actions;
pub use actions::clean_attachment_name;
mod errors;
mod filing_facts;
mod filing_server;
mod reading;
mod second_line;
mod sending;
mod suggest;
#[cfg(test)]
mod tests;

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use iced::futures::stream::BoxStream;
use iced::futures::StreamExt as _;
use ncrs_config::config::{MailAccount, MailKind};
use ncrs_i18n::Language;
use ncrs_index::{DocumentId, Index, IndexError, KeyStore};
use ncrs_intake::TextChain;
use ncrs_mail::{MailSecrets, StopSignal, SyncEvent};

use crate::source::{
    AddressHint, FilingFacts, FilingSuggestion, MailBody, MailEvent, MailItem, MailRef, MailSource,
    Mailbox, SourceError, SyncProgress,
};

use errors::source_error;

/// Everything the source needs to reach the index and the servers. The accounts are those of
/// the config; a change of them builds a new source.
pub struct LiveSource {
    accounts: Vec<MailAccount>,
    index_path: PathBuf,
    key_store: Arc<dyn KeyStore + Send + Sync>,
    secrets: Arc<dyn MailSecrets>,
    text_chain: Arc<TextChain>,
    lang: Language,
}

impl fmt::Debug for LiveSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LiveSource")
            .field("accounts", &self.accounts.len())
            .field("index_path", &self.index_path)
            .finish_non_exhaustive()
    }
}

impl LiveSource {
    pub fn new(
        accounts: Vec<MailAccount>,
        index_path: PathBuf,
        key_store: Arc<dyn KeyStore + Send + Sync>,
        secrets: Arc<dyn MailSecrets>,
        text_chain: Arc<TextChain>,
    ) -> Self {
        Self {
            accounts,
            index_path,
            key_store,
            secrets,
            text_chain,
            lang: Language::default(),
        }
    }

    /// The language of the words the list builds from the index.
    pub fn with_language(self, lang: Language) -> Self {
        Self { lang, ..self }
    }

    fn account(&self, id: &str) -> Result<&MailAccount, SourceError> {
        self.accounts
            .iter()
            .find(|account| account.id == id)
            .ok_or(SourceError::NotFound)
    }

    fn index(&self) -> Result<Index, SourceError> {
        open_index(&self.index_path, self.key_store.as_ref()).map_err(index_failed)
    }
}

fn open_index(path: &Path, store: &dyn KeyStore) -> Result<Index, IndexError> {
    Index::open(path, store)
}

fn index_failed(error: IndexError) -> SourceError {
    match error {
        IndexError::NotFound => SourceError::NoIndex,
        other => SourceError::Failed(other.to_string()),
    }
}

/// Stops the sync of the watch when its stream is dropped.
struct StopOnDrop(tokio::sync::watch::Sender<bool>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        let _ignored = self.0.send(true);
    }
}

/// Gmail syncs `All Mail` only and the inbox is a label of it, so what the sync reads there is
/// told as the inbox, the folder the filing and the tab look at.
const GMAIL_INBOX: &str = "INBOX";

fn folder_told(account: &MailAccount, read: String) -> String {
    if account.kind == MailKind::Gmail {
        GMAIL_INBOX.to_owned()
    } else {
        read
    }
}

fn event_of(event: SyncEvent, account: &MailAccount) -> MailEvent {
    match event {
        SyncEvent::Progress {
            folder,
            done,
            total,
        } => MailEvent::Progress(SyncProgress {
            account: account.id.clone(),
            folder: folder_told(account, folder),
            done,
            of: total,
        }),
        SyncEvent::Changed { folder } => MailEvent::Changed {
            account: account.id.clone(),
            folder: folder_told(account, folder),
        },
        SyncEvent::Online => MailEvent::Online {
            account: account.id.clone(),
        },
        SyncEvent::Failed(error) => MailEvent::Failed {
            account: account.id.clone(),
            error: source_error(&error, account),
        },
    }
}

impl MailSource for LiveSource {
    fn mailboxes(&self) -> Result<Vec<Mailbox>, SourceError> {
        reading::mailboxes(&self.accounts, &self.index()?, self.lang)
    }

    fn automatic_filed_since(&self, since: SystemTime) -> usize {
        let seconds = since
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |elapsed| {
                i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX)
            });
        self.index()
            .and_then(|index| {
                index
                    .automatic_mail_moves_since(seconds)
                    .map_err(index_failed)
            })
            .unwrap_or_default()
    }

    fn list(&self, account: &str, folder: &str) -> Result<Vec<MailItem>, SourceError> {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default();
        reading::list(
            self.account(account)?,
            folder,
            &self.index()?,
            &home,
            self.lang,
        )
    }

    fn read(&self, mail: DocumentId) -> Result<MailBody, SourceError> {
        reading::read(&self.index()?, mail, self.lang)
    }

    fn fetch_attachment(
        &self,
        mail: &MailRef,
        part: &str,
        folder: &Path,
    ) -> Result<PathBuf, SourceError> {
        actions::fetch_attachment(self, mail, part, folder)
    }

    fn delete(&self, mail: &MailRef) -> Result<(), SourceError> {
        actions::delete(self, mail)
    }

    fn move_to(&self, mail: &MailRef, folder: &str) -> Result<(), SourceError> {
        actions::move_to(self, mail, folder)
    }

    fn restore(&self, mail: &MailRef, now_in: Option<&str>) -> Result<(), SourceError> {
        actions::restore(self, mail, now_in)
    }

    fn delete_many(&self, mails: &[MailRef]) -> Vec<Result<(), SourceError>> {
        actions::delete_many(self, mails)
    }

    fn move_many(&self, mails: &[MailRef], folder: &str) -> Vec<Result<(), SourceError>> {
        actions::move_many(self, mails, folder)
    }

    fn restore_many(
        &self,
        mails: &[MailRef],
        now_in: Option<&str>,
    ) -> Vec<Result<(), SourceError>> {
        actions::restore_many(self, mails, now_in)
    }

    fn mark_seen(&self, mail: &MailRef) -> Result<(), SourceError> {
        actions::mark_seen(self, mail)
    }

    fn suggest_filing(
        &self,
        mails: &[MailRef],
        facts: &FilingFacts,
    ) -> Result<Vec<FilingSuggestion>, SourceError> {
        suggest::suggest(mails, facts)
    }

    fn send(
        &self,
        outgoing: &ncrs_mail::Outgoing,
        progress: &mut (dyn FnMut(u64, u64) + Send),
    ) -> Result<ncrs_mail::Sent, ncrs_mail::NotSent> {
        sending::send(self, outgoing, progress)
    }

    fn save_draft(
        &self,
        outgoing: &ncrs_mail::Outgoing,
    ) -> Result<ncrs_mail::DraftRef, SourceError> {
        sending::save_draft(self, outgoing)
    }

    fn address_suggestions(&self, prefix: &str) -> Result<Vec<AddressHint>, SourceError> {
        sending::address_suggestions(self, prefix)
    }

    fn watch(&self, account: &str, _folder: &str) -> BoxStream<'static, MailEvent> {
        let Ok(found) = self.account(account) else {
            return iced::futures::stream::empty().boxed();
        };
        if found.paused {
            return iced::futures::stream::empty().boxed();
        }
        let watched = found.clone();
        let (stop, signal): (_, StopSignal) = tokio::sync::watch::channel(false);
        let guard = StopOnDrop(stop);
        let path = self.index_path.clone();
        let store = Arc::clone(&self.key_store);
        let events = ncrs_mail::watch(
            watched.clone(),
            Arc::clone(&self.secrets),
            Arc::clone(&self.text_chain),
            move || open_index(&path, store.as_ref()),
            signal,
        );
        events
            .map(move |event| {
                let _alive = &guard;
                event_of(event, &watched)
            })
            .boxed()
    }
}

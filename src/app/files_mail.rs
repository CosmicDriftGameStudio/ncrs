//! "Show the mail" on a file: opens the mail, or puts up the box that says why it cannot be
//! opened, that there is none, or which of two is meant.

use crate::app::*;
use ncrs_files::{MailBlock, MailBox, MailDirection, MailTrace};
use ncrs_mail_view::AccountState;
use std::time::SystemTime;

const TRASH_NAMES: [&str; 4] = ["trash", "papierkorb", "deleted items", "gelöschte elemente"];
const SENT_NAMES: [&str; 4] = ["sent", "gesendet", "sent items", "gesendete elemente"];

fn is_named(folder: &str, names: &[&str]) -> bool {
    let lower = folder.to_lowercase();
    names.iter().any(|name| lower.ends_with(name))
}

struct FoundMail {
    trace: MailTrace,
    block: Option<MailBlock>,
}

impl App {
    pub(in crate::app) fn show_mail_box_of_file(&mut self, file: &Path) -> Task<Message> {
        let mut found = self.mails_of_file(file);
        let name = file
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        if found.is_empty() {
            self.panels.show_mail_box(MailBox::NoMail { name });
            return Task::none();
        }
        let Some(at) = found.iter().position(|mail| mail.block.is_some()) else {
            return match found.as_slice() {
                [only] => match only.trace.mail {
                    Some(id) => self.show_mail_from_file(ncrs_index::DocumentId::from_number(id)),
                    None => Task::none(),
                },
                _ => {
                    self.panels.show_mail_box(MailBox::Choose {
                        name,
                        entries: found.into_iter().map(|mail| mail.trace).collect(),
                        selected: 0,
                    });
                    Task::none()
                }
            };
        };
        let first = found.remove(at);
        self.panels.show_mail_box(MailBox::Blocked {
            name,
            trace: first.trace,
            block: first.block.unwrap_or(MailBlock::Trash),
            also: found.into_iter().next().map(|mail| Box::new(mail.trace)),
        });
        Task::none()
    }

    // ponytail: read on the UI thread, a header query; move to a task if the index is slow here.
    fn mails_of_file(&self, file: &Path) -> Vec<FoundMail> {
        let (Some(index_path), Some(store)) = (
            self.hermes.index_path.as_deref(),
            self.hermes.key_store.as_ref().map(|handle| &handle.0),
        ) else {
            return Vec::new();
        };
        let Ok(index) = ncrs_index::Index::open(index_path, store.as_ref()) else {
            return Vec::new();
        };
        let Some(document) = index
            .document_by_path(file)
            .ok()
            .flatten()
            .filter(|document| document.missing_since.is_none())
        else {
            return Vec::new();
        };
        let headers = index.mails_for_file(document.id).unwrap_or_default();
        headers
            .into_iter()
            .rev()
            .filter_map(|header| {
                let place = index.mail_places(header.id).ok()?.into_iter().next()?;
                let account = self
                    .mail_accounts
                    .iter()
                    .find(|account| account.id == place.account);
                let went = is_named(&place.folder, &SENT_NAMES);
                let direction = if went {
                    MailDirection::Went {
                        recipient: header.recipients.clone(),
                    }
                } else {
                    MailDirection::Came {
                        sender: header.sender.clone(),
                    }
                };
                let state = self.mail.as_ref().map_or(AccountState::Ready, |mail| {
                    mail.account_state(&place.account)
                });
                let block = if let Some(since) = header.gone_since {
                    Some(MailBlock::Gone {
                        since: Some(SystemTime::from(since)),
                    })
                } else if is_named(&place.folder, &TRASH_NAMES) {
                    Some(MailBlock::Trash)
                } else if let AccountState::Unreachable { host, .. } = &state {
                    Some(MailBlock::Unreachable {
                        reason: Some(host.clone()),
                        as_of: self.mail.as_ref().and_then(|mail| mail.synced_at()),
                    })
                } else if ncrs_mail_view::state_word(&state).is_some() {
                    Some(MailBlock::Unreachable {
                        reason: None,
                        as_of: self.mail.as_ref().and_then(|mail| mail.synced_at()),
                    })
                } else if account.is_some_and(|known| {
                    !known.folders.is_empty() && !known.folders.contains(&place.folder)
                }) {
                    Some(MailBlock::UnreadLabel {
                        label: place.folder.clone(),
                    })
                } else {
                    None
                };
                Some(FoundMail {
                    trace: MailTrace {
                        mail: Some(header.id.number()),
                        direction,
                        at: header.sent_at.map(SystemTime::from),
                        account: account.map_or(place.account.clone(), |known| known.name.clone()),
                        folder: place.folder,
                    },
                    block,
                })
            })
            .collect()
    }

    /// The mails of folders the user left out go from the index; the Accounts page reads its
    /// figures again afterwards.
    pub(in crate::app) fn remove_folder_mails(
        &mut self,
        account: String,
        folders: Vec<String>,
    ) -> Task<Message> {
        let (Some(index_path), Some(store)) = (
            self.hermes.index_path.clone(),
            self.hermes
                .key_store
                .as_ref()
                .map(|handle| Arc::clone(&handle.0)),
        ) else {
            return Task::none();
        };
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    if let Ok(index) = ncrs_index::Index::open(&index_path, store.as_ref()) {
                        for folder in &folders {
                            let _removed = index.remove_folder_mails(&account, folder);
                        }
                    }
                    super::settings_facts::read_mail_facts(&index_path, store.as_ref())
                })
                .await
                .unwrap_or_default()
            },
            |facts| Message::Settings(SettingsMessage::MailFactsLoaded(facts)),
        )
    }

    pub(in crate::app) fn remove_gone_mail(&mut self, id: i64) -> Task<Message> {
        let (Some(index_path), Some(store)) = (
            self.hermes.index_path.clone(),
            self.hermes
                .key_store
                .as_ref()
                .map(|handle| Arc::clone(&handle.0)),
        ) else {
            return Task::none();
        };
        Task::future(async move {
            let _ = tokio::task::spawn_blocking(move || {
                if let Ok(index) = ncrs_index::Index::open(&index_path, store.as_ref()) {
                    let _ = index.remove_gone_mail(ncrs_index::DocumentId::from_number(id));
                }
            })
            .await;
        })
        .discard()
    }
}

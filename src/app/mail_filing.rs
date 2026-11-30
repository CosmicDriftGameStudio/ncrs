//! What the app runs for the mail's filing: the one-off filing of a mail into a target and the
//! accounts the filing tab must wait for.

use crate::app::*;
use ncrs_filing::sorting::{file_mail_once, FileOnceError};
use ncrs_index::TargetId;
use ncrs_mail_view::{AccountState, FilingTarget, MailRef, SourceError};

/// The targets of the filing that are not paused, for "Ziel wählen…".
pub(in crate::app) fn filing_targets_of(
    targets: &[ncrs_config::config::TargetSetting],
) -> Vec<FilingTarget> {
    targets
        .iter()
        .filter(|setting| setting.paused.is_none())
        .map(|setting| FilingTarget {
            id: setting.target.id.clone(),
            name: setting.target.name.clone(),
            path: setting.target.path.clone(),
            mail_folder: None,
        })
        .collect()
}

fn source_error(error: FileOnceError) -> SourceError {
    match error {
        FileOnceError::NotFound => SourceError::NotFound,
        FileOnceError::Failed(reason) => SourceError::Failed(reason),
    }
}

impl App {
    /// Files the attachments of a mail off the UI thread; the answer is `FiledOnce`.
    pub(in crate::app) fn file_mail_once(
        &mut self,
        mail: MailRef,
        (target, subfolder): (TargetId, std::path::PathBuf),
        move_after: Option<String>,
    ) -> Task<Message> {
        let found_access = self
            .hermes
            .filing
            .as_ref()
            .and_then(|module| module.sorting_access(Arc::clone(&self.trash)));
        let (Some(access), Some(server)) = (found_access, self.mail_server()) else {
            let result = Err(SourceError::Failed(
                self.lang.text(Msg::FilingViewMailNoServer).to_owned(),
            ));
            return Task::done(filed_once(mail, result));
        };
        let name = self.lang.text(Msg::MailViewFileOnceRunName).to_owned();
        let answered = mail.clone();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    file_mail_once(
                        &access,
                        server.as_ref(),
                        (&mail.account, &mail.folder, mail.id),
                        (&target, &subfolder),
                        move_after,
                        name,
                    )
                    .map_err(source_error)
                })
                .await
                .unwrap_or(Err(SourceError::Interrupted))
            },
            move |result| filed_once(answered.clone(), result),
        )
    }

    /// The accounts the server does not let in, for the filing tab: their mails stay where they are.
    pub(in crate::app) fn blocked_accounts(&self) -> Vec<ncrs_filing_view::BlockedAccount> {
        let Some(state) = self.mail.as_ref() else {
            return Vec::new();
        };
        self.mail_accounts
            .iter()
            .filter_map(|account| {
                let since = match state.account_state(&account.id) {
                    AccountState::Ready => return None,
                    AccountState::PasswordRejected { since }
                    | AccountState::SignInExpired { since }
                    | AccountState::Unreachable { since, .. }
                    | AccountState::KeychainRefused { since }
                    | AccountState::SyncFailing { since, .. } => since,
                };
                Some(ncrs_filing_view::BlockedAccount {
                    account: account.id.clone(),
                    since,
                })
            })
            .collect()
    }

    /// Tells the open mail plan which accounts cannot be reached.
    pub(in crate::app) fn sync_blocked_accounts(&mut self) -> Task<Message> {
        if !ncrs_filing_view::is_open(&self.filing_view) {
            return Task::none();
        }
        let blocked = self.blocked_accounts();
        self.update_filing_tab(ncrs_filing_view::Message::Mail(
            ncrs_filing_view::MailMessage::SetBlocked(blocked),
        ))
    }
}

fn filed_once(mail: MailRef, result: Result<Vec<PathBuf>, SourceError>) -> Message {
    Message::Mail(ncrs_mail_view::Message::FiledOnce { mail, result })
}

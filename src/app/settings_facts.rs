//! What the Index page shows that only the app knows: the figures of the
//! index and the folders that cannot be reached.

use crate::app::hermes::DocumentsAccess;
use crate::app::*;
use ncrs_config::SettingsFeature;
pub(in crate::app) use ncrs_hermes_ui::documents_facts::ai_detail;
use ncrs_hermes_ui::documents_facts::read_documents_facts;
use ncrs_hermes_ui::sorting_page::SourceFacts;
use ncrs_i18n::Msg;
use ncrs_pipeline::RunnerState;
use ncrs_settings::facts::{
    AiState, DocumentsFacts, LoadedFacts, MailAccountFacts, MailFacts, MailFolderFact,
    MailLearning, MailLearningCounts, MailSyncState,
};
use ncrs_settings::folders::AddAs;

/// How often the Index page may read its facts again while filing runs.
const FACTS_REFRESH_EVERY: std::time::Duration = std::time::Duration::from_secs(10);

/// The words of the Accounts page for a failure of the sync.
fn mail_error_of(
    error: &ncrs_mail_view::SourceError,
    lang: ncrs_i18n::Language,
) -> ncrs_mail::MailError {
    use ncrs_mail::MailError;
    use ncrs_mail_view::SourceError;
    match error {
        SourceError::PasswordRejected => MailError::PasswordRejected(Default::default()),
        SourceError::SignInExpired => MailError::LoginExpired,
        SourceError::Unreachable { .. } => MailError::Unreachable(Default::default()),
        SourceError::KeychainRefused => MailError::Keychain(String::new()),
        other => MailError::Protocol(ncrs_mail_view::source_error_text(other, lang)),
    }
}

impl App {
    pub(in crate::app) fn documents_facts(
        &self,
        overview: &OverviewFacts,
        state: &settings_ui::SettingsState,
    ) -> DocumentsFacts {
        let counts = overview.counts.unwrap_or_default();
        let loaded = state.loaded.clone().unwrap_or_default();
        let status = &self.hermes.filing_status;
        let tile = overview.ai_tile();
        let paused = status.snapshot().state == RunnerState::Paused;
        let (documents, with_text, understood) = match loaded.read_folders {
            Some(read) => (read.documents, read.with_text, read.understood),
            None => (
                counts.archive_documents,
                counts.archive_documents_with_text,
                counts.archive_documents_with_text,
            ),
        };
        let learning = match tile {
            crate::hermes_overview::AiTile::Off => MailLearning::HermesOff,
            crate::hermes_overview::AiTile::NotLoaded
            | crate::hermes_overview::AiTile::Downloading { .. }
            | crate::hermes_overview::AiTile::Failed(_) => MailLearning::ModelMissing,
            _ => MailLearning::StartsAfterSync,
        };
        DocumentsFacts {
            mail: self.mail_facts(
                &learning,
                self.mail_server_host(&tile),
                state
                    .mail_facts
                    .as_deref()
                    .filter(|known| !known.is_empty()),
            ),
            documents,
            understood,
            index_missing: self.mail_index_is_missing(),
            work_left: !paused && with_text > understood,
            paused,
            unreadable: status.errors_newest_first().count(),
            disconnected: loaded.disconnected,
            folder_files: loaded.folder_files,
            system_reads_scans: self.system_reads_scans,
            ai_detail: ai_detail(&overview.ai_status, self.lang),
            ai: match tile {
                // Nothing is sent to a server that was not agreed to, whether or not
                // the module runs.
                _ if tile != crate::hermes_overview::AiTile::Off
                    && ncrs_settings::ai_consent::server_is_not_allowed(
                        &self.hermes.filing_config.ai,
                    ) =>
                {
                    AiState::NotAllowed
                }
                crate::hermes_overview::AiTile::Off => AiState::Off,
                crate::hermes_overview::AiTile::NotLoaded => AiState::Missing,
                crate::hermes_overview::AiTile::Downloading { .. } => AiState::Downloading,
                crate::hermes_overview::AiTile::Ready => AiState::Ready,
                crate::hermes_overview::AiTile::OwnServer {
                    model,
                    last_failure,
                } => AiState::OwnServer {
                    model,
                    failure: last_failure.map(|failure| {
                        crate::hermes_overview::server_failure_text(failure, self.lang)
                    }),
                },
                crate::hermes_overview::AiTile::TakesEffectAtRestart => AiState::NextStart,
                crate::hermes_overview::AiTile::Failed(_) => AiState::Failed,
            },
        }
    }

    /// What the index and the open Mail tab know of each account: the counts, the last sync and
    /// the rules from the index, the unread mails and the running sync from the tab.
    fn mail_facts(
        &self,
        learning: &MailLearning,
        server: Option<String>,
        from_index: Option<&[MailAccountFacts]>,
    ) -> MailFacts {
        let accounts = self
            .mail_accounts
            .iter()
            .map(|account| {
                let mut facts = from_index
                    .and_then(|known| known.iter().find(|facts| facts.id == account.id))
                    .cloned()
                    .unwrap_or_default();
                facts.id = account.id.clone();
                facts.learning = match (learning, facts.learning_counts.as_ref()) {
                    (MailLearning::StartsAfterSync, Some(counts)) if account.learn => {
                        MailLearning::Running {
                            since: counts.since.clone(),
                            proposals: counts.proposals,
                            taken: counts.taken,
                            with_ok: counts.with_ok,
                            automatic: counts.automatic,
                            new: counts.new,
                            server: server.clone(),
                        }
                    }
                    _ => learning.clone(),
                };
                if let Some((_, error)) = self
                    .mail_last_read
                    .failures
                    .iter()
                    .find(|(id, _)| *id == account.id)
                {
                    facts.sync = MailSyncState::Failed(mail_error_of(error, self.lang));
                }
                if let Some((progress, started)) = self
                    .mail_last_read
                    .progress
                    .as_ref()
                    .filter(|(progress, _)| progress.account == account.id)
                {
                    facts.sync = MailSyncState::Reading {
                        done: progress.done as u64,
                        total: progress.of as u64,
                        minutes_left: self
                            .wall_clock
                            .now()
                            .duration_since(*started)
                            .ok()
                            .and_then(|elapsed| {
                                ncrs_mail_view::minutes_left(
                                    progress.done,
                                    progress.of,
                                    elapsed.as_secs(),
                                )
                            }),
                    };
                }
                let Some(mail) = self.mail.as_ref() else {
                    return facts;
                };
                let counted = from_index.is_some();
                for mailbox in mail
                    .mailboxes
                    .iter()
                    .filter(|mailbox| mailbox.account == account.id)
                {
                    if !counted {
                        facts.mails += mailbox.total as u64;
                    }
                    facts.new_mails += mailbox.unread as u64;
                }
                if let Some(sync) = mail.sync().filter(|sync| sync.account == account.id) {
                    facts.sync = MailSyncState::Reading {
                        done: sync.done as u64,
                        total: sync.of as u64,
                        minutes_left: mail.sync_minutes_left(self.wall_clock.now()),
                    };
                }
                facts
            })
            .collect();
        MailFacts { accounts }
    }

    /// Mail has nothing to sync into while the index does not exist.
    fn mail_index_is_missing(&self) -> bool {
        !self.mail_accounts.is_empty()
            && !self.hermes.index_path.as_deref().is_some_and(Path::exists)
    }

    /// The server the mail text goes to while learning, when the model runs off this computer.
    fn mail_server_host(&self, tile: &crate::hermes_overview::AiTile) -> Option<String> {
        let ncrs_config::config::AiSetting::Http { endpoint, .. } = &self.hermes.filing_config.ai
        else {
            return None;
        };
        if !matches!(tile, crate::hermes_overview::AiTile::OwnServer { .. })
            || ncrs_ai::endpoint_is_local(endpoint) != Ok(false)
        {
            return None;
        }
        let origin = ncrs_ai::endpoint_origin(endpoint).ok()?;
        let host = origin
            .split_once("://")
            .map_or(origin.as_str(), |(_, rest)| rest);
        Some(host.to_owned())
    }

    /// Reads the figures of the mailboxes from the index in the background, once per change of the
    /// mailbox list, for the pages that show them.
    pub(in crate::app) fn load_mail_facts(&mut self) -> Task<Message> {
        let (Some(index_path), Some(store)) = (
            self.hermes.index_path.clone(),
            self.hermes
                .key_store
                .as_ref()
                .map(|handle| std::sync::Arc::clone(&handle.0)),
        ) else {
            return Task::none();
        };
        let Some(state) = self.settings.page.as_mut() else {
            return Task::none();
        };
        if state.mail_facts_requested
            || !matches!(
                state.feature,
                SettingsFeature::Servers | SettingsFeature::Index | SettingsFeature::Hermes
            )
        {
            return Task::none();
        }
        state.mail_facts_requested = true;
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || read_mail_facts(&index_path, store.as_ref()))
                    .await
                    .unwrap_or_default()
            },
            |facts| Message::Settings(SettingsMessage::MailFactsLoaded(facts)),
        )
    }

    /// Reads what the open Index page shows in the background, once per change
    /// of the folder list.
    pub(in crate::app) fn load_documents_facts(&mut self) -> Task<Message> {
        let availability = self.documents_access();
        let Some(state) = self.settings.page.as_mut() else {
            return Task::none();
        };
        if state.facts_requested || state.feature != SettingsFeature::Index {
            return Task::none();
        }
        let access = match availability {
            DocumentsAccess::Ready(access) => Some(*access),
            DocumentsAccess::Starting => return Task::none(),
            DocumentsAccess::Nothing => None,
        };
        let Some(locations) = state.config().map(|config| config.filing.locations.clone()) else {
            return Task::none();
        };
        state.facts_requested = true;
        state.facts_in_flight = true;
        let now = self.wall_clock.now();
        self.facts_requested_at = Some(now);
        let stopped = self
            .lang
            .text(Msg::SettingsBackgroundWorkStopped)
            .to_owned();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || read_documents_facts(access, &locations)).await
            },
            move |joined| {
                let loaded = joined.unwrap_or_else(|_| LoadedFacts {
                    error: Some(stopped),
                    ..LoadedFacts::default()
                });
                Message::Settings(SettingsMessage::FactsLoaded(loaded))
            },
        )
    }

    /// While filing runs, the Status line of the open Index page moves: the
    /// facts are read again on the tick that moves the title-bar rate, at most
    /// every `FACTS_REFRESH_EVERY`.
    pub(in crate::app) fn refresh_documents_facts(&mut self) -> Task<Message> {
        let due = self.facts_requested_at.is_none_or(|asked| {
            self.wall_clock
                .now()
                .duration_since(asked)
                .is_ok_and(|waited| waited >= FACTS_REFRESH_EVERY)
        });
        let Some(state) = self.settings.page.as_mut() else {
            return Task::none();
        };
        if !due
            || state.facts_in_flight
            || state.feature != SettingsFeature::Index
            || state.loaded.is_none()
        {
            return Task::none();
        }
        state.facts_requested = false;
        self.load_documents_facts()
    }

    pub(in crate::app) fn pick_read_folder(&self, kind: AddAs) -> Task<Message> {
        (self.pick_folder)(&self.home)
            .map(move |path| Message::Settings(SettingsMessage::FolderPicked { kind, path }))
    }

    pub(in crate::app) fn grant_read_folder(&self, kind: AddAs, path: PathBuf) -> Task<Message> {
        if self.sandbox.grants_dir.is_none() {
            return Task::done(Message::Settings(SettingsMessage::FolderGranted {
                kind,
                path,
                result: Ok(()),
            }));
        }
        self.grant_chosen_folder(&path, move |picked, result| {
            Message::Settings(SettingsMessage::FolderGranted {
                kind,
                path: picked,
                result,
            })
        })
    }
}

/// The counts the mail sources of the page Einsortieren show, per account.
pub(in crate::app) fn source_facts(facts: &[MailAccountFacts]) -> Vec<SourceFacts> {
    facts
        .iter()
        .map(|account| SourceFacts {
            account: account.id.clone(),
            mails: account.mails,
            since_day: account.since_day.as_deref().map(german_day),
            new_mails: account.new_mails,
            rejected_after: matches!(
                account.sync,
                MailSyncState::Failed(ncrs_mail::MailError::PasswordRejected(_))
            )
            .then(|| account.last_sync.clone().unwrap_or_else(|| "–".to_owned())),
        })
        .collect()
}

/// "2024-11-27" as "27.11.2024"; text that is not a day stays as it is.
fn german_day(day: &str) -> String {
    chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").map_or_else(
        |_| day.to_owned(),
        |date| date.format("%d.%m.%Y").to_string(),
    )
}

/// The figures of the mailboxes as the pages word them.
pub(in crate::app) fn mail_facts_from_stats(
    stats: Vec<ncrs_index::MailAccountStats>,
    learning: &[ncrs_index::MailLearningStats],
    today: chrono::NaiveDate,
) -> Vec<MailAccountFacts> {
    let day = |at: chrono::DateTime<chrono::Utc>| {
        at.with_timezone(&chrono::Local)
            .format("%Y-%m-%d")
            .to_string()
    };
    stats
        .into_iter()
        .map(|stat| MailAccountFacts {
            id: stat.account.clone(),
            mails: stat.mails,
            with_attachments: stat.with_attachments,
            bytes: stat.bytes,
            attachment_bytes: stat.attachment_bytes,
            text_bytes: stat.text_bytes,
            folders_total: stat.folders.len(),
            folders: stat
                .folders
                .into_iter()
                .map(|folder| MailFolderFact {
                    name: folder.name,
                    label: folder.label,
                    mails: folder.mails,
                })
                .collect(),
            since_day: stat.oldest.map(day),
            last_sync: stat.last_sync.map(|at| {
                let local = at.with_timezone(&chrono::Local);
                let shape = if local.date_naive() == today {
                    "%H:%M"
                } else {
                    "%Y-%m-%d"
                };
                local.format(shape).to_string()
            }),
            rules: stat.rules,
            filed_files: stat.filed_files,
            learning_counts: learning
                .iter()
                .find(|counts| counts.account == stat.account)
                .map(learning_counts_of),
            ..MailAccountFacts::default()
        })
        .collect()
}

/// What the Accounts page says of the learning of one mailbox, from what the index counted.
pub(in crate::app) fn learning_counts_of(
    counts: &ncrs_index::MailLearningStats,
) -> MailLearningCounts {
    MailLearningCounts {
        since: counts
            .since
            .with_timezone(&chrono::Local)
            .format("%d.%m.")
            .to_string(),
        proposals: counts.proposals,
        taken: counts.taken,
        with_ok: counts.with_ok,
        automatic: counts.automatic,
        new: counts.fresh,
    }
}

pub(in crate::app) fn read_mail_facts(
    index_path: &std::path::Path,
    store: &dyn ncrs_index::KeyStore,
) -> Vec<MailAccountFacts> {
    ncrs_index::Index::open(index_path, store)
        .and_then(|index| Ok((index.mail_account_stats()?, index.mail_learning_stats()?)))
        .map(|(stats, learning)| {
            mail_facts_from_stats(stats, &learning, chrono::Local::now().date_naive())
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facts_of_the_index_carry_counts_sync_and_rules_of_each_account() {
        let at = chrono::DateTime::from_timestamp(1_700_000_000, 0).unwrap();
        let stats = vec![ncrs_index::MailAccountStats {
            account: "marc@gmail.com".to_owned(),
            mails: 12_400,
            with_attachments: 900,
            bytes: 3_000_000_000,
            text_bytes: 400_000_000,
            attachment_bytes: 2_600_000_000,
            folders: vec![
                ncrs_index::MailFolderStat {
                    name: "INBOX".to_owned(),
                    label: "Posteingang".to_owned(),
                    mails: 1_363,
                },
                ncrs_index::MailFolderStat {
                    name: "Archiv".to_owned(),
                    label: "Archiv".to_owned(),
                    mails: 0,
                },
            ],
            rules: 4,
            filed_files: 31,
            last_sync: Some(at),
            oldest: Some(at),
        }];
        let learning = [ncrs_index::MailLearningStats {
            account: "marc@gmail.com".to_owned(),
            since: at,
            proposals: 17,
            taken: 9,
            with_ok: 6,
            automatic: 3,
            fresh: 4,
        }];
        let some_other_day = chrono::NaiveDate::from_ymd_opt(2030, 1, 1).unwrap();
        let facts = mail_facts_from_stats(stats.clone(), &learning, some_other_day);
        let on_the_day = mail_facts_from_stats(
            stats,
            &learning,
            at.with_timezone(&chrono::Local).date_naive(),
        );
        let time = on_the_day[0].last_sync.as_deref().unwrap();
        assert_eq!(time.len(), 5, "{time}");
        assert!(time.contains(':'), "{time}");
        let [one] = facts.as_slice() else {
            panic!("one account expected");
        };
        assert_eq!(one.id, "marc@gmail.com");
        assert_eq!((one.mails, one.with_attachments), (12_400, 900));
        assert_eq!((one.rules, one.filed_files), (4, 31));
        let counts = one.learning_counts.as_ref().expect("learning counts");
        assert_eq!(
            (
                counts.proposals,
                counts.taken,
                counts.with_ok,
                counts.automatic,
                counts.new
            ),
            (17, 9, 6, 3, 4)
        );
        let day = one.last_sync.as_deref().unwrap();
        assert!(day.starts_with("2023-11-") && day.len() == 10, "{day}");
        assert!(one.since_day.is_some());
        assert_eq!(
            (one.attachment_bytes, one.text_bytes),
            (2_600_000_000, 400_000_000)
        );
        assert_eq!(one.folders_total, 2);
        assert_eq!(
            (one.folders[0].label.as_str(), one.folders[0].mails),
            ("Posteingang", 1_363)
        );
    }

    #[tokio::test]
    async fn the_background_sync_shows_its_progress_while_no_mail_tab_is_open() {
        let mut app = App::with_fixed_panels();
        app.mail_accounts = vec![ncrs_config::config::MailAccount {
            id: "work".to_owned(),
            name: "Work".to_owned(),
            address: "work@example.test".to_owned(),
            user: "work@example.test".to_owned(),
            kind: ncrs_config::config::MailKind::Outlook,
            imap: ncrs_config::config::MailServer {
                host: "outlook.office365.com".to_owned(),
                port: 993,
                security: ncrs_config::config::MailSecurity::Tls,
            },
            smtp: None,
            folders: Vec::new(),
            since: ncrs_config::config::MailSince::All,
            skip_attachments: false,
            learn: false,
            paused: false,
        }];
        assert!(app.mail.is_none());
        let event = |done| {
            ncrs_mail_view::Message::Event(ncrs_mail_view::MailEvent::Progress(
                ncrs_mail_view::SyncProgress {
                    account: "work".to_owned(),
                    folder: "INBOX".to_owned(),
                    done,
                    of: 100,
                },
            ))
        };
        drop(app.update_mail(event(40)));
        let reading = |shown: &App| {
            shown
                .mail_facts(&MailLearning::HermesOff, None, None)
                .accounts
                .into_iter()
                .next()
                .map(|facts| facts.sync)
        };
        assert!(matches!(
            reading(&app),
            Some(MailSyncState::Reading {
                done: 40,
                total: 100,
                ..
            })
        ));
        drop(app.update_mail(ncrs_mail_view::Message::Event(
            ncrs_mail_view::MailEvent::Online {
                account: "work".to_owned(),
            },
        )));
        assert!(!matches!(
            reading(&app),
            Some(MailSyncState::Reading { .. })
        ));
    }
}

use crate::app::*;
use ncrs_mail_view::{Action as Ask, LiveSource, MailRef, MailSource, Scope};

const DAYS_PER_MONTH: u64 = 30;

/// How far back the index reads: the widest `since` of the accounts.
fn since_of(
    accounts: &[ncrs_config::config::MailAccount],
    now: std::time::SystemTime,
) -> std::time::SystemTime {
    let mut months = 0;
    for account in accounts {
        match account.since {
            ncrs_config::config::MailSince::All => return std::time::SystemTime::UNIX_EPOCH,
            ncrs_config::config::MailSince::Months(count) => months = months.max(count),
        }
    }
    now.checked_sub(std::time::Duration::from_secs(
        u64::from(months) * DAYS_PER_MONTH * 24 * 3600,
    ))
    .unwrap_or(std::time::SystemTime::UNIX_EPOCH)
}

/// The place of a mail the index knows, read off the UI thread.
fn find_mail(
    index_path: &Path,
    store: &dyn ncrs_index::KeyStore,
    find: impl FnOnce(&ncrs_index::Index) -> Option<ncrs_index::DocumentId>,
) -> Option<MailRef> {
    let index = ncrs_index::Index::open(index_path, store).ok()?;
    let id = find(&index)?;
    let place = index.mail_places(id).ok()?.into_iter().next()?;
    Some(MailRef {
        id,
        account: place.account,
        folder: place.folder,
    })
}

impl App {
    fn mail_source_ready(&mut self) -> Option<Arc<dyn MailSource>> {
        if self.mail_source.is_none() {
            let index_path = self.hermes.index_path.clone()?;
            let store = Arc::clone(&self.hermes.key_store.as_ref()?.0);
            let chain = Arc::new(ncrs_filing::filing::shipped_chain_beside(&index_path));
            self.mail_source = Some(Arc::new(LiveSource::new(
                self.mail_accounts.clone(),
                index_path,
                store,
                Arc::clone(&self.mail_secrets),
                chain,
            )));
        }
        self.mail_source.clone()
    }

    pub(in crate::app) fn mail_ctx(&self) -> Option<ncrs_mail_view::Ctx> {
        let source = self.mail_source.clone()?;
        let mut ctx = ncrs_mail_view::Ctx::new(self.lang, source);
        ctx.window = self.window_size;
        ctx.now = std::time::SystemTime::now();
        ctx.since = since_of(&self.mail_accounts, ctx.now);
        Some(ctx)
    }

    pub(in crate::app) fn mail_view_ctx(&self) -> ncrs_mail_view::ViewCtx<'_> {
        let now = std::time::SystemTime::now();
        ncrs_mail_view::ViewCtx {
            lang: self.lang,
            palette: &self.palette,
            window: self.window_size,
            keys: &self.mail_keys,
            now,
            since: since_of(&self.mail_accounts, now),
            disk_warning: self.disk_warning_percent(),
        }
    }

    pub(in crate::app) fn mail_area(&self) -> Container<'_, Message> {
        let content = match &self.mail {
            Some(state) => ncrs_mail_view::view(state, self.mail_view_ctx()).map(Message::Mail),
            None => Space::new().into(),
        };
        container(content).width(Length::Fill).height(Length::Fill)
    }

    fn start_mail(
        &mut self,
        start: impl FnOnce(
            &ncrs_mail_view::Ctx,
        ) -> (ncrs_mail_view::State, Task<ncrs_mail_view::Message>),
    ) -> Task<Message> {
        if self.mail_source_ready().is_none() {
            let reason = self.lang.text(Msg::MailAppNoIndex).to_owned();
            self.set_status_error(&reason);
            return Task::none();
        }
        let Some(ctx) = self.mail_ctx() else {
            return Task::none();
        };
        let was_open = self.open_pages();
        let (state, task) = start(&ctx);
        self.mail = Some(state);
        self.follow_opened_pages(was_open);
        self.shown_tab = ShownTab::Mail;
        task.map(Message::Mail)
    }

    pub(in crate::app) fn open_mail(&mut self) -> Task<Message> {
        if self.mail.is_some() {
            self.shown_tab = ShownTab::Mail;
            return Task::none();
        }
        self.start_mail(|ctx| ncrs_mail_view::open(Scope::AllInboxes, ctx))
    }

    pub(in crate::app) fn open_mailbox(
        &mut self,
        account: String,
        folder: String,
    ) -> Task<Message> {
        self.start_mail(|ctx| ncrs_mail_view::open(Scope::Folder { account, folder }, ctx))
    }

    pub(in crate::app) fn close_mail(&mut self) {
        let was_open = self.open_pages();
        self.mail = None;
        self.follow_opened_pages(was_open);
    }

    fn look_up_mail(
        &mut self,
        find: impl FnOnce(&ncrs_index::Index) -> Option<ncrs_index::DocumentId> + Send + 'static,
    ) -> Task<Message> {
        let (Some(index_path), Some(store)) = (
            self.hermes.index_path.clone(),
            self.hermes
                .key_store
                .as_ref()
                .map(|handle| Arc::clone(&handle.0)),
        ) else {
            return self.mail_looked_up(None);
        };
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || find_mail(&index_path, store.as_ref(), find))
                    .await
                    .ok()
                    .flatten()
            },
            Message::MailLookedUp,
        )
    }

    pub(in crate::app) fn show_mail(&mut self, id: ncrs_index::DocumentId) -> Task<Message> {
        self.look_up_mail(move |_| Some(id))
    }

    pub(in crate::app) fn show_mail_of_file(&mut self, file: &Path) -> Task<Message> {
        let path = file.to_path_buf();
        self.look_up_mail(move |index| {
            let document = index
                .document_by_path(&path)
                .ok()
                .flatten()
                .filter(|document| document.missing_since.is_none())?;
            index
                .mails_for_file(document.id)
                .ok()?
                .into_iter()
                .next_back()
                .map(|mail| mail.id)
        })
    }

    pub(in crate::app) fn mail_looked_up(&mut self, found: Option<MailRef>) -> Task<Message> {
        match found {
            Some(mail) => self.start_mail(|ctx| ncrs_mail_view::open_reading(mail, ctx)),
            None => {
                let text = self.lang.text(Msg::MailAppNoMail).to_owned();
                self.show_notice(text)
            }
        }
    }

    pub(in crate::app) fn update_mail(
        &mut self,
        message: ncrs_mail_view::Message,
    ) -> Task<Message> {
        let Some(ctx) = self.mail_ctx() else {
            return Task::none();
        };
        let Some(state) = self.mail.as_mut() else {
            return Task::none();
        };
        let (task, actions) = ncrs_mail_view::update(state, message, &ctx);
        let asked = actions
            .into_iter()
            .map(|action| self.run_mail_action(action, &ctx));
        Task::batch(std::iter::once(task.map(Message::Mail)).chain(asked))
    }

    fn run_mail_action(&mut self, action: Ask, ctx: &ncrs_mail_view::Ctx) -> Task<Message> {
        match action {
            Ask::ShowFile(path) => {
                self.shown_tab = ShownTab::Panels;
                self.reveal_file(&path)
            }
            Ask::OpenAccounts { .. } => {
                self.show_setting(crate::messages::SettingsFeature::Servers, None)
            }
            Ask::AskHermes(_) => self.update_hermes_chat(HermesChatMessage::Open),
            Ask::OpenBig(mail) => {
                let (state, task) = ncrs_mail_view::open_reading(mail, ctx);
                self.mail = Some(state);
                task.map(Message::Mail)
            }
            Ask::SaveAttachments { mail, parts } => self.save_mail_attachments(mail, parts, ctx),
            // ponytail: the reply form comes with the writing mode (wave 4).
            Ask::Compose { .. } => Task::none(),
            Ask::Closed => {
                self.close_mail();
                Task::none()
            }
        }
    }

    fn save_mail_attachments(
        &mut self,
        mail: MailRef,
        parts: Vec<String>,
        ctx: &ncrs_mail_view::Ctx,
    ) -> Task<Message> {
        let folder = self.panel(self.panels.active.other()).path.clone();
        let source = Arc::clone(&ctx.source);
        let saved_text = self.lang.text(Msg::MailAppSaved).to_owned();
        let failed_text = self.lang.text(Msg::MailAppSaveFailed).to_owned();
        let lang = self.lang;
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    let wanted = if parts.is_empty() {
                        source
                            .read(mail.id)?
                            .attachments
                            .into_iter()
                            .map(|attachment| attachment.part)
                            .collect()
                    } else {
                        parts
                    };
                    for part in &wanted {
                        source.fetch_attachment(&mail, part, &folder)?;
                    }
                    Ok::<_, ncrs_mail_view::SourceError>(wanted.len())
                })
                .await
                .unwrap_or_else(|err| Err(ncrs_mail_view::SourceError::Failed(err.to_string())))
            },
            move |result| match result {
                Ok(count) => Message::MailSaved(ncrs_i18n::fill_template(
                    &saved_text,
                    &[("{count}", &count.to_string())],
                )),
                Err(error) => {
                    let reason = ncrs_mail_view::source_error_text(&error, lang);
                    Message::MailSaveFailed(ncrs_i18n::fill_template(
                        &failed_text,
                        &[("{reason}", &reason)],
                    ))
                }
            },
        )
    }

    pub(in crate::app) fn apply_mail_keys(&mut self, overrides: &ncrs_config::keymap::TabKeys) {
        match crate::mail_keys::resolve(overrides, &self.keymap, cfg!(target_os = "macos")) {
            Ok(keys) => self.mail_keys = Arc::new(keys),
            Err(problem) => {
                self.mail_keys = Arc::default();
                self.report(ConfigProblem::Invalid(
                    ncrs_config::config::ConfigError::Invalid {
                        path: self.config_path.clone().unwrap_or_default(),
                        line: problem.line,
                        reason: problem.reason,
                    },
                ));
            }
        }
    }

    /// The accounts changed: the source is built anew, and an open tab starts over on it.
    pub(in crate::app) fn replace_mail_accounts(
        &mut self,
        accounts: Vec<ncrs_config::config::MailAccount>,
    ) -> Task<Message> {
        self.mail_accounts = accounts;
        self.mail_source = None;
        if self.mail.is_none() {
            return Task::none();
        }
        self.mail = None;
        self.start_mail(|ctx| ncrs_mail_view::open(Scope::AllInboxes, ctx))
    }
}

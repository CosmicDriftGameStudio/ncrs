use crate::app::*;
use iced::widget::column;
use ncrs_mail_view::{Action as Ask, LiveSource, MailRef, MailSource, Scope};

/// F4 (edit), F7 (new folder) and F9 (Hermes menu) do nothing on a mail list.
const MAIL_UNUSED_FUNCTION_KEYS: [usize; 3] = [3, 6, 8];
/// F6 (move) and F8 (delete) change the mailbox.
const MAIL_WRITING_FUNCTION_KEYS: [usize; 2] = [5, 7];

/// What the app keeps of the mail sync, which runs with or without the Mail tab: the last sync
/// line of the status bar ("Abgleich 14:19 · Privat · Gmail") after the tab is closed, the
/// accounts whose sync fails ("Firma: Passwort abgelehnt") and which generation of the sync runs.
#[derive(Debug, Default)]
pub(in crate::app) struct MailLastRead {
    pub sync: Option<String>,
    pub failures: Vec<(String, ncrs_mail_view::SourceError)>,
    /// A new number ends every running sync and starts them over.
    pub generation: u64,
    /// The folder read that runs now and when its account started, for the Accounts page while
    /// no tab shows it.
    pub progress: Option<(ncrs_mail_view::SyncProgress, std::time::SystemTime)>,
    /// When the Accounts page read the index figures last because of a sync event.
    pub facts_reloaded_at: Option<std::time::SystemTime>,
    /// The source the sync uses while no tab has made one.
    pub background: std::sync::Mutex<Option<Arc<dyn MailSource>>>,
}

/// The Accounts page reads the index figures again at most this often while the sync brings
/// mails in.
const FACTS_RELOAD_EVERY: std::time::Duration = std::time::Duration::from_secs(15);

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
    chrono::DateTime::<chrono::Local>::from(now)
        .checked_sub_months(chrono::Months::new(months))
        .map_or(
            std::time::SystemTime::UNIX_EPOCH,
            std::time::SystemTime::from,
        )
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

/// The mails that carried a file or were sent with it, the newest first, each with the line the
/// menu shows for it.
fn find_mails_of_file(
    index_path: &Path,
    store: &dyn ncrs_index::KeyStore,
    file: &Path,
) -> Vec<(MailRef, String)> {
    let Ok(index) = ncrs_index::Index::open(index_path, store) else {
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
            let line = format!("{} · {}", header.sender, header.subject);
            Some((
                MailRef {
                    id: header.id,
                    account: place.account,
                    folder: place.folder,
                },
                line,
            ))
        })
        .collect()
}

/// The files the index knows as filed by Hermes, each with the name of the folder it lies in.
fn folders_of_filed_files(
    index_path: &Path,
    store: &dyn ncrs_index::KeyStore,
    files: &[PathBuf],
) -> Vec<(PathBuf, String)> {
    let Ok(index) = ncrs_index::Index::open(index_path, store) else {
        return Vec::new();
    };
    files
        .iter()
        .filter_map(|file| {
            let document = index.document_by_path(file).ok().flatten()?;
            if document.status != ncrs_index::DocumentStatus::Filed {
                return None;
            }
            let folder = file.parent()?.file_name()?.to_string_lossy().into_owned();
            Some((file.clone(), folder))
        })
        .collect()
}

impl App {
    /// The live connection to the servers; it keeps no state of its own, so one is built where
    /// it is needed.
    fn live_mail_source(&self) -> Option<Arc<LiveSource>> {
        let index_path = self.hermes.index_path.clone()?;
        let store = Arc::clone(&self.hermes.key_store.as_ref()?.0);
        let chain = Arc::new(ncrs_filing::filing::shipped_chain_beside(&index_path));
        Some(Arc::new(
            LiveSource::new(
                self.mail_accounts.clone(),
                index_path,
                store,
                Arc::clone(&self.mail_secrets),
                chain,
            )
            .with_language(self.lang),
        ))
    }

    /// What the filing asks when it fetches an attachment or moves a mail.
    pub(in crate::app) fn mail_server(
        &self,
    ) -> Option<Arc<dyn ncrs_filing::sorting::MailServer + Send + Sync>> {
        if self.mail_accounts.is_empty() {
            return None;
        }
        let live: Arc<dyn ncrs_filing::sorting::MailServer + Send + Sync> =
            self.live_mail_source()?;
        Some(live)
    }

    /// The mail folders that are sources of the filing and not paused.
    pub(in crate::app) fn mail_plan_sources(&self) -> Vec<ncrs_intake::MailSortSource> {
        self.hermes
            .filing_config
            .mail_sources
            .iter()
            .filter(|setting| setting.paused.is_none() && !setting.source.targets.is_empty())
            .map(|setting| setting.source.clone())
            .collect()
    }

    fn mail_source_ready(&mut self) -> Option<Arc<dyn MailSource>> {
        if self.mail_source.is_none() {
            let live: Arc<dyn MailSource> = self.live_mail_source()?;
            self.mail_source = Some(live);
        }
        self.mail_source.clone()
    }

    pub(in crate::app) fn mail_ctx(&self) -> Option<ncrs_mail_view::Ctx> {
        let source = self.mail_source.clone()?;
        let mut ctx = ncrs_mail_view::Ctx::new(self.lang, source);
        ctx.window = self.window_size;
        ctx.now = self.wall_clock.now();
        ctx.since = since_of(&self.mail_accounts, ctx.now);
        ctx.plan_sources = self.mail_plan_sources();
        ctx.filing_access = self
            .hermes
            .filing
            .as_ref()
            .and_then(|module| module.sorting_access(Arc::clone(&self.trash)));
        ctx.filing_targets =
            super::mail_filing::filing_targets_of(&self.hermes.filing_config.targets);
        ctx.save_folder = self.mail_save_folder();
        ctx.home.clone_from(&self.home);
        ctx.images_always.clone_from(&self.mail_images_always);
        ctx.explanation_hidden = self.filing_explanation_hidden;
        ctx.sync_failures.clone_from(&self.mail_last_read.failures);
        Some(ctx)
    }

    /// The source of the sync: the one of the tab, else one kept for the sync alone.
    fn mail_sync_source(&self) -> Option<Arc<dyn MailSource>> {
        if let Some(source) = &self.mail_source {
            return Some(Arc::clone(source));
        }
        let mut kept = self.mail_last_read.background.lock().ok()?;
        if kept.is_none() {
            let live: Arc<dyn MailSource> = self.live_mail_source()?;
            *kept = Some(live);
        }
        kept.clone()
    }

    /// The index is being encrypted, removed, rebuilt or used by Hermes work that must not be cut
    /// in two: a sync that holds the index open would break that. The subscription returns with
    /// the same keys afterwards and opens the index afresh. The phases cover the whole job, up to
    /// the replaced or deleted files.
    pub(in crate::app) fn mail_sync_paused(&self) -> bool {
        let protection_job_running = self.hermes.filing.as_ref().is_some_and(|module| {
            matches!(
                module.phase(),
                crate::filing::Phase::Encrypting | crate::filing::Phase::StartingOver
            )
        });
        let index_work_running = self
            .hermes
            .filing
            .as_ref()
            .is_some_and(FilingModule::index_work_running);
        self.hermes.is_restarting() || protection_job_running || index_work_running
    }

    /// One connection per mailbox that is not paused, from the moment the index exists.
    pub(in crate::app) fn mail_sync_subscription(&self) -> Subscription<Message> {
        let index_exists = self.hermes.index_path.as_deref().is_some_and(Path::exists);
        let keys = ncrs_mail_view::sync_keys(
            &self.mail_accounts,
            index_exists,
            self.mail_last_read.generation,
        );
        let Some(source) = self
            .mail_sync_source()
            .filter(|_| !keys.is_empty() && !self.mail_sync_paused())
        else {
            return Subscription::none();
        };
        ncrs_mail_view::sync(keys, &source)
            .map(|event| Message::Mail(ncrs_mail_view::Message::Event(event)))
    }

    /// "Firma: Passwort abgelehnt" for every mailbox whose sync fails.
    pub(in crate::app) fn mail_failure_lines(&self) -> Vec<String> {
        self.mail_accounts
            .iter()
            .filter_map(|account| {
                let (_, error) = self
                    .mail_last_read
                    .failures
                    .iter()
                    .find(|(id, _)| *id == account.id)?;
                let word = ncrs_mail_view::failure_word(error);
                Some(format!("{}: {}", account.name, self.lang.text(word)))
            })
            .collect()
    }

    /// The folder of the other file panel; when that one shows no folder (a search or a page of
    /// Hermes), the folder of the active panel.
    pub(in crate::app) fn mail_save_folder(&self) -> Option<PathBuf> {
        let list_side = if self.mail.is_some() {
            self.mail_side
        } else {
            self.panels.active
        };
        [list_side.other(), list_side]
            .into_iter()
            .map(|side| self.panel(side))
            .find(|panel| !panel.is_virtual())
            .map(|panel| panel.path.clone())
    }

    pub(in crate::app) fn mail_view_ctx<'a>(
        &'a self,
        plan_sources: &'a [ncrs_config::config::MailSourceSetting],
    ) -> ncrs_mail_view::ViewCtx<'a> {
        let now = self.wall_clock.now();
        ncrs_mail_view::ViewCtx {
            lang: self.lang,
            palette: &self.palette,
            window: self.window_size,
            keys: &self.mail_keys,
            now,
            since: since_of(&self.mail_accounts, now),
            disk_warning: self.disk_warning_percent(),
            space_key: self.monitor.space.key.as_str(),
            home: &self.home,
            plan_sources,
            targets: &self.hermes.filing_config.targets,
            panel_active: self.shown_tab != ShownTab::Panels
                || self.panels.active == self.mail_side,
            explanation_hidden: self.filing_explanation_hidden,
        }
    }

    /// The mail tab between the app's own bars: the function keys with the mail meanings, and the
    /// status bar of the mail.
    pub(in crate::app) fn mail_area(&self) -> Container<'_, Message> {
        let Some(state) = &self.mail else {
            return container(Space::new())
                .width(Length::Fill)
                .height(Length::Fill);
        };
        let ctx = self.mail_view_ctx(&self.hermes.filing_config.mail_sources);
        container(column![
            container(ncrs_mail_view::body(state, ctx).map(Message::Mail))
                .width(Length::Fill)
                .height(Length::Fill),
            ncrs_mail_view::status_bar(state, ctx).map(Message::Mail),
        ])
        .width(Length::Fill)
        .height(Length::Fill)
    }

    /// The function key bar with the mail meanings and the hints at its right end.
    fn hinted_function_keys<'a>(
        &'a self,
        state: &ncrs_mail_view::State,
        ctx: ncrs_mail_view::ViewCtx<'a>,
    ) -> Element<'a, Message> {
        let mut keys = self.function_keys;
        for slot in MAIL_UNUSED_FUNCTION_KEYS {
            if let Some(unused) = keys.get_mut(slot) {
                *unused = None;
            }
        }
        let mut dimmed = [false; ncrs_ui_kit::layout::FUNCTION_KEY_COUNT];
        if ncrs_mail_view::writes_are_refused(state) {
            for slot in MAIL_WRITING_FUNCTION_KEYS {
                if let Some(refused) = dimmed.get_mut(slot) {
                    *refused = true;
                }
            }
        }
        let side_hints = ncrs_mail_view::side_hints(state, ctx);
        let side: Vec<ncrs_ui_kit::fkeys_hinted::SideHint<'_>> = side_hints
            .iter()
            .map(|(key, label)| ncrs_ui_kit::fkeys_hinted::SideHint { key, label })
            .collect();
        ncrs_ui_kit::fkeys_hinted::view_hinted(&keys, &dimmed, &side, &self.palette)
    }

    /// The bar under mail panels; `None` when the active panel shows no mail.
    pub(in crate::app) fn mail_function_keys(&self) -> Option<Element<'_, Message>> {
        if !self.mail_owns_side(self.panels.active) {
            return None;
        }
        let state = self.mail.as_ref()?;
        let ctx = self.mail_view_ctx(&self.hermes.filing_config.mail_sources);
        Some(self.hinted_function_keys(state, ctx))
    }

    /// The panel of `side` with the mail list, the preview or the form in it.
    pub(in crate::app) fn mail_side_view(&self, side: PanelSide) -> Element<'_, Message> {
        let Some(state) = &self.mail else {
            return Space::new().into();
        };
        let ctx = self.mail_view_ctx(&self.hermes.filing_config.mail_sources);
        let view = if side == self.mail_side {
            ncrs_mail_view::side_list(state, ctx)
        } else {
            ncrs_mail_view::side_other(state, ctx)
        };
        view.map(Message::Mail)
    }

    /// The list is in the panels, the page shows what the state is in: a read mail has its own
    /// page; the keys stay where the user put them.
    pub(in crate::app) fn sync_mail_panels(&mut self) {
        let Some(state) = self.mail.as_ref() else {
            return;
        };
        let reading = state.is_reading();
        if reading && self.shown_tab == ShownTab::Panels {
            self.shown_tab = ShownTab::Mail;
        } else if !reading && self.shown_tab == ShownTab::Mail {
            self.shown_tab = ShownTab::Panels;
        }
        self.sync_mail_focus();
    }

    /// The keys decide which pane has the focus: the preview while its panel is the active one.
    pub(in crate::app) fn sync_mail_focus(&mut self) {
        let on_preview_side = self.panels.active == self.mail_side.other();
        let shown = self.mail_owns_side(self.mail_side.other());
        if let Some(state) = self.mail.as_mut() {
            state.set_focus(if on_preview_side && shown {
                ncrs_mail_view::Pane::Preview
            } else {
                ncrs_mail_view::Pane::List
            });
        }
    }

    /// The other panel shows its files again where it showed a mail.
    pub(in crate::app) fn end_mail_preview_on(&mut self, side: PanelSide) {
        if self.mail.is_none() || side != self.mail_side.other() {
            return;
        }
        if let Some(state) = self.mail.as_mut() {
            state.preview_open = false;
        }
        self.sync_mail_focus();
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
        self.mail_side = self.panels.active;
        self.mail = Some(state);
        self.follow_opened_pages(was_open);
        self.shown_tab = ShownTab::Panels;
        self.sync_mail_panels();
        task.map(Message::Mail)
    }

    pub(in crate::app) fn open_mail(&mut self) -> Task<Message> {
        if self.mail.is_some() {
            self.shown_tab = if self.mail_is_read() {
                ShownTab::Mail
            } else {
                ShownTab::Panels
            };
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

    /// The names of the accounts whose first sync is still running: the sync of the open tab is
    /// reading them, so the search finds only the newest mails of them so far.
    pub(in crate::app) fn mail_first_sync_names(&self) -> Vec<String> {
        let Some(mail) = self.mail.as_ref() else {
            return Vec::new();
        };
        self.mail_accounts
            .iter()
            .filter(|account| !account.paused)
            .filter(|account| mail.sync().is_some_and(|sync| sync.account == account.id))
            .map(|account| account.name.clone())
            .collect()
    }

    pub(in crate::app) fn open_all_inboxes(&mut self) -> Task<Message> {
        self.start_mail(|ctx| ncrs_mail_view::open(Scope::AllInboxes, ctx))
    }

    /// The inbox of one account: the folder called INBOX, else the first one it reads.
    pub(in crate::app) fn open_inbox_of(&mut self, account_id: &str) -> Task<Message> {
        let Some(account) = self
            .mail_accounts
            .iter()
            .find(|account| account.id == account_id)
        else {
            return Task::none();
        };
        let folder = account
            .folders
            .iter()
            .find(|folder| folder.eq_ignore_ascii_case("INBOX"))
            .or_else(|| account.folders.first())
            .cloned()
            .unwrap_or_else(|| "INBOX".to_owned());
        self.open_mailbox(account.id.clone(), folder)
    }

    /// "Per Mail senden…": these files go into the form of the Mail tab, which opens for them.
    pub(in crate::app) fn send_files_by_mail(&mut self, files: Vec<PathBuf>) -> Task<Message> {
        let Some(ctx) = self.mail_ctx() else {
            return self.start_mail(|fresh| ncrs_mail_view::open_files(files, fresh));
        };
        let Some(state) = self.mail.as_mut() else {
            return self.start_mail(|fresh| ncrs_mail_view::open_files(files, fresh));
        };
        let task = ncrs_mail_view::start_files(state, files, &ctx);
        self.shown_tab = ShownTab::Panels;
        self.mail_side = PanelSide::Left;
        self.panels.active = PanelSide::Left;
        task.map(Message::Mail)
    }

    /// ⌘⇧M: the marked files, or the one under the cursor, by mail.
    pub(in crate::app) fn send_by_mail(&mut self) -> Task<Message> {
        if self.overlay_is_open() {
            return Task::none();
        }
        let panel = self.active_panel();
        if panel.is_virtual() {
            return Task::none();
        }
        let files: Vec<PathBuf> = panel
            .action_entries()
            .into_iter()
            .filter(|entry| !entry.is_dir && !entry.is_parent)
            .map(|entry| panel.path.join(&entry.name))
            .collect();
        if files.is_empty() {
            return Task::none();
        }
        self.send_files_by_mail(files)
    }

    /// A mail form is open behind the panels: F5 there attaches instead of copying.
    pub(in crate::app) fn mail_form_waits_for_files(&self) -> bool {
        self.shown_tab == ShownTab::Panels
            && !self.overlay_is_open()
            && !self.mail_owns_side(self.panels.active)
            && self
                .mail
                .as_ref()
                .is_some_and(|mail| mail.compose().is_some())
    }

    /// F5 with a mail form open: the marked files (or the one under the cursor) go into it.
    pub(in crate::app) fn attach_files_to_mail_form(&mut self) -> Task<Message> {
        let panel = self.active_panel();
        if panel.is_virtual() {
            return Task::none();
        }
        let files: Vec<PathBuf> = panel
            .action_entries()
            .into_iter()
            .filter(|entry| !entry.is_dir && !entry.is_parent)
            .map(|entry| panel.path.join(&entry.name))
            .collect();
        if files.is_empty() {
            return Task::none();
        }
        let attach = self.update_mail(ncrs_mail_view::Message::Compose(
            ncrs_mail_view::ComposeMessage::AttachFiles(files.clone()),
        ));
        let (Some(index_path), Some(store)) = (
            self.hermes.index_path.clone(),
            self.hermes
                .key_store
                .as_ref()
                .map(|handle| Arc::clone(&handle.0)),
        ) else {
            return attach;
        };
        let known = Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    folders_of_filed_files(&index_path, store.as_ref(), &files)
                })
                .await
                .unwrap_or_default()
            },
            |places| {
                Message::Mail(ncrs_mail_view::Message::Compose(
                    ncrs_mail_view::ComposeMessage::FiledIn(places),
                ))
            },
        );
        Task::batch([attach, known])
    }

    pub(in crate::app) fn close_mail(&mut self) {
        let was_open = self.open_pages();
        if let Some(state) = self.mail.as_ref() {
            self.mail_last_read.sync = ncrs_mail_view::sync_text(state, self.mail_view_ctx(&[]));
        }
        self.mail = None;
        if self.shown_tab == ShownTab::Mail {
            self.shown_tab = ShownTab::Panels;
        }
        self.follow_opened_pages(was_open);
    }

    fn look_up_mail(
        &mut self,
        find: impl FnOnce(&ncrs_index::Index) -> Option<ncrs_index::DocumentId> + Send + 'static,
        answer: fn(Option<MailRef>) -> Message,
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
            answer,
        )
    }

    pub(in crate::app) fn show_mail(&mut self, id: ncrs_index::DocumentId) -> Task<Message> {
        self.look_up_mail(move |_| Some(id), Message::MailLookedUp)
    }

    /// The mail the box of a file points at: Esc leaves it for the file, not for the mail list.
    pub(in crate::app) fn show_mail_from_file(
        &mut self,
        id: ncrs_index::DocumentId,
    ) -> Task<Message> {
        self.look_up_mail(move |_| Some(id), Message::MailFromFileLookedUp)
    }

    pub(in crate::app) fn mail_from_file_looked_up(
        &mut self,
        found: Option<MailRef>,
    ) -> Task<Message> {
        let task = self.mail_looked_up(found);
        if let Some(state) = self.mail.as_mut() {
            state.back_to_list = false;
        }
        task
    }

    /// The mail a file came with or left with. When it did both, the newest is read and a menu
    /// asks which one is meant.
    pub(in crate::app) fn show_mail_of_file(&mut self, file: &Path) -> Task<Message> {
        let (Some(index_path), Some(store)) = (
            self.hermes.index_path.clone(),
            self.hermes
                .key_store
                .as_ref()
                .map(|handle| Arc::clone(&handle.0)),
        ) else {
            return self.mail_looked_up(None);
        };
        let path = file.to_path_buf();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    find_mails_of_file(&index_path, store.as_ref(), &path)
                })
                .await
                .unwrap_or_default()
            },
            std::convert::identity,
        )
        .then(|mails| {
            let looked_up = Task::done(Message::MailLookedUp(
                mails.first().map(|(mail, _)| mail.clone()),
            ));
            if mails.len() > 1 {
                looked_up.chain(Task::done(Message::Mail(
                    ncrs_mail_view::Message::WhichMail(mails),
                )))
            } else {
                looked_up
            }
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
        let reload = match &message {
            ncrs_mail_view::Message::Event(event) => {
                ncrs_mail_view::keep_failures(&mut self.mail_last_read.failures, event);
                self.keep_progress(event);
                self.reload_mail_facts_after(event)
            }
            _ => Task::none(),
        };
        let changed = match &message {
            ncrs_mail_view::Message::Event(ncrs_mail_view::MailEvent::Changed {
                account,
                folder,
            }) => Some((account.clone(), folder.clone())),
            _ => None,
        };
        // The filing looks at what the sync brought in: rules that run by themselves go on.
        let filing = changed.map(|(account, folder)| {
            self.run_hermes_flow(|hermes, hermes_ctx| {
                (
                    ncrs_hermes_ui::mail_changed(hermes, &account, &folder, hermes_ctx),
                    Vec::new(),
                )
            })
        });
        let Some(ctx) = self.mail_ctx().filter(|_| self.mail.is_some()) else {
            return Task::batch([reload].into_iter().chain(filing));
        };
        let placed_files = matches!(
            &message,
            ncrs_mail_view::Message::FiledOnce { result: Ok(placed), .. }
                | ncrs_mail_view::Message::Saved(Ok(placed))
                if !placed.is_empty()
        );
        let Some(state) = self.mail.as_mut() else {
            return reload;
        };
        let (task, actions) = ncrs_mail_view::update(state, message, &ctx);
        self.sync_mail_panels();
        let blocked = self.sync_blocked_accounts();
        let reloaded = if placed_files {
            self.reload_panels()
        } else {
            Task::none()
        };
        let asked: Vec<Task<Message>> = actions
            .into_iter()
            .map(|action| self.run_mail_action(action, &ctx))
            .collect();
        Task::batch(
            [task.map(Message::Mail), blocked, reloaded, reload]
                .into_iter()
                .chain(asked)
                .chain(filing),
        )
    }

    /// What the read of folders has come to, kept for the Accounts page while no tab shows it.
    fn keep_progress(&mut self, event: &ncrs_mail_view::MailEvent) {
        use ncrs_mail_view::MailEvent;
        let kept = &mut self.mail_last_read.progress;
        match event {
            MailEvent::Progress(progress) if progress.done < progress.of => {
                let started = match kept {
                    Some((known, started)) if known.account == progress.account => *started,
                    _ => self.wall_clock.now(),
                };
                *kept = Some((progress.clone(), started));
            }
            MailEvent::Progress(progress) => {
                if kept
                    .as_ref()
                    .is_some_and(|(known, _)| known.account == progress.account)
                {
                    *kept = None;
                }
            }
            MailEvent::Online { account } | MailEvent::Failed { account, .. } => {
                if kept
                    .as_ref()
                    .is_some_and(|(known, _)| known.account == *account)
                {
                    *kept = None;
                }
            }
            MailEvent::Changed { .. } => {}
        }
    }

    /// The figures of the Accounts page come from the index: they are read again when the sync
    /// brings mails in, a busy sync at most every 15 seconds.
    fn reload_mail_facts_after(&mut self, event: &ncrs_mail_view::MailEvent) -> Task<Message> {
        use ncrs_mail_view::MailEvent;
        let now = self.wall_clock.now();
        match event {
            MailEvent::Online { .. } => {}
            MailEvent::Changed { .. } => {
                let recent = self.mail_last_read.facts_reloaded_at.is_some_and(|last| {
                    now.duration_since(last)
                        .is_ok_and(|passed| passed < FACTS_RELOAD_EVERY)
                });
                if recent {
                    return Task::none();
                }
            }
            MailEvent::Progress(_) | MailEvent::Failed { .. } => return Task::none(),
        }
        let Some(state) = self.settings.page.as_mut() else {
            return Task::none();
        };
        state.mail_facts_requested = false;
        self.mail_last_read.facts_reloaded_at = Some(now);
        self.load_mail_facts()
    }

    fn run_mail_action(&mut self, action: Ask, ctx: &ncrs_mail_view::Ctx) -> Task<Message> {
        match action {
            Ask::ShowFile(path) => {
                self.shown_tab = ShownTab::Panels;
                self.reveal_file(&path)
            }
            Ask::OpenAccounts { account } => {
                let opened = self.show_setting(crate::messages::SettingsFeature::Servers, None);
                match account {
                    Some(id) => {
                        let chosen = self.update(Message::Settings(
                            crate::messages::SettingsMessage::Accounts(
                                ncrs_settings::accounts::AccountsMessage::Select(id),
                            ),
                        ));
                        Task::batch([opened, chosen])
                    }
                    None => opened,
                }
            }
            Ask::ShowActivity => self.show_hermes_page(HermesPage::Activity),
            Ask::ShowMail(id) => self.show_mail(id),
            Ask::StartHermes => self.open_index_setup(),
            Ask::OpenSpace => self.open_space(),
            Ask::RestartSync => {
                self.mail_last_read.failures.clear();
                self.mail_last_read.progress = None;
                self.mail_last_read.generation += 1;
                Task::none()
            }
            Ask::SetExplanationHidden(hidden) => {
                if let Some(path) = self.config_path.as_deref() {
                    let _written =
                        ncrs_config::config::write_filing_explanation_hidden(path, hidden);
                }
                self.filing_explanation_hidden = hidden;
                Task::none()
            }
            Ask::AllowImagesFrom(sender) => {
                // The tab keeps the sender for this session; the file keeps it for the next.
                if let Some(path) = self.config_path.as_deref() {
                    let _written = ncrs_config::config::write_images_allowed(path, &sender);
                }
                if !self.mail_images_always.contains(&sender) {
                    self.mail_images_always.push(sender);
                }
                Task::none()
            }
            // Hermes does not select a rule by its id yet: the link opens the rules page.
            Ask::OpenRule(_) => self.show_hermes_page(HermesPage::Sorting),
            Ask::OpenFilingPlan(source) => self.open_mail_filing_plan(source),
            Ask::RuleFromMail(mail) => self.run_hermes_flow(|hermes, hermes_ctx| {
                ncrs_hermes_ui::open_rule_form(hermes, None, Some(mail.id), None, hermes_ctx)
            }),
            Ask::SaveAttachments {
                mail,
                parts,
                replace,
            } => self.save_mail_attachments(mail, parts, replace, ctx),
            Ask::PickAttachment => (self.pick_file)(crate::system_dialogs::FilePick::Attachment)
                .map(|picked| {
                    Message::Mail(ncrs_mail_view::Message::Compose(
                        ncrs_mail_view::ComposeMessage::AttachmentPicked(picked),
                    ))
                }),
            Ask::FileMailTo {
                mail,
                target,
                subfolder,
                move_after,
            } => self.file_mail_once(mail, (target, subfolder), move_after),
            Ask::OpenMailboxMenu => self.request_volume_menu(self.mail_side, false),
            Ask::LeaveForm => {
                self.panels.active = self.mail_side.other();
                Task::none()
            }
            Ask::OpenedPreview => {
                self.panels.active = self.mail_side.other();
                self.sync_mail_focus();
                Task::none()
            }
            Ask::ClosedPreview => {
                self.panels.active = self.mail_side;
                self.sync_mail_focus();
                Task::none()
            }
            Ask::SwitchPanel => {
                self.panels.active = self.panels.active.other();
                self.sync_mail_focus();
                Task::none()
            }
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
        replace: Vec<PathBuf>,
        ctx: &ncrs_mail_view::Ctx,
    ) -> Task<Message> {
        let Some(folder) = ctx.save_folder.clone() else {
            return Task::none();
        };
        let source = Arc::clone(&ctx.source);
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    for path in replace.iter().filter(|path| {
                        path.parent() == Some(folder.as_path())
                            && path.file_name().is_some_and(|name| {
                                std::path::Path::new(name).components().count() == 1
                            })
                    }) {
                        std::fs::remove_file(path).map_err(|error| {
                            ncrs_mail_view::SourceError::Failed(error.to_string())
                        })?;
                    }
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
                    wanted
                        .iter()
                        .map(|part| source.fetch_attachment(&mail, part, &folder))
                        .collect::<Result<Vec<_>, _>>()
                })
                .await
                .unwrap_or_else(|err| Err(ncrs_mail_view::SourceError::Failed(err.to_string())))
            },
            |result| Message::Mail(ncrs_mail_view::Message::Saved(result)),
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

    /// The Mail tab that waits for the index (Hermes makes it) is started again once it is there.
    pub(in crate::app) fn restart_mail_once_the_index_exists(&mut self) -> Task<Message> {
        let waiting = self.mail.as_ref().is_some_and(|state| state.no_index);
        let exists = self.hermes.index_path.as_deref().is_some_and(Path::exists);
        if waiting && exists {
            return self.replace_mail_accounts(self.mail_accounts.clone());
        }
        Task::none()
    }

    /// The accounts changed: the source is built anew, and an open tab starts over on it.
    pub(in crate::app) fn replace_mail_accounts(
        &mut self,
        accounts: Vec<ncrs_config::config::MailAccount>,
    ) -> Task<Message> {
        self.mail_accounts = accounts;
        self.mail_last_read = MailLastRead {
            generation: self.mail_last_read.generation + 1,
            ..MailLastRead::default()
        };
        self.mail_source = None;
        if self.mail.is_none() {
            return Task::none();
        }
        self.mail = None;
        self.start_mail(|ctx| ncrs_mail_view::open(Scope::AllInboxes, ctx))
    }
}

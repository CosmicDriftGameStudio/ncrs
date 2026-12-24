use crate::app::*;
use ncrs_ui_kit::page::keys::PageKey;

impl App {
    /// Replaces nothing: the caller has dropped any module and pipeline before.
    pub(in crate::app) fn start_filing_module(&mut self, filing: &Filing) -> Task<Message> {
        self.run_hermes_flow(|hermes, ctx| ncrs_hermes_ui::start_filing_module(hermes, filing, ctx))
    }

    /// Opens the dialog that sets up the index, from every button that needs it.
    pub(in crate::app) fn open_index_setup(&mut self) -> Task<Message> {
        self.update_hermes_plain(Message::HermesOverview(
            HermesOverviewMessage::OpenIndexSetup,
        ))
    }

    pub(in crate::app) fn apply_saved_filing(
        &mut self,
        filing: Filing,
    ) -> (SavedFilingApplies, Task<Message>) {
        let (applies, outcome) =
            self.with_hermes(|hermes, ctx| ncrs_hermes_ui::apply_saved_filing(hermes, filing, ctx));
        (applies, self.run_hermes_outcome(outcome))
    }

    pub(in crate::app) fn apply_ai_change(
        &mut self,
        filing: Filing,
    ) -> (SavedFilingApplies, Task<Message>) {
        let (applies, outcome) =
            self.with_hermes(|hermes, ctx| ncrs_hermes_ui::apply_ai_change(hermes, filing, ctx));
        (applies, self.run_hermes_outcome(outcome))
    }

    pub(in crate::app) fn filing_restarted(&mut self, generation: u64) -> Task<Message> {
        self.run_hermes_flow(|hermes, ctx| {
            ncrs_hermes_ui::filing_restarted(hermes, generation, ctx)
        })
    }

    /// The file or folder under the cursor of the active panel, for the Hermes
    /// commands: not the `..` row.
    fn hermes_cursor_entry(&self) -> Option<&fs::FileEntry> {
        self.active_panel()
            .selected_entry()
            .filter(|entry| !entry.is_parent)
    }

    /// What the Hermes entry of the context menu checks for the cursor row.
    pub(in crate::app) fn hermes_facts(&self) -> HermesFacts {
        let cursor = self.hermes_cursor_entry().map(|entry| {
            let roles = self.hermes.cursor_roles(&entry.path);
            HermesCursor {
                is_dir: entry.is_dir,
                excluded: self.hermes.cursor_is_excluded(&entry.path, entry.is_dir),
                is_source: roles.is_source,
                is_target: roles.is_target,
                lies_in_an_indexed_folder: roles.lies_in_an_indexed_folder,
                has_read_error: self.hermes.hermes_column.state_of(&entry.path)
                    == Some(ncrs_ui_kit::hermes_state::HermesFileState::Error),
            }
        });
        HermesFacts {
            ready: self.hermes.is_ready(),
            active: self.hermes.is_active(),
            has_live_pipeline: self.hermes.live_pipeline().is_some(),
            cursor,
        }
    }

    pub(in crate::app) fn hermes_action_enabled(&self, action: HermesAction) -> bool {
        self.hermes_facts().action_enabled(action)
    }

    pub(in crate::app) fn update_hermes_file(
        &mut self,
        message: HermesFileMessage,
    ) -> Task<Message> {
        if message == HermesFileMessage::FileOnce {
            return self.ask_how_to_file();
        }
        let action_sources = if matches!(message, HermesFileMessage::ProcessAgain) {
            self.action_sources()
        } else {
            Vec::new()
        };
        let mut hermes = std::mem::take(&mut self.hermes);
        let mut ctx = self.hermes_ctx(&hermes);
        ctx.action_sources = action_sources;
        let asked = ncrs_hermes_ui::update(
            &mut hermes,
            ncrs_hermes_ui::Message::HermesFile(message),
            &ctx,
        );
        drop(ctx);
        self.hermes = hermes;
        asked.map_or_else(Task::none, |outcome| self.run_hermes_outcome(outcome))
    }

    /// Opens the dialog that files the folder under the cursor one time.
    fn ask_how_to_file(&mut self) -> Task<Message> {
        if !self.hermes_action_enabled(HermesAction::FileOnce) {
            return Task::none();
        }
        let folder = self.hermes_cursor_entry().and_then(|entry| {
            if entry.is_dir {
                Some(entry.path.clone())
            } else {
                entry.path.parent().map(std::path::Path::to_path_buf)
            }
        });
        self.open_once_dialog(folder)
    }

    pub(in crate::app) fn open_once_dialog(&mut self, folder: Option<PathBuf>) -> Task<Message> {
        ncrs_hermes_ui::open_source_dialog(
            &mut self.hermes,
            folder,
            ncrs_hermes_ui::SourceDialogKind::Once,
        )
        .map(Message::from)
    }

    fn hermes_ctx(&self, hermes: &ncrs_hermes_ui::Hermes) -> ncrs_hermes_ui::Ctx<'_> {
        let side = self.panels.active;
        let panel = self.panel(side);
        ncrs_hermes_ui::Ctx {
            lang: self.lang,
            kinds: &self.kinds,
            start_over_dialog_open: self.start_over_dialog,
            hermes_is_restarting: hermes.is_restarting(),
            file_list_tags: &self.file_list_tags,
            filing_status_shortcut: self
                .keymap
                .shortcut_label(&Message::FilingStatus(FilingStatusMessage::OpenQuestion)),
            active_panel_path: &panel.path,
            other_panel_path: &self.panel(side.other()).path,
            search_open: self.search.open,
            jobs_busy: self.jobs.is_busy(),
            // Locked, the background filing waits without a word.
            watching_allowed: self.changes_allowed(),
            trash: ncrs_hermes_ui::Bin(Arc::clone(&self.trash)),
            filing_tab_source: ncrs_filing_view::busy_source(&self.filing_view),
            config_path: self.config_path.as_deref(),
            mail_accounts: &self.mail_accounts,
            mail_server: self.mail_server(),
            home: &self.home,
            now: self.wall_clock.now(),
            panels: [
                self.panel_facts(PanelSide::Left),
                self.panel_facts(PanelSide::Right),
            ],
            cursor_row: self
                .hermes_cursor_entry()
                .map(|entry| (entry.path.as_path(), entry.is_dir)),
            overlay_open: self.overlay_is_open(),
            action_sources: Vec::new(),
            mail_folders: self.mail_folder_choices(),
            view: self.hermes_view_ctx(),
        }
    }

    fn mail_folder_choices(&self) -> Vec<ncrs_hermes_ui::ctx::MailFolderChoice> {
        self.mail.as_ref().map_or_else(Vec::new, |mail| {
            mail.mailboxes
                .iter()
                .map(|mailbox| ncrs_hermes_ui::ctx::MailFolderChoice {
                    account: mailbox.account.clone(),
                    folder: mailbox.folder.clone(),
                    label: mailbox.folder_label.clone(),
                })
                .collect()
        })
    }

    fn panel_facts(&self, side: PanelSide) -> ncrs_hermes_ui::ctx::PanelFacts<'_> {
        let panel = self.panel(side);
        ncrs_hermes_ui::ctx::PanelFacts {
            side,
            directory: &panel.path,
            request_id: panel.request_id,
            readable: !panel.loading && !panel.is_virtual(),
            visible: panel
                .entries
                .iter()
                .skip(panel.scroll_offset)
                .take(panel.rows_in_view(self.visible_rows))
                .map(|entry| ncrs_hermes_ui::ctx::VisibleEntry {
                    path: &entry.path,
                    is_dir: entry.is_dir,
                    is_parent: entry.is_parent,
                })
                .collect(),
        }
    }

    /// Runs `step` on the Hermes pages. The state is taken out for it, since
    /// the context borrows the rest of the app. The context reads nothing of
    /// the pages themselves: the update looks at those as they are while it
    /// runs.
    pub(in crate::app) fn with_hermes<R>(
        &mut self,
        step: impl FnOnce(&mut ncrs_hermes_ui::Hermes, &ncrs_hermes_ui::Ctx<'_>) -> R,
    ) -> R {
        let mut hermes = std::mem::take(&mut self.hermes);
        let ctx = self.hermes_ctx(&hermes);
        let outcome = step(&mut hermes, &ctx);
        self.hermes = hermes;
        outcome
    }

    /// Runs a flow of the Hermes pages and then the actions it asked for.
    pub(in crate::app) fn run_hermes_flow(
        &mut self,
        step: impl FnOnce(
            &mut ncrs_hermes_ui::Hermes,
            &ncrs_hermes_ui::Ctx<'_>,
        ) -> ncrs_hermes_ui::Outcome,
    ) -> Task<Message> {
        let outcome = self.with_hermes(step);
        self.run_hermes_outcome(outcome)
    }

    pub(in crate::app) fn run_hermes_outcome(
        &mut self,
        (task, actions): ncrs_hermes_ui::Outcome,
    ) -> Task<Message> {
        let mut tasks = vec![task.map(Message::from)];
        for action in actions {
            tasks.push(self.run_hermes_action(action));
        }
        Task::batch(tasks)
    }

    fn run_hermes_action(&mut self, action: ncrs_hermes_ui::Action) -> Task<Message> {
        use ncrs_hermes_ui::Action as Ask;
        match action {
            Ask::OpenAccounts => self.show_setting(crate::messages::SettingsFeature::Servers, None),
            Ask::RevealFile(path) => self.reveal_file(&path),
            Ask::CopyText(text) => iced::clipboard::write(text),
            Ask::OpenOcrModels => self.update_settings(SettingsMessage::OpenOcrModels),
            Ask::ShowMailOfFile(path) => self.show_mail_of_file(&path),
            Ask::FilingRestarted(generation) => self.filing_restarted(generation),
            Ask::CloseContextMenu => {
                self.close_context_menu();
                Task::none()
            }
            Ask::RunUndone(run) => self.update_filing_tab(ncrs_filing_view::Message::Mail(
                ncrs_filing_view::MailMessage::RunUndone(run),
            )),
            Ask::ShowNotice(text) => self.show_notice(text),
            Ask::ShowError(detail) => {
                let shown = if detail == ncrs_core::INDEX_NOT_OPEN {
                    self.lang.text(Msg::IndexNotOpen).to_owned()
                } else {
                    detail
                };
                self.set_status_error(&shown);
                Task::none()
            }
            Ask::RefreshDocumentsFacts => self.refresh_documents_facts(),
            Ask::EnsureAiModel => {
                self.ensure_ai_model();
                Task::none()
            }
            Ask::RequestHermesCounts => self
                .with_hermes(ncrs_hermes_ui::request_hermes_counts)
                .map(Message::from),
            Ask::ReadTextlessAgain => {
                self.read_textless_again(super::textless::TextlessSearch::Quiet)
            }
            Ask::ReadPathsAgain(paths) => self.run_hermes_flow(|hermes, ctx| {
                ncrs_hermes_ui::read_paths_again(hermes, paths, ctx)
            }),
            Ask::ShowPage(page) => self.show_hermes_page(page),
            Ask::ChangeProtection(begin) => self.run_hermes_flow(|hermes, ctx| {
                ncrs_hermes_ui::change_protection(hermes, begin, ctx)
            }),
            Ask::OpenStartOverDialog(focus) => {
                self.dialog_focus = focus;
                self.start_over_dialog = true;
                Task::none()
            }
            Ask::CloseStartOverDialog => {
                self.start_over_dialog = false;
                Task::none()
            }
            Ask::SetLoad(load) => {
                self.update_settings(SettingsMessage::Change(SettingChange::Load(load)))
            }
            Ask::RestartHermesModule => self.run_hermes_flow(ncrs_hermes_ui::restart_hermes_module),
            Ask::SetTagExceptions(exceptions) => {
                self.tag_exceptions = exceptions;
                Task::none()
            }
            Ask::ChangeFileListTags(tags) => {
                self.update_settings(SettingsMessage::Change(SettingChange::FileListTags(tags)))
            }
            Ask::OpenSearchFor { spec, report } => self.open_search_for(&spec, report),
            Ask::PickExportFolder(start_in) => (self.pick_folder)(&start_in)
                .map(|folder| Message::SavedQueries(SavedQueriesMessage::FolderPicked(folder))),
            Ask::PickRuleSubfolder(start_in) => (self.pick_folder)(&start_in).map(|folder| {
                Message::Rules(ncrs_hermes_ui::RulesMessage::Form(
                    ncrs_hermes_ui::RuleFormMessage::SubfolderPicked(folder),
                ))
            }),
            Ask::PickSourceFolder(start_in) => self.pick_granted_folder(start_in, |folder| {
                Message::Sorting(ncrs_hermes_ui::SortingMessage::FolderPicked(folder))
            }),
            Ask::PickTargetFolder(start_in) => self.pick_granted_folder(start_in, |folder| {
                Message::Targets(ncrs_hermes_ui::TargetsMessage::FolderPicked(folder))
            }),
            Ask::OpenPlan { source, once } => self.open_filing_plan(source, once),
            Ask::OpenPlanAt { source, file } => self.open_filing_plan_at(source, &file),
            Ask::OpenMailPlan(source) => self.open_mail_filing_plan(source),
            Ask::ShowMail(mail) => self.show_mail(mail),
            Ask::RulesChanged => self.update_filing_tab(ncrs_filing_view::Message::RulesChanged),
            Ask::StartJobWithProgress(start) => {
                self.start_job_with_progress(start.job, start.build)
            }
            Ask::FinishJob => {
                self.jobs.finish();
                Task::none()
            }
            Ask::ClearJobProgress => {
                self.job_progress = None;
                Task::none()
            }
            Ask::ReloadPanels => self.reload_panels(),
            Ask::LeaveList => self.update_settings(SettingsMessage::SetFocus(
                ncrs_settings::focus::Focus::default(),
            )),
            Ask::NextArea { back } => {
                self.settings_focus_key(FocusKey::Page(PageKey::NextStop { back }))
            }
        }
    }

    /// Asks for a folder and keeps its access for the next start; `picked` is
    /// the message the answer goes to.
    pub(in crate::app) fn pick_granted_folder(
        &mut self,
        start_in: Option<PathBuf>,
        picked: fn(Option<PathBuf>) -> Message,
    ) -> Task<Message> {
        let first_folder = start_in.unwrap_or_else(|| self.home.clone());
        let sandbox = self
            .sandbox
            .grants_dir
            .clone()
            .map(|dir| (dir, self.sandbox.grant));
        (self.pick_folder)(&first_folder)
            .then(move |folder| folder_chosen(folder, sandbox.clone(), picked))
    }

    /// The model the field AI asks: the server of an own-server setting, else the
    /// local model. A cached one is dropped when the setting changes.
    pub(in crate::app) fn ensure_ai_model(&mut self) {
        let setting = self.hermes.filing_config.ai.clone();
        if !self.hermes.filing_config.hermes_on() {
            self.hermes_model = None;
            self.hermes_model_setting = None;
            return;
        }
        if self.hermes_model.is_some() && self.hermes_model_setting.as_ref() == Some(&setting) {
            return;
        }
        let Some(index_path) = self.hermes.index_path.as_deref() else {
            return;
        };
        match crate::filing::chat_model(&setting, self.hermes.filing_config.load, index_path) {
            Ok(model) => {
                self.hermes_model = Some(model);
                self.hermes_model_setting = Some(setting);
            }
            Err(_) => {
                self.hermes_model = None;
                self.hermes_model_setting = None;
            }
        }
    }

    /// What the Index page needs to read its figures: the index handle, `Nothing` when
    /// Hermes has none to give, `Starting` while it is on its way.
    pub(in crate::app) fn documents_access(&self) -> DocumentsAccess {
        let filing = &self.hermes.filing_config;
        match self.hermes.filing.as_ref() {
            None if filing.enabled || self.hermes.is_restarting() => DocumentsAccess::Starting,
            None => DocumentsAccess::Nothing,
            Some(module) => match module.chat_access() {
                Some(access) => DocumentsAccess::Ready(Box::new(access)),
                None if self.hermes.is_restarting() || module.is_starting() => {
                    DocumentsAccess::Starting
                }
                None => DocumentsAccess::Nothing,
            },
        }
    }
}

/// The chosen folder keeps its access for the next start; a failure to save it
/// is shown, the answer goes on with the access the dialog just gave.
type SaveGrant = fn(&Path, &Path) -> Result<(), String>;

fn folder_chosen(
    folder: Option<PathBuf>,
    sandbox: Option<(PathBuf, SaveGrant)>,
    picked: fn(Option<PathBuf>) -> Message,
) -> Task<Message> {
    let (Some(chosen), Some((dir, grant))) = (folder.clone(), sandbox) else {
        return Task::done(picked(folder));
    };
    let saved = chosen.clone();
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || grant(&dir, &saved))
                .await
                .unwrap_or_else(|failure| Err(failure.to_string()))
        },
        move |result| (chosen.clone(), result),
    )
    .then(move |(granted, result)| match result {
        Ok(()) => Task::done(picked(Some(granted))),
        Err(reason) => Task::batch([
            Task::done(Message::Grant(GrantMessage::Saved {
                folder: granted.clone(),
                result: Err(reason),
            })),
            Task::done(picked(Some(granted))),
        ]),
    })
}

/// What the Index page can read its figures from.
pub(in crate::app) enum DocumentsAccess {
    Ready(Box<ncrs_filing::chat_work::ChatAccess>),
    /// Hermes is on its way: the page asks again later.
    Starting,
    Nothing,
}

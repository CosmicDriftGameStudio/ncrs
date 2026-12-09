use super::hermes_pages::hermes_page_of;
use crate::app::*;
use iced::widget::column;

/// How often the bar of a model download reads the byte counter.
pub(in crate::app) const DOWNLOAD_BAR_EVERY: std::time::Duration =
    std::time::Duration::from_millis(250);

/// A document without text only gains from the new OCR models when it is a scan: a picture or
/// a PDF. Everything else has no text by nature, and queueing it again would run the whole
/// pipeline over it for nothing.
pub(in crate::app) fn only_what_ocr_reads(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    paths
        .into_iter()
        .filter(|path| {
            ncrs_intake::is_image_file(path)
                || path
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("pdf"))
        })
        .collect()
}

impl App {
    pub(in crate::app) fn settings_view<'a>(
        &'a self,
        state: &'a settings_ui::SettingsState,
    ) -> settings_ui::SettingsView<'a> {
        let overview = self.overview_facts();
        settings_ui::SettingsView {
            facts: self.documents_facts(&overview, state),
            favourites: self.favourites_facts(),
            repos_scan: self.repos_scan_facts(),
            state,
            preset: self.theme_preset,
            vscode_theme: self.vscode_theme.as_deref(),
            filing: &self.hermes.filing_config,
            servers: &self.saved_servers,
            home: &self.home,
            keys_changed: KeyAction::ALL
                .iter()
                .filter(|&&action| !self.keymap.has_built_in_keys(action))
                .count(),
            updates_listed: ncrs_updates::CHECK_AVAILABLE,
            entitlement: self.store_entitlement(),
            full_price: self.store.price(),
            protection: Some(self.protection_panel(&overview)),
            lang: self.lang,
            palette: &self.palette,
        }
    }

    /// The protection of the index as the settings page shows it.
    fn protection_panel(&self, facts: &OverviewFacts) -> settings_ui::ProtectionPanel {
        let text = hermes_overview_ui::protection_text(facts, self.lang);
        settings_ui::ProtectionPanel {
            state: text.state.unwrap_or_default().to_owned(),
            good: text.good,
            locked: text.locked,
            sentence: text.sentence.to_owned(),
            failure: text.failure,
            buttons: hermes_overview_ui::protection_actions(facts)
                .into_iter()
                .map(|action| settings_ui::ProtectionButton {
                    label: action.label,
                    enabled: action.enabled,
                    primary: action.primary,
                })
                .collect(),
        }
    }

    pub(in crate::app) fn settings_ctx(&self) -> ncrs_settings::Ctx<'_> {
        ncrs_settings::Ctx {
            lang: self.lang,
            keymap: &self.keymap,
            config_path: self.config_path.as_deref(),
            home: &self.home,
            sandbox_active: self.sandbox.active,
            blocking_overlay_open: self.blocking_overlay_is_open(),
            dialog_open: self.dialog_is_open(),
            ocr_models_dir: self
                .hermes
                .index_path
                .as_deref()
                .and_then(crate::filing::ocr_models_dir),
            ai_models_dir: self
                .hermes
                .index_path
                .as_deref()
                .and_then(crate::filing::ai_models_dir),
            file_list_tags: &self.file_list_tags,
            hermes_on: self.hermes.filing_config.hermes_on(),
            usage_log: self
                .hermes
                .index_path
                .as_deref()
                .and_then(std::path::Path::parent)
                .map(ncrs_ai::usage_log_path),
            git_shortcuts: ncrs_git_view::commands(self.lang, &self.git_keys)
                .into_iter()
                .map(|(label, keys)| ncrs_settings::GitShortcut { label, keys })
                .collect(),
            services: ncrs_settings::Services {
                fetch_extension: self.fetch_extension,
                install_theme: self.install_theme,
                download_ocr_models: self.download_ocr_models,
                download_ai_model: self.download_ai_model,
                check_ai_server: ncrs_settings::check_ai_server,
                store_ai_key: ncrs_settings::store_ai_key,
                check_mail: ncrs_settings::accounts::jobs::check_connection,
                sign_in_outlook: ncrs_settings::accounts::jobs::sign_in_outlook,
                open_link: ncrs_settings::accounts::jobs::open_link,
            },
            mail_secrets: std::sync::Arc::clone(&self.mail_secrets),
        }
    }

    /// Runs `step` on the settings. The state is taken out for it, since the
    /// context borrows the rest of the app; the overlay facts are read before,
    /// while the settings' own dialogs still count.
    pub(in crate::app) fn with_settings<R>(
        &mut self,
        step: impl FnOnce(&mut ncrs_settings::Settings, &ncrs_settings::Ctx<'_>) -> R,
    ) -> R {
        let blocking_overlay_open = self.blocking_overlay_is_open() || self.page_dialog_is_open();
        let dialog_open = self.dialog_is_open();
        let mut settings = std::mem::take(&mut self.settings);
        let outcome = step(
            &mut settings,
            &ncrs_settings::Ctx {
                blocking_overlay_open,
                dialog_open,
                ..self.settings_ctx()
            },
        );
        self.settings = settings;
        outcome
    }

    fn run_settings(&mut self, message: ncrs_settings::Message) -> Task<Message> {
        let (task, actions) =
            self.with_settings(|settings, ctx| ncrs_settings::update(settings, message, ctx));
        self.run_settings_actions(task, actions)
    }

    pub(in crate::app) fn run_settings_actions(
        &mut self,
        task: Task<ncrs_settings::Message>,
        actions: Vec<ncrs_settings::Action>,
    ) -> Task<Message> {
        let mut tasks = vec![task.map(Message::from_settings)];
        for action in actions {
            tasks.push(self.run_settings_action(action));
        }
        tasks.push(self.sync_hermes_page());
        tasks.push(self.load_documents_facts());
        tasks.push(self.load_mail_facts());
        Task::batch(tasks)
    }

    fn run_settings_action(&mut self, action: ncrs_settings::Action) -> Task<Message> {
        use ncrs_settings::Action as Ask;
        match action {
            Ask::CloseContextMenu => {
                self.close_context_menu();
                Task::none()
            }
            Ask::SetDialogFocus(focus) => {
                self.dialog_focus = focus;
                Task::none()
            }
            Ask::ShowNotice(text) => self.show_notice(text),
            Ask::PickProgram { kind, apps_only } => (self.pick_file)(FilePick::Program {
                apps_only,
            })
            .map(move |path| Message::Settings(SettingsMessage::ProgramPicked { kind, path })),
            Ask::PickRuleProgram { row, apps_only } => {
                (self.pick_file)(FilePick::Program { apps_only }).map(move |path| {
                    Message::Settings(SettingsMessage::TypeRule(
                        settings_ui::TypeRuleEdit::Picked { row, path },
                    ))
                })
            }
            Ask::PickThemeFile => (self.pick_file)(FilePick::ThemeFile)
                .map(|path| Message::Settings(SettingsMessage::ThemeFilePicked(path))),
            Ask::OpenIndexSetup => self.open_index_setup(),
            Ask::OpenConfigFile => self.update(Message::OpenConfigFile),
            Ask::ReloadConfig => self.update(Message::ReloadConfig),
            Ask::OpenServerAdd => self.update(Message::Remote(RemoteMessage::OpenAdd)),
            Ask::OpenServer(url) => self.update(Message::Remote(RemoteMessage::OpenServer(url))),
            Ask::Protection(position) => {
                let facts = self.overview_facts();
                match hermes_overview_ui::protection_actions(&facts)
                    .into_iter()
                    .nth(position)
                {
                    Some(button) => self.update(Message::HermesOverview(button.message)),
                    None => Task::none(),
                }
            }
            Ask::Apply { change, config } => self.apply_setting(change, *config),
            Ask::ApplyLook(config) => {
                self.apply_look(*config);
                Task::none()
            }
            Ask::KeymapChanged(keymap) => {
                self.keymap = keymap;
                self.refresh_function_keys();
                Task::none()
            }
            Ask::PickFolder(kind) => self.pick_read_folder(kind),
            Ask::AddFavourite(path) => self.add_picked_favourite(path),
            Ask::EditFavourites(edit) => {
                self.edit_favourites(edit);
                Task::none()
            }
            Ask::GrantFolder { kind, path } => self.grant_read_folder(kind, path),
            Ask::HermesNotTurnedOn(reason) => {
                self.set_status_error(&reason);
                Task::none()
            }
            Ask::NotesRecovery => self.update_notes(ncrs_notes::Message::RecoveryRequested),
            Ask::ScanRepos => self.scan_repos(),
            Ask::NotesRestore(text) => self.update_notes(ncrs_notes::Message::Restore(text)),
            Ask::NotesSyncNow => self.update_notes(ncrs_notes::Message::SyncNow),
            Ask::Store(button) => self.press_store_button(button),
            Ask::TogglePause => {
                self.update(Message::FilingStatus(FilingStatusMessage::TogglePause))
            }
            Ask::AskWhyDiskFull => self.open_space(),
            Ask::ReadTextlessAgain => self.read_textless_again(),
            Ask::OpenMailInPanel(account) => self.open_inbox_of(&account),
            Ask::RemoveFolderMails { account, folders } => {
                self.remove_folder_mails(account, folders)
            }
            Ask::ShowMailSuggestions(_) => self.run_hermes_flow(|hermes, hermes_ctx| {
                ncrs_hermes_ui::open_suggest_mail(hermes, hermes_ctx)
            }),
            Ask::ShowModelInPanel(file) => self.reveal_in_active_panel(&file),
            Ask::RefreshAiModel => {
                if let Some(module) = self.hermes.filing.as_ref() {
                    module.refresh_ai_model();
                }
                Task::none()
            }
        }
    }

    /// Scans taken in before the OCR models were there hold no text; the
    /// finder runs on a blocking thread, the pipeline queues what it finds.
    fn read_textless_again(&self) -> Task<Message> {
        let Some(finder) = self
            .hermes
            .filing
            .as_ref()
            .and_then(ncrs_filing::filing::FilingModule::process_again_finder)
        else {
            return Task::none();
        };
        Task::perform(
            tokio::task::spawn_blocking(move || finder.without_text().map(only_what_ocr_reads)),
            |joined| {
                Message::HermesFile(crate::messages::HermesFileMessage::TextlessFound(
                    joined.unwrap_or_else(|err| Err(err.to_string())),
                ))
            },
        )
    }

    pub(in crate::app) fn update_settings(&mut self, message: SettingsMessage) -> Task<Message> {
        let sorting_facts = match &message {
            SettingsMessage::MailFactsLoaded(facts) => {
                Some(super::settings_facts::source_facts(facts))
            }
            _ => None,
        };
        let opens_picker = matches!(
            &message,
            SettingsMessage::Look(ncrs_settings::look::LookEdit::OpenPicker(_))
        );
        let searches = matches!(&message, SettingsMessage::SearchChanged(_));
        let run_task = self.run_settings(ncrs_settings::Message::Settings(message));
        let settings_task = if searches {
            Task::batch([run_task, self.focus_first_hit()])
        } else {
            run_task
        };
        let task = if opens_picker {
            Task::batch([settings_task, self.show_color_picker()])
        } else {
            settings_task
        };
        match sorting_facts {
            Some(facts) => Task::batch([
                task,
                Task::done(Message::Sorting(ncrs_hermes_ui::SortingMessage::MailFacts(
                    facts,
                ))),
            ]),
            None => task,
        }
    }

    /// After a search on the Appearance page the focus frame stands on the first hit.
    fn focus_first_hit(&mut self) -> Task<Message> {
        let Some(state) = self.settings.page.as_ref() else {
            return Task::none();
        };
        let view = self.settings_view(state);
        let Some(row) = settings_ui::first_hit_row(&view) else {
            return Task::none();
        };
        self.update_settings(SettingsMessage::SetFocus(
            ncrs_settings::focus::Focus::in_rows(row),
        ))
    }

    /// The keyboard goes to the picker that just opened and the page scrolls to it.
    fn show_color_picker(&mut self) -> Task<Message> {
        let Some(state) = self
            .settings
            .page
            .as_ref()
            .filter(|page| page.look.picker.is_some())
        else {
            return Task::none();
        };
        let view = self.settings_view(state);
        let picker_row = settings_ui::focus_facts(&view).and_then(|(_, _, rows)| {
            rows.iter()
                .position(|row| matches!(row, ncrs_ui_kit::setting_rows::RowKey::Tones { .. }))
        });
        let Some(row) = picker_row else {
            return Task::none();
        };
        let nearest = state.look.picker.as_ref().map_or(0, |open| {
            ncrs_ui_kit::color_picker::nearest_tone(view.palette.color(open.role))
        });
        Task::batch([
            self.update_settings(SettingsMessage::SetFocus(ncrs_settings::focus::Focus {
                button: nearest,
                ..ncrs_settings::focus::Focus::in_rows(row)
            })),
            settings_ui::scroll_to_row(),
        ])
    }

    /// An arrow, Enter, Space or Escape on the settings tab, as the pure
    /// `focus::step` takes it from the rows the page draws.
    pub(in crate::app) fn settings_focus_key(&mut self, key: FocusKey) -> Task<Message> {
        if let Some(task) = self.activity_detail_key(key) {
            return task;
        }
        let Some(state) = self.settings.page.as_ref() else {
            return Task::none();
        };
        // An open question takes Escape before the focus does, wherever the focus stands.
        if key == FocusKey::Escape && state.dialog_is_open() {
            return self.update(Message::Settings(SettingsMessage::Close));
        }
        // A broken config.toml puts the keyboard on "Open config.toml" until a row is entered.
        if key == FocusKey::Press
            && state.file.is_err()
            && state.focus.area == ncrs_settings::focus::Area::Pages
        {
            return self.update(Message::Settings(SettingsMessage::OpenConfigFile));
        }
        let view = self.settings_view(state);
        let facts = settings_ui::focus_facts(&view).map(|(listed, current, page_rows)| {
            let keyed_rows = match self.app_page_keys(current) {
                Some(keys) => keys,
                None => page_rows
                    .into_iter()
                    .map(|row| row.map(Message::Settings))
                    .collect(),
            };
            (listed, current, keyed_rows)
        });
        let stepped = facts.as_ref().and_then(|(listed, current, rows)| {
            ncrs_settings::focus::step(state.focus, key, listed, *current, rows)
        });
        let Some(step) = stepped else {
            return if key == FocusKey::Escape {
                self.update(Message::Settings(SettingsMessage::Close))
            } else {
                Task::none()
            };
        };
        let mut tasks = Vec::new();
        if let Some(feature) = step.select {
            tasks.push(self.update_settings(SettingsMessage::Select(feature)));
        }
        tasks.push(self.update_settings(SettingsMessage::SetFocus(step.focus)));
        if let Some(message) = step.press {
            tasks.push(self.update(message));
        }
        if let Some(field) = step.focus_field {
            tasks.push(operation::focus(field));
        } else if step.release_field {
            tasks.push(release_focus());
        }
        if step.focus.area == ncrs_settings::focus::Area::Rows {
            tasks.push(settings_ui::scroll_to_row());
        }
        Task::batch(tasks)
    }

    /// Option tapped on the tags page: the menu of the own tag whose row the keyboard is on. A
    /// row of another tag or of a group has none.
    pub(in crate::app) fn open_tags_row_menu(&mut self) -> Task<Message> {
        let Some(state) = self.settings.page.as_ref() else {
            return Task::none();
        };
        let feature = crate::messages::SettingsFeature::Tags;
        if state.feature != feature || state.focus.area != ncrs_settings::focus::Area::Rows {
            return Task::none();
        }
        let tag = self
            .app_page_keys(feature)
            .and_then(|keys| keys.into_iter().nth(state.focus.row))
            .and_then(|key| match key {
                ncrs_ui_kit::setting_rows::RowKey::Buttons(messages) => {
                    messages.into_iter().find_map(|message| match message {
                        Message::Tags(crate::messages::TagsMessage::StartRename(tag)) => Some(tag),
                        _ => None,
                    })
                }
                _ => None,
            });
        match tag {
            Some(named) => self.update(Message::Tags(crate::messages::TagsMessage::OpenRowMenu(
                named,
            ))),
            None => Task::none(),
        }
    }

    /// The box about a tag that rules use has just appeared: the keyboard goes to its default
    /// button, "Open rules".
    pub(in crate::app) fn focus_in_use_box(&mut self) -> Task<Message> {
        let feature = crate::messages::SettingsFeature::Tags;
        if self
            .settings
            .page
            .as_ref()
            .is_none_or(|state| state.feature != feature)
        {
            return Task::none();
        }
        let found = self.app_page_keys(feature).and_then(|keys| {
            keys.into_iter()
                .enumerate()
                .find_map(|(row, key)| match key {
                    ncrs_ui_kit::setting_rows::RowKey::Buttons(messages) => messages
                        .iter()
                        .position(|message| {
                            matches!(
                                message,
                                Message::Tags(crate::messages::TagsMessage::OpenRules(_))
                            )
                        })
                        .map(|button| (row, button)),
                    _ => None,
                })
        });
        match found {
            Some((row, button)) => {
                self.update_settings(SettingsMessage::SetFocus(ncrs_settings::focus::Focus {
                    button,
                    ..ncrs_settings::focus::Focus::in_rows(row)
                }))
            }
            None => Task::none(),
        }
    }

    /// The keyboard rows of a page the app fills, while one is shown.
    fn app_page_keys(
        &self,
        feature: crate::messages::SettingsFeature,
    ) -> Option<Vec<ncrs_ui_kit::setting_rows::RowKey<Message>>> {
        if !feature.is_filled_by_app() {
            return None;
        }
        if feature == crate::messages::SettingsFeature::Updates {
            let ctx = self.updates_view_ctx();
            return Some(
                ncrs_updates::keys(&self.updates, &ctx)
                    .into_iter()
                    .map(|key| key.map(Message::Updates))
                    .collect(),
            );
        }
        let page = hermes_page_of(feature)?;
        let ctx = self.hermes_view_ctx();
        Some(
            ncrs_hermes_ui::page_keys(&self.hermes, page, &ctx)
                .into_iter()
                .map(|key| key.map(Message::from))
                .collect(),
        )
    }

    pub(in crate::app) fn update_key_bindings(
        &mut self,
        message: KeyBindingsMessage,
    ) -> Task<Message> {
        self.run_settings(ncrs_settings::Message::KeyBindings(message))
    }

    pub(in crate::app) fn update_theme_fetch(
        &mut self,
        message: ThemeFetchMessage,
    ) -> Task<Message> {
        self.run_settings(ncrs_settings::Message::ThemeFetch(message))
    }

    pub(in crate::app) fn update_ocr_models(&mut self, message: OcrModelsMessage) -> Task<Message> {
        self.run_settings(ncrs_settings::Message::OcrModels(message))
    }

    pub(in crate::app) fn update_ai_model(&mut self, message: AiModelMessage) -> Task<Message> {
        self.run_settings(ncrs_settings::Message::AiModel(message))
    }

    pub(in crate::app) fn press_ai_model_button(&mut self) -> Task<Message> {
        let (task, actions) = self.with_settings(ncrs_settings::press_ai_model_button);
        self.run_settings_actions(task, actions)
    }

    /// Writes the values typed on the page and closes it.
    pub(in crate::app) fn leave_settings_page(&mut self) -> Task<Message> {
        self.update_settings(SettingsMessage::Close)
    }

    /// Values typed on the open page without Enter are written before the app
    /// ends. A wrong one keeps the page open, with the problem at its row; a
    /// second quit with the problem already shown ends the app anyway, so a
    /// wrong value can never make the app impossible to close.
    pub(in crate::app) fn quit_after_settings_page(&mut self) -> Task<Message> {
        let Some(page) = self.settings.page.as_ref() else {
            return self.quit();
        };
        if self.page_dialog_is_open() {
            return self.quit();
        }
        let problem_was_shown = !page.problems.is_empty();
        let written = self.leave_settings_page();
        if self.settings.page.is_some() {
            return if problem_was_shown {
                self.quit()
            } else {
                written
            };
        }
        written.chain(Task::done(Message::Quit))
    }

    /// The main status bar is not shown over the settings, so a job error
    /// is read in theirs.
    pub(in crate::app) fn settings_status_failure(&self) -> Option<&str> {
        self.settings
            .failure
            .as_deref()
            .or(self.job_error.as_deref())
    }

    /// What the index holds, mails included, as the Index page counts it.
    fn index_documents_read(&self, state: &settings_ui::SettingsState) -> u64 {
        let facts = self.settings_view(state).facts;
        let mails: u64 = facts
            .mail
            .accounts
            .iter()
            .map(|account| account.mails)
            .sum();
        facts.documents + mails
    }

    /// The page or dialog of the Index and Reports tabs whose keys the status bar names.
    fn settings_page_keys(
        &self,
        state: &settings_ui::SettingsState,
    ) -> Option<settings_ui::PageKeys> {
        if state.feature == ncrs_config::SettingsFeature::Reports
            && self
                .hermes
                .saved_queries
                .as_ref()
                .is_some_and(ncrs_hermes_ui::saved_queries::SavedQueries::edit_is_open)
        {
            return Some(settings_ui::PageKeys::ReportDialog);
        }
        (state.feature == ncrs_config::SettingsFeature::Index
            && settings_ui::has_no_index(&self.settings_view(state)))
        .then_some(settings_ui::PageKeys::IndexSetup)
    }

    pub(in crate::app) fn settings_area<'a>(
        &'a self,
        state: &'a settings_ui::SettingsState,
    ) -> Container<'a, Message> {
        let hermes_ctx = self.hermes_view_ctx();
        let page =
            settings_ui::view_with(&self.settings_view(state), Message::Settings, |feature| {
                let focus = state.focus.row_focus();
                if feature == crate::messages::SettingsFeature::Updates {
                    return Some(self.updates_page(focus));
                }
                let page = hermes_page_of(feature)?;
                Some(ncrs_hermes_ui::page_content(
                    &self.hermes,
                    page,
                    &hermes_ctx,
                    focus,
                    Message::from,
                    page_focus,
                ))
            });
        let space_free = self.space_free_text();
        let bar = settings_ui::status_bar(&settings_ui::StatusBar {
            changed: state.changed,
            failure: self.settings_status_failure(),
            notice: self.notice.as_deref(),
            space_free,
            mail_sync: self.file_panels_mail_sync(),
            mail_trouble: self.mail_trouble_line(),
            config_broken: state.file.is_err()
                || matches!(self.config_problem, Some(ConfigProblem::Invalid(_))),
            feature: state.feature,
            disk_warning: self.disk_warning_percent(),
            space_key: self.monitor.space.key.as_str(),
            platz_keys: state.feature == ncrs_config::SettingsFeature::Space,
            dialog_keys: state.account.as_ref().is_some_and(|card| !card.inline),
            accounts_count: (state.feature == ncrs_config::SettingsFeature::Servers)
                .then_some((self.mail_accounts.len(), self.saved_servers.len())),
            look_keys: settings_ui::look_keys(&self.settings_view(state)),
            read_errors_documents: (state.feature == ncrs_config::SettingsFeature::ReadErrors)
                .then(|| self.index_documents_read(state)),
            page_keys: self.settings_page_keys(state),
            tags_keys: (state.feature == ncrs_config::SettingsFeature::Tags).then(|| {
                if self
                    .hermes
                    .tags
                    .as_ref()
                    .is_some_and(|tags| tags.shows_in_use())
                {
                    settings_ui::TagsKeys::InUse
                } else {
                    settings_ui::TagsKeys::Table
                }
            }),
            lang: self.lang,
            palette: &self.palette,
        })
        .map(Message::Settings);
        container(column![page, bar])
            .width(Length::Fill)
            .height(Length::Fill)
    }

    /// Takes over what the file now says about `change`.
    fn apply_setting(&mut self, change: SettingChange, config: Config) -> Task<Message> {
        match change {
            SettingChange::Preset(_)
            | SettingChange::VscodeTheme(_)
            | SettingChange::ColorsCleared(_)
            | SettingChange::Color { .. } => {
                if matches!(change, SettingChange::Color { color: None, .. }) {
                    if let Some(page) = self.settings.page.as_mut() {
                        page.look.picker = None;
                    }
                }
                self.apply_look(config);
                Task::none()
            }
            SettingChange::Program { .. } | SettingChange::OpenRules(_) => {
                self.open_programs = config.open;
                Task::none()
            }
            SettingChange::Language(lang) => {
                self.set_language(lang);
                Task::none()
            }
            SettingChange::FavouritesBar(_) => {
                self.favourites_bar_on = config.favourites_bar.unwrap_or(true);
                Task::none()
            }
            SettingChange::Notes(settings) => self.apply_notes_settings(&settings),
            SettingChange::CheckForUpdates(_) => {
                self.update_check = config.check_for_updates;
                self.update_updates(ncrs_updates::Message::CheckDue)
            }
            SettingChange::Load(load) => {
                self.hermes.apply_load_setting(load, self.wall_clock.now());
                Task::none()
            }
            SettingChange::System(_) => {
                self.monitor.set_settings(config.system);
                Task::none()
            }
            SettingChange::Servers(_) => self.take_over_servers(config.servers),
            SettingChange::MailAccounts(accounts) => self.replace_mail_accounts(accounts),
            SettingChange::Repos(settings) => {
                let searches_alike = self.repos_settings.searches_like(&settings);
                self.repos_settings = settings;
                if searches_alike {
                    return Task::none();
                }
                self.update_repos(ncrs_repos::Message::Rescan)
            }
            SettingChange::Space(settings) => {
                self.space_settings = settings;
                self.refresh_space_facts();
                self.update_space(ncrs_space_view::Message::Rescan)
            }
            SettingChange::Git(settings) => {
                self.git_settings = settings;
                Task::none()
            }
            SettingChange::GitView(settings) => {
                self.git_view_settings = settings;
                Task::none()
            }
            SettingChange::Columns(columns) => {
                self.columns = columns;
                Task::none()
            }
            SettingChange::Appearance(appearance) => {
                self.take_over_appearance(appearance);
                Task::none()
            }
            SettingChange::FileListTags(_) => {
                self.file_list_tags = config.file_list_tags;
                Task::none()
            }
            SettingChange::HermesSwitch(_) | SettingChange::AiProvider(_) => {
                let (applies, task) = self.apply_ai_change(config.filing);
                let outcome = if matches!(applies, SavedFilingApplies::Now) {
                    InstallOutcome::TurnedOn
                } else {
                    InstallOutcome::TurnedOnAtNextStart
                };
                if !matches!(change, SettingChange::HermesSwitch(false)) {
                    if let Some(card) = self.settings.ai_model.as_mut() {
                        card.set_outcome(outcome);
                    }
                }
                if matches!(applies, SavedFilingApplies::AtNextStart) {
                    let notice = self.lang.text(Msg::SettingsSavedNextStart).to_owned();
                    Task::batch([task, self.show_notice(notice)])
                } else {
                    task
                }
            }
            SettingChange::OwnDetails { .. } => {
                let (applies, task) = self.apply_ai_change(config.filing);
                if matches!(applies, SavedFilingApplies::AtNextStart) {
                    let notice = self.lang.text(Msg::SettingsSavedNextStart).to_owned();
                    Task::batch([task, self.show_notice(notice)])
                } else {
                    task
                }
            }
            SettingChange::Locations(_) => {
                let (applies, task) = self.apply_saved_filing(config.filing);
                if matches!(applies, SavedFilingApplies::AtNextStart) {
                    let notice = self.lang.text(Msg::SettingsSavedNextStart).to_owned();
                    Task::batch([task, self.show_notice(notice)])
                } else {
                    task
                }
            }
        }
    }

    /// The list of saved servers is what the file now says. A server that left
    /// it takes its password in the keychain along: nothing is kept for a
    /// server the user removed.
    fn take_over_servers(&mut self, servers: Vec<ServerEntry>) -> Task<Message> {
        let removed: Vec<ServerId> = self
            .saved_servers
            .iter()
            .map(ServerEntry::server_id)
            .filter(|gone| !servers.iter().any(|kept| kept.server_id() == *gone))
            .collect();
        self.saved_servers = servers;
        let forgets = removed.into_iter().map(|server| {
            let passwords = Arc::clone(&self.passwords);
            Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || passwords.forget(&server))
                        .await
                        .unwrap_or_else(|failure| Err(failure.to_string()))
                },
                |result| Message::Remote(RemoteMessage::PasswordStored(result)),
            )
        });
        Task::batch(forgets)
    }

    /// Takes over the look `config` describes; the warnings about the look
    /// before it no longer apply.
    pub(in crate::app) fn apply_look(&mut self, config: Config) {
        self.theme_preset = config.theme_preset();
        self.vscode_theme = config.vscode_theme_path().map(str::to_owned);
        self.palette = config.palette;
        self.kinds = Kinds::new(config.kinds, self.lang.kind_language());
        let catalog = Arc::clone(&self.kinds.catalog);
        if let Some(module) = &mut self.hermes.filing {
            module.set_kinds(catalog);
        }
        if matches!(
            self.config_problem,
            Some(
                ConfigProblem::LowContrast(_)
                    | ConfigProblem::VscodeTheme(_)
                    | ConfigProblem::UnknownLanguage(_)
                    | ConfigProblem::Kinds(_)
            )
        ) {
            self.config_problem = None;
            self.config_error = None;
        }
        self.report_look_warnings(config.contrast_warning, config.vscode_warning);
        self.report_language_warning(config.language_warning);
        self.report_kind_warning(config.kind_warning);
    }

    pub(in crate::app) fn update_grant(&mut self, message: GrantMessage) -> Task<Message> {
        match message {
            GrantMessage::Open => {
                if !self.sandbox.active {
                    let text = self.lang.text(Msg::GrantNotNeeded).to_owned();
                    return self.show_notice(text);
                }
                if self.blocking_overlay_is_open() {
                    return Task::none();
                }
                self.close_context_menu();
                self.pick_grant_folder()
            }
            GrantMessage::OpenFor(blocked) => {
                if self.blocking_overlay_is_open() {
                    return Task::none();
                }
                self.close_context_menu();
                (self.pick_folder)(&fs::grant_start_dir_for(&blocked))
                    .map(|folder| Message::Grant(GrantMessage::Picked(folder)))
            }
            GrantMessage::Choose => self.pick_grant_folder(),
            GrantMessage::Later => {
                self.grant_dialog = false;
                Task::none()
            }
            GrantMessage::Picked(None) => Task::none(),
            GrantMessage::Picked(Some(folder)) => self.grant_picked_folder(folder),
            GrantMessage::Saved { folder, result } => self.grant_saved(&folder, result),
        }
    }

    /// Opens the system folder dialog in the real home, where the user is most
    /// likely to look. Called from `update`, like every use of `pick_folder`.
    fn pick_grant_folder(&mut self) -> Task<Message> {
        (self.pick_folder)(&fs::grant_start_dir())
            .map(|folder| Message::Grant(GrantMessage::Picked(folder)))
    }

    /// Keeps the access the user gave by choosing a folder in a setup card
    /// for the next start, like the grant dialog does, but without its dialog.
    /// Nothing when the app is not sandboxed. `message` gets the folder and
    /// whether saving worked.
    pub(in crate::app) fn grant_chosen_folder(
        &self,
        folder: &Path,
        message: impl Fn(PathBuf, Result<(), String>) -> Message + Send + 'static,
    ) -> Task<Message> {
        let Some(dir) = self.sandbox.grants_dir.clone() else {
            return Task::none();
        };
        let grant = self.sandbox.grant;
        let saved = folder.to_path_buf();
        let chosen = saved.clone();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || grant(&dir, &saved))
                    .await
                    .unwrap_or_else(|failure| Err(failure.to_string()))
            },
            move |result| message(chosen.clone(), result),
        )
    }

    /// Saves the access the user just gave, while the open panel's access is
    /// fresh, and shows both panels again: the folder may be one they could not
    /// read.
    fn grant_picked_folder(&mut self, folder: PathBuf) -> Task<Message> {
        // The dialog goes either way: behind it the status bar is dimmed, and
        // a failure is read there. "Grant folder access…" tries again.
        self.grant_dialog = false;
        if self.sandbox.grants_dir.is_none() {
            return self.grant_saved(
                &folder,
                Err(self.lang.text(Msg::GrantNoDataFolder).to_owned()),
            );
        }
        // Right away, while the access the panel gave is fresh, but not on the
        // thread that draws: making a bookmark and writing its file can take a
        // moment on a slow volume.
        self.grant_chosen_folder(&folder, |granted, result| {
            Message::Grant(GrantMessage::Saved {
                folder: granted,
                result,
            })
        })
    }

    /// The grant of `folder` is saved, or not: both panels load again when it
    /// is, since the folder may be one they could not read.
    fn grant_saved(&mut self, folder: &Path, saved: Result<(), String>) -> Task<Message> {
        let name = folder.to_string_lossy();
        let report = match saved {
            Ok(()) => Ok(fill_template(
                self.lang.text(Msg::GrantAdded),
                &[("{folder}", &name)],
            )),
            Err(reason) => Err(fill_template(
                self.lang.text(Msg::GrantFailed),
                &[("{folder}", &name), ("{reason}", &reason)],
            )),
        };
        match report {
            Ok(text) => {
                self.job_error = None;
                let reloads = [PanelSide::Left, PanelSide::Right]
                    .map(|each| self.reload_keeping_cursor(each));
                let notice = self.show_notice(text);
                let remeasured = self.update_space(ncrs_space_view::Message::Rescan);
                Task::batch(reloads.into_iter().chain([notice, remeasured]))
            }
            Err(text) => {
                self.set_status_error(&text);
                Task::none()
            }
        }
    }

    /// Asks for the home folder when the sandbox is on and home cannot be
    /// listed. Asked again at every start while that stays so.
    pub(in crate::app) fn open_grant_dialog_if_needed(&mut self) {
        if self.sandbox.needs_home_grant() {
            self.dialog_focus = grant_ui::GRANT_FOCUS;
            self.grant_dialog = true;
        }
    }
}

/// What a click on a row of a page the app fills sends: the focus goes to the
/// row, then the control's own message follows.
pub(in crate::app) fn page_focus(row: usize, message: Option<Message>) -> Option<Message> {
    Some(Message::FocusPageThen(row, message.map(Box::new)))
}

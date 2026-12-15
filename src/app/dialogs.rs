use crate::app::*;

/// How long a confirmation stays in the status bar.
const NOTICE_DURATION: std::time::Duration = std::time::Duration::from_secs(3);

/// What a click on the "access blocked" error sends. Only macOS has a privacy
/// settings page to open, and only there does the message exist. In the
/// sandbox the click asks for access to the blocked folder instead, since Full
/// Disk Access does not reach into the sandbox.
pub(in crate::app) fn blocked_access_press(
    sandbox_active: bool,
    blocked: &Path,
) -> Option<Message> {
    if sandbox_active {
        return Some(Message::Grant(GrantMessage::OpenFor(blocked.to_path_buf())));
    }
    #[cfg(target_os = "macos")]
    return Some(Message::OpenPrivacySettings);
    #[cfg(not(target_os = "macos"))]
    None
}

impl App {
    /// A text field outside the dialogs may have the focus: the command line,
    /// the path field, a name being edited, the search query, the chat, a
    /// settings page, the notes, a field of the repositories, the filter of the
    /// space page, a name in the filing plan or the filter of the System page.
    pub(in crate::app) fn text_field_has_keys(&self) -> bool {
        self.command_line.is_focused()
            || self.panels.path_field.is_some()
            || self.panels.renaming_side().is_some()
            || self.settings_shown()
            || self.notes_shown()
            || (self.repos_shown() && self.repos.as_ref().is_some_and(|state| state.takes_text()))
            || (self.space_shown()
                && self
                    .space
                    .as_ref()
                    .is_some_and(|state| state.filter_focused()))
            || (self.filing_shown() && ncrs_filing_view::key_facts(&self.filing_view).renaming)
            || (self.monitor_shown() && self.monitor.filter_has_focus())
    }

    /// What the menu bar shows: what it lets the user run, which is nothing
    /// while a dialog or box is open and otherwise what works in the area the
    /// keys go to, and the state of its check items.
    #[cfg(any(target_os = "macos", test))]
    pub(in crate::app) fn menu_state(&self) -> crate::menu::MenuState {
        let scope = if self.search_has_keys() {
            KeyScope::Search
        } else {
            KeyScope::Panel
        };
        let availability = if self.overlay_is_open() {
            Availability::Blocked
        } else if self.mail_shown() {
            if self
                .mail
                .as_ref()
                .is_some_and(|state| state.compose().is_some())
            {
                Availability::Form
            } else {
                Availability::PageKeys
            }
        } else if self.settings_shown() || self.notes_shown() {
            Availability::PageKeys
        } else if self.text_field_has_keys() {
            Availability::EditingText(scope)
        } else {
            Availability::Open(scope)
        };
        let search = self.search.view.as_ref();
        crate::menu::MenuState {
            availability,
            toggles: crate::menu::Toggles {
                search_case: search.is_some_and(|view| view.case_sensitive),
                search_whole_word: search.is_some_and(|view| view.whole_word),
                search_regex: search.is_some_and(|view| view.regex),
                search_more_filters: search.is_some_and(|view| view.more_is_open()),
                file_list_tags: self.file_list_tags.show,
            },
        }
    }

    pub(in crate::app) fn update_command_line(
        &mut self,
        message: CommandLineMessage,
    ) -> Task<Message> {
        let ctx = CommandLineCtx {
            blocked: self.command_line_is_blocked(),
            lang: self.lang,
            remote: self.active_panel().remote().is_some(),
            active_side: self.panels.active,
            active_path: self.active_panel().path.clone(),
            home: &self.home,
            shell_directory: shell_directory(self.active_panel()),
        };
        let (inner, action) = command_line::update(&mut self.command_line, message, &ctx);
        let task = inner.map(Message::CommandLine);
        match action {
            None => task,
            Some(CommandLineAction::ClosePathField) => {
                self.panels.set_path_field(None);
                task
            }
            Some(CommandLineAction::ShowError(text)) => {
                self.set_status_error(&text);
                task
            }
            Some(CommandLineAction::OpenDirectory { side, destination }) => {
                self.job_error = None;
                self.notice = None;
                Task::batch([
                    self.load(side, destination.directory, destination.select),
                    task,
                ])
            }
            Some(CommandLineAction::ShowPathProblem { problem, target }) => {
                let reason = ncrs_files::path_field::problem_text(self.lang, &problem, &target);
                self.set_status_error(&reason);
                task
            }
            Some(CommandLineAction::ShellFinished { report }) => self.finish_shell_command(report),
        }
    }

    /// Settings replace the panel area; an overlay covers it.
    pub(in crate::app) fn command_line_is_blocked(&self) -> bool {
        self.overlay_is_open() || self.settings_shown()
    }

    /// A shell command ended: its report goes to the status bar and both panels
    /// are re-read, as the command may have changed what they show.
    fn finish_shell_command(&mut self, report: Result<String, String>) -> Task<Message> {
        let reloads =
            [PanelSide::Left, PanelSide::Right].map(|each| self.reload_keeping_cursor(each));
        let notice = match report {
            Ok(text) => {
                self.job_error = None;
                self.show_notice(text)
            }
            Err(text) => {
                self.set_status_error(&text);
                Task::none()
            }
        };
        Task::batch(reloads.into_iter().chain([notice]))
    }

    /// F7 and Shift+F4: the name prompt for the active panel's folder.
    pub(in crate::app) fn open_prompt(&mut self, prompt: Prompt) -> Task<Message> {
        let side = self.panels.active;
        self.ops.open_prompt(prompt, side)
    }

    /// Shows `text` in the status bar for [`NOTICE_DURATION`]. The timer carries
    /// the generation, so it cannot clear a notice that came after it.
    pub(in crate::app) fn show_notice(&mut self, text: String) -> Task<Message> {
        self.notice_generation = self.notice_generation.wrapping_add(1);
        self.notice = Some(text);
        let generation = self.notice_generation;
        Task::perform(
            async { tokio::time::sleep(NOTICE_DURATION).await },
            move |()| Message::NoticeExpired(generation),
        )
    }

    pub(in crate::app) fn dialog_button_count(&self) -> usize {
        if self.about.is_some() {
            3
        } else if self.settings.model_card_has_one_button() {
            1
        } else if self.settings.model_card_has_three_buttons()
            || self.store.locked_dialog().is_some()
        {
            3
        } else if self.ops.delete_dialog.is_some()
            || self.ops.open_file_dialog.is_some()
            || self.ops.quit_dialog
            || self.ops.permissions_dialog.is_some()
            || self.start_over_dialog
            || self.settings.ocr_models.is_some()
            || self.settings.ai_card_is_shown()
            || self.grant_dialog
        {
            2
        } else if self.ops.conflict_is_open() {
            if self.ops.conflict_context.keep_both_name.is_some() {
                4
            } else {
                3
            }
        } else if self.ops.progress_mask_is_open() {
            2
        } else {
            0
        }
    }

    /// Enter in a button dialog: whatever the focused button does.
    pub(in crate::app) fn activate_dialog_button(&mut self) -> Task<Message> {
        if self.start_over_dialog {
            return if self.dialog_focus == hermes_overview_ui::START_OVER_CONFIRM_FOCUS {
                self.update_hermes_plain(Message::HermesOverview(
                    HermesOverviewMessage::ConfirmStartOver,
                ))
            } else {
                self.start_over_dialog = false;
                Task::none()
            };
        }
        if self.ops.delete_dialog.is_some() {
            return if self.dialog_focus == delete_dialog_view::CONFIRM_FOCUS {
                self.confirm_delete()
            } else {
                self.ops.delete_dialog = None;
                Task::none()
            };
        }
        if self.ops.permissions_dialog.is_some() {
            let pressed = if self.dialog_focus == delete_dialog_view::CONFIRM_FOCUS {
                ncrs_ops::PermissionsMessage::Confirm
            } else {
                ncrs_ops::PermissionsMessage::Cancel
            };
            return self.with_ops(|ops, _| ncrs_ops::update_permissions(ops, pressed));
        }
        if self.ops.quit_dialog {
            return if self.dialog_focus == ncrs_ops::quit_dialog::CONFIRM_FOCUS {
                self.confirm_quit_with_job()
            } else {
                self.ops.quit_dialog = false;
                Task::none()
            };
        }
        if self.ops.open_file_dialog.is_some() {
            return if self.dialog_focus == ncrs_ops::open_file::CONFIRM_FOCUS {
                self.with_ops(|ops, _| ncrs_ops::confirm_open_file(ops))
            } else {
                self.ops.open_file_dialog = None;
                Task::none()
            };
        }
        if self.about.is_some() {
            return match self.dialog_focus {
                about_ui::REPOSITORY_FOCUS => self.update_about(AboutMessage::OpenRepository),
                about_ui::LICENSES_FOCUS => self.update_about(AboutMessage::OpenLicenses),
                _ => self.update_about(AboutMessage::Close),
            };
        }
        if self.settings.model_card_has_one_button() {
            return if self.settings.ocr_models.is_some() {
                self.update_ocr_models(OcrModelsMessage::Close)
            } else {
                self.update_ai_model(AiModelMessage::Close)
            };
        }
        if let Some(card) = self
            .settings
            .ai_model
            .as_ref()
            .filter(|card| card.is_installed())
        {
            let show = ai_model_ui::show_in_panel_focus(card);
            let turn_on =
                card.has_turn_on_button() && self.dialog_focus == ai_model_ui::DOWNLOAD_FOCUS;
            return if self.dialog_focus == show {
                self.update_ai_model(AiModelMessage::ShowInPanel)
            } else if turn_on {
                self.update_ai_model(AiModelMessage::TurnOn)
            } else {
                self.update_ai_model(AiModelMessage::Close)
            };
        }
        if self
            .settings
            .ocr_models
            .as_ref()
            .is_some_and(|card| card.is_installed() && !card.is_finished())
        {
            return if self.dialog_focus == ocr_models_ui::SHOW_IN_PANEL_FOCUS {
                self.update_ocr_models(OcrModelsMessage::ShowInPanel)
            } else {
                self.update_ocr_models(OcrModelsMessage::Close)
            };
        }
        if self
            .settings
            .ai_model
            .as_ref()
            .is_some_and(AiModelCard::has_turn_on_button)
        {
            return if self.dialog_focus == ai_model_ui::DOWNLOAD_FOCUS {
                self.update_ai_model(AiModelMessage::TurnOn)
            } else {
                self.update_ai_model(AiModelMessage::Close)
            };
        }
        if self.settings.ocr_models.is_some() {
            return if self.dialog_focus == ocr_models_ui::DOWNLOAD_FOCUS {
                self.update_ocr_models(OcrModelsMessage::Download)
            } else {
                self.update_ocr_models(OcrModelsMessage::Close)
            };
        }
        if self.settings.ai_card_is_shown() {
            return if self.dialog_focus == ai_model_ui::DOWNLOAD_FOCUS {
                self.press_ai_model_button()
            } else {
                self.update_ai_model(AiModelMessage::Close)
            };
        }
        if self.store.locked_dialog().is_some() {
            return self.activate_trial_ended_button();
        }
        if self.grant_dialog {
            return if self.dialog_focus == grant_ui::GRANT_FOCUS {
                self.update_grant(GrantMessage::Choose)
            } else {
                self.update_grant(GrantMessage::Later)
            };
        }
        if self.ops.conflict_is_open() {
            let choice = choice_of_focus(
                self.dialog_focus,
                self.ops.conflict_context.keep_both_name.is_some(),
            );
            return self.with_ops(|ops, ctx| ncrs_ops::answer_conflict(ops, choice, ctx));
        }
        if self.ops.progress_mask_is_open() {
            return if self.dialog_focus == transfer_ui::ABORT_FOCUS {
                self.abort_job()
            } else {
                self.update_ops(OpsMessage::TransferDialog(
                    TransferDialogMessage::Background,
                ))
            };
        }
        Task::none()
    }

    /// A prompt, dialog or menu is on top of the panels.
    pub(in crate::app) fn overlay_is_open(&self) -> bool {
        self.blocking_overlay_is_open() || self.panels.context_menu.is_some()
    }

    /// Everything on top of the panels except the context menu, which a new
    /// right click may replace.
    pub(in crate::app) fn blocking_overlay_is_open(&self) -> bool {
        self.dialog_is_open()
    }

    /// A dialog of a settings page is up (Hermes pages or Index/Hermes page
    /// dialogs). Not part of `blocking_overlay_is_open`: Escape in these dialogs
    /// is routed through `input.settings`, which depends on it.
    pub(in crate::app) fn page_dialog_is_open(&self) -> bool {
        ncrs_hermes_ui::dialog_is_open(&self.hermes)
            || self
                .settings
                .page
                .as_ref()
                .is_some_and(|state| state.dialog_is_open())
    }

    /// Every dialog and card that covers the panels and the pages.
    pub(in crate::app) fn dialog_is_open(&self) -> bool {
        self.dialog_apart_from_hermes_is_open()
            || !self.hermes.confirm_again.is_empty()
            || self.hermes_dialog_keys() != HermesDialogKeys::Closed
    }

    /// The last dialog drawn is the one on top: the same order as
    /// `ncrs_hermes_ui::dialogs`.
    pub(in crate::app) fn hermes_dialog_keys(&self) -> HermesDialogKeys {
        let rule_dialog = self
            .hermes
            .rules
            .as_ref()
            .is_some_and(|page| page.dialog_is_open());
        if self.hermes.index_setup.is_some() {
            HermesDialogKeys::IndexSetup
        } else if rule_dialog && self.settings_shown() {
            HermesDialogKeys::Closed
        } else if rule_dialog {
            HermesDialogKeys::Rule
        } else if self
            .hermes
            .activity
            .as_ref()
            .is_some_and(|page| page.dialog_is_open())
        {
            HermesDialogKeys::Activity
        } else if self.hermes.target_removal.is_some() {
            HermesDialogKeys::TargetRemoval
        } else if self.hermes.target_dialog.is_some() {
            HermesDialogKeys::Target
        } else if self.hermes.source_dialog.is_some() {
            HermesDialogKeys::Source
        } else if self.hermes.suggest.is_some() {
            HermesDialogKeys::Suggest
        } else {
            HermesDialogKeys::Closed
        }
    }

    pub(in crate::app) fn dialog_apart_from_hermes_is_open(&self) -> bool {
        self.ops.prompt.is_some()
            || self.ops.conflict_is_open()
            || self.ops.transfer_dialog.is_some()
            || self.ops.delete_dialog.is_some()
            || self.ops.open_file_dialog.is_some()
            || self.ops.progress_mask_is_open()
            || self.ops.queue_mask.is_some()
            || self.ops.quit_dialog
            || self.ops.permissions_dialog.is_some()
            || self.ops.batch_rename.is_some()
            || self.start_over_dialog
            || self.panels.volume_menu.is_some()
            || self.panels.mail_box().is_some()
            || self.favourite_menu.is_some()
            || self.quick_open.is_some()
            || self.command_palette.is_some()
            || self.settings.key_bindings.is_some()
            || self.settings.theme_fetch.is_some()
            || self.about.is_some()
            || self.settings.ocr_models.is_some()
            || self.settings.ai_card_is_shown()
            || self.grant_dialog
            || self.store.locked_dialog().is_some()
            || self.remote_ui.dialog.is_some()
            || self.compare.dialog_is_open()
    }

    /// The quit question was answered with "stop and quit".
    pub(in crate::app) fn confirm_quit_with_job(&mut self) -> Task<Message> {
        self.ops.quit_dialog = false;
        // The job keeps running when the quit is held back for a note.
        if self.notes_hold_quit() {
            return Task::none();
        }
        self.ops.quit_confirmed = true;
        self.ops.drop_waiting();
        let stopped = self.abort_job();
        Task::batch([stopped, self.quit_after_settings_page()])
    }

    /// A note typed in the last pause before its save is still only in memory.
    /// A note that cannot be saved holds the quit back once; asking again quits.
    fn notes_hold_quit(&mut self) -> bool {
        let ctx = ncrs_notes::Ctx { lang: self.lang };
        let failures = ncrs_notes::flush_now(&mut self.notes, &ctx);
        if failures.is_empty() || std::mem::replace(&mut self.notes.quit_warned, true) {
            return false;
        }
        let text = ncrs_i18n::fill_template(
            self.lang.text(Msg::NotesQuitUnsaved),
            &[("{reason}", &failures.join("; "))],
        );
        self.set_status_error(&text);
        true
    }

    /// While the index is being encrypted or started over, or its recovery key
    /// is on screen, a quit would lose the key. It is held back once; asking
    /// again quits.
    pub(in crate::app) fn protection_holds_quit(&mut self) -> bool {
        let pending = self
            .hermes
            .filing
            .as_ref()
            .map(|module| module.phase())
            .filter(|phase| {
                matches!(
                    phase,
                    crate::filing::Phase::ShowRecoveryKey { .. }
                        | crate::filing::Phase::Encrypting
                        | crate::filing::Phase::StartingOver
                )
            })
            .map(std::mem::discriminant);
        let already_warned = pending.is_some() && self.protection_quit_warned == pending;
        self.protection_quit_warned = pending;
        if already_warned || pending.is_none() {
            return false;
        }
        let text = self.lang.text(Msg::HermesQuitProtectionPending).to_string();
        self.set_status_error(&text);
        true
    }

    /// Writes the session state here and now, then ends the app: the runtime
    /// stops right after, so no task would run.
    pub(in crate::app) fn quit(&mut self) -> Task<Message> {
        if self.quitting || self.notes_hold_quit() || self.protection_holds_quit() {
            return Task::none();
        }
        ncrs_hermes_ui::closing(&self.hermes);
        ncrs_filing_view::stop(&self.filing_view);
        self.git_tabs.stop();
        if let Some(space) = &self.space {
            space.stop_all();
        }
        if let Some(path) = &self.state_path {
            write_session_state(
                &self.session_writes,
                WriteOrder::FINAL,
                path,
                &self.session_state(),
            );
        }
        if let Some(copies) = self.ops.view_copies.as_mut() {
            copies.close();
        }
        self.remote.close_all();
        // ponytail: fixed grace period. The runtime waits at its end for running blocking tasks
        // that have no stop (mail sync: keychain, attachment text), which kept the app alive for
        // minutes after ⌘Q. Upgrade: make those tasks stop-aware.
        // Not in tests: the exit would end the test binary green while tests still run.
        if !cfg!(test) {
            const QUIT_GRACE: std::time::Duration = std::time::Duration::from_secs(10);
            std::thread::spawn(|| {
                std::thread::sleep(QUIT_GRACE);
                std::process::exit(0);
            });
        }
        // Freeing the model on the GPU takes seconds and must finish before
        // the process ends, and the runtime waits for the running blocking
        // tasks at its end, so the window goes away first.
        #[cfg(feature = "local-ai")]
        let ending = {
            self.quitting = true;
            iced::window::latest()
                .and_then(|id| iced::window::set_mode(id, iced::window::Mode::Hidden))
                .chain(Task::perform(
                    async {
                        // A failed join only means the model was gone already.
                        let _ = tokio::task::spawn_blocking(ncrs_ai::LazyLocalModel::shutdown_all)
                            .await;
                    },
                    |()| Message::QuitReady,
                ))
        };
        #[cfg(not(feature = "local-ai"))]
        let ending = iced::exit();
        ending
    }

    /// A click on the "access blocked" error: the Full Disk Access page of
    /// System Settings. A launch that fails says so in the status bar.
    #[cfg(target_os = "macos")]
    pub(in crate::app) fn open_privacy_settings(&mut self) {
        self.job_error = None;
        let command = fs::privacy_settings_command();
        let name = self.lang.text(Msg::StatusSystemSettings);
        self.launch_or_report(&command, name);
    }

    pub(in crate::app) fn update_about(&mut self, message: AboutMessage) -> Task<Message> {
        if message == AboutMessage::Open {
            if self.blocking_overlay_is_open() {
                return Task::none();
            }
            self.close_context_menu();
            self.dialog_focus = about_ui::CLOSE_FOCUS;
        }
        if let Some(about_ui::Action::Launch { target, name }) =
            about_ui::update(&mut self.about, message, self.find_third_party_licenses)
        {
            self.launch_from_about(target, &name);
        }
        Task::none()
    }

    /// A launch that fails closes the card, so the error in the status bar is
    /// not hidden behind it.
    fn launch_from_about(&mut self, target: std::ffi::OsString, name: &str) {
        let command = fs::system_open_command(target);
        if !self.launch_or_report(&command, name) {
            self.about = None;
        }
    }
}

/// The answer Enter gives for the button that has the focus.
pub(in crate::app) fn choice_of_focus(focus: usize, keep_both: bool) -> ConflictChoice {
    match (focus, keep_both) {
        (conflict::KEEP_FOCUS, _) => ConflictChoice::ThisKeep,
        (conflict::KEEP_BOTH_FOCUS, true) => ConflictChoice::ThisKeepBoth,
        (conflict::OVERWRITE_AFTER_BOTH_FOCUS, true) | (conflict::OVERWRITE_FOCUS, false) => {
            ConflictChoice::ThisOverwrite
        }
        _ => ConflictChoice::Cancel,
    }
}

use crate::app::*;
use iced::widget::{column, container, Container};

impl App {
    pub(in crate::app) fn update_hermes_chat(
        &mut self,
        message: HermesChatMessage,
    ) -> Task<Message> {
        if message == HermesChatMessage::SpaceAsked && !self.hermes_chat_shown() {
            let opened = self.update_hermes_chat(HermesChatMessage::Open);
            if !self.hermes_chat.open {
                return opened;
            }
            self.shown_tab = ShownTab::Hermes;
            let asked = self.update_hermes_chat(HermesChatMessage::SpaceAsked);
            return Task::batch([opened, asked]);
        }
        if message == HermesChatMessage::Close && self.hermes_pane_focused() {
            return self.close_hermes_pane();
        }
        let mut first_run = Task::none();
        let beside_mail = message == HermesChatMessage::Open && self.mail_sides();
        if message == HermesChatMessage::Open && !beside_mail {
            self.mail_hermes_pane = false;
        }
        if message == HermesChatMessage::Open {
            if self.blocking_overlay_is_open() {
                return Task::none();
            }
            if self.hermes_chat.open && !self.hermes_chat_shown() {
                if beside_mail {
                    let focused = self.show_hermes_pane();
                    return Task::batch([focused, ncrs_hermes_chat::focus_input()]);
                }
                self.shown_tab = ShownTab::Hermes;
                return ncrs_hermes_chat::focus_input();
            }
            self.close_context_menu();
            let filing = &self.hermes.filing_config;
            if filing.first_run && !filing.enabled && self.hermes.filing.is_none() {
                first_run = self.turn_on_hermes();
            }
        } else if !self.hermes_chat.open && !message.is_work_result() {
            return Task::none();
        }
        if let HermesChatMessage::FolderPicked(Some(folder)) = &message {
            if self.sandbox.grants_dir.is_some() {
                return self.grant_chosen_folder(folder, |granted, result| {
                    Message::HermesChat(HermesChatMessage::FolderGranted {
                        folder: granted,
                        result,
                    })
                });
            }
        }
        self.ensure_chat_model();
        let ctx = self.hermes_chat_ctx();
        let was_open = self.hermes_chat.open;
        let (task, asked) = ncrs_hermes_chat::update(&mut self.hermes_chat, message, &ctx);
        let mapped = task.map(Message::HermesChat);
        let pane = if beside_mail && self.hermes_chat.open {
            self.show_hermes_pane()
        } else {
            Task::none()
        };
        // A hidden chat must not take the focus from the page that is shown.
        let focus = if self.hermes_chat.open && (!was_open || self.hermes_chat_shown()) {
            ncrs_hermes_chat::focus_input()
        } else {
            Task::none()
        };
        match asked {
            Some(action) => Task::batch([
                first_run,
                mapped,
                pane,
                focus,
                self.run_hermes_chat_action(action),
            ]),
            None => Task::batch([first_run, mapped, pane, focus]),
        }
    }

    /// Hermes stands beside the mail and takes the keys; the mail stays where it is.
    fn show_hermes_pane(&mut self) -> Task<Message> {
        self.mail_hermes_pane = true;
        let pane_side = self.mail_side.other();
        let Some(state) = self.mail.as_ref() else {
            return Task::none();
        };
        let with_form = state.compose().is_some();
        let task = if with_form || state.focus() == ncrs_mail_view::Pane::Preview {
            Task::none()
        } else {
            self.update_mail(ncrs_mail_view::Message::SwitchPane)
        };
        self.panels.active = pane_side;
        task
    }

    /// Esc or Tab in the pane: the keys go back to the mail, the pane stays.
    pub(in crate::app) fn leave_hermes_pane(&mut self) -> Task<Message> {
        let list_side = self.mail_side;
        self.panels.active = list_side;
        let Some(state) = self.mail.as_ref() else {
            return Task::none();
        };
        if state.compose().is_none() && state.focus() == ncrs_mail_view::Pane::Preview {
            return self.update_mail(ncrs_mail_view::Message::SwitchPane);
        }
        Task::none()
    }

    fn close_hermes_pane(&mut self) -> Task<Message> {
        let left = self.leave_hermes_pane();
        self.mail_hermes_pane = false;
        self.hermes_chat.open = false;
        left
    }

    /// The chat as the pane beside the mail, without the function key bar of its own tab.
    pub(in crate::app) fn hermes_pane_area(&self) -> Container<'_, Message> {
        let chat = ncrs_hermes_chat::pane_view(
            &self.hermes_chat,
            ncrs_hermes_chat::ViewCtx {
                disk_warning: self.disk_warning_percent(),
                space_key: self.monitor.space.key.as_str(),
                lang: self.lang,
                palette: &self.palette,
                now: chrono::DateTime::<chrono::Local>::from(self.wall_clock.now()),
            },
        )
        .map(Message::HermesChat);
        container(chat).width(Length::Fill).height(Length::Fill)
    }

    /// The greeting or sentence that waited for Hermes' start follows once
    /// it is ready; a closed chat gets it when it is opened.
    pub(in crate::app) fn tell_chat_hermes_is_ready(&mut self) -> Task<Message> {
        if self.hermes_chat.open && self.hermes_chat.waiting_for_hermes && !self.chat_is_starting()
        {
            return self.update_hermes_chat(HermesChatMessage::HermesReady);
        }
        Task::none()
    }

    /// The open chat has work or the model running, or waits for Hermes to
    /// start: its line moves.
    pub(in crate::app) fn hermes_chat_is_working(&self) -> bool {
        let chat = &self.hermes_chat;
        chat.open
            && (chat.pending_work().is_some()
                || chat.pending_turn().is_some()
                || chat.waits_for_hermes())
    }

    /// The model the chat asks: the server of an own-server setting, else the
    /// local model. A cached one is dropped when the setting changes.
    pub(in crate::app) fn ensure_chat_model(&mut self) {
        let setting = self.hermes.filing_config.ai.clone();
        if !self.chat_ai_on() {
            self.chat_model = None;
            self.chat_model_setting = None;
            self.chat_model_error = None;
            return;
        }
        if self.chat_model.is_some() && self.chat_model_setting.as_ref() == Some(&setting) {
            return;
        }
        let Some(index_path) = self.hermes.index_path.as_deref() else {
            return;
        };
        match crate::filing::chat_model(&setting, self.hermes.filing_config.load, index_path) {
            Ok(model) => {
                self.chat_model = Some(model);
                self.chat_model_setting = Some(setting);
                self.chat_model_error = None;
            }
            Err(error) => {
                self.chat_model = None;
                self.chat_model_setting = None;
                self.chat_model_error = Some(ncrs_ai::ModelProblem::from(&error));
            }
        }
    }

    pub(in crate::app) fn chat_ai_on(&self) -> bool {
        self.hermes.filing_config.hermes_on()
    }

    /// Same answer as `chat_availability() == Starting`, without building the
    /// chat's handle.
    fn chat_is_starting(&self) -> bool {
        match self.hermes.filing.as_ref() {
            None => {
                self.hermes.filing_config.enabled
                    || self.hermes.is_restarting()
                    || self.turning_hermes_on
            }
            Some(module) => {
                !module.chat_ready() && (self.hermes.is_restarting() || module.is_starting())
            }
        }
    }

    pub(in crate::app) fn chat_availability(&self) -> ncrs_hermes_chat::Availability {
        match self.hermes.filing.as_ref() {
            None if self.hermes.filing_config.enabled
                || self.hermes.is_restarting()
                || self.turning_hermes_on =>
            {
                ncrs_hermes_chat::Availability::Starting
            }
            None => ncrs_hermes_chat::Availability::Off,
            Some(module) => match module.chat_access(Arc::clone(&self.trash)) {
                Some(access) => match self.chat_model_error.filter(|_| self.chat_ai_on()) {
                    Some(problem) => ncrs_hermes_chat::Availability::ModelFailed(problem),
                    None => ncrs_hermes_chat::Availability::Ready(Box::new(access)),
                },
                None if self.hermes.is_restarting() || module.is_starting() => {
                    ncrs_hermes_chat::Availability::Starting
                }
                None => match module.phase() {
                    crate::filing::Phase::Failed(reason) => {
                        ncrs_hermes_chat::Availability::Failed(reason.clone())
                    }
                    crate::filing::Phase::FromNewerVersion => {
                        ncrs_hermes_chat::Availability::Failed(
                            self.lang.text(Msg::FilingFromNewerVersion).to_owned(),
                        )
                    }
                    _ => ncrs_hermes_chat::Availability::Off,
                },
            },
        }
    }

    pub(in crate::app) fn hermes_chat_ctx(&self) -> ncrs_hermes_chat::Ctx {
        let availability = self.chat_availability();
        let filing = &self.hermes.filing_config;
        ncrs_hermes_chat::Ctx {
            lang: self.lang,
            availability,
            home: self.home.clone(),
            targets: filing
                .targets
                .iter()
                .map(|setting| setting.target.path.clone())
                .collect(),
            sources: filing
                .sources
                .iter()
                .map(|setting| setting.source.path.clone())
                .collect(),
            favourites: self.panels.favourites.clone(),
            now: chrono::DateTime::<chrono::Local>::from(self.wall_clock.now()),
            resolve_folder: self.resolve_folder,
            ai_on: self.chat_ai_on(),
            changes_allowed: self.changes_allowed(),
            model: self.chat_ai_on().then(|| self.chat_model.clone()).flatten(),
            store_build: cfg!(feature = "sandbox"),
            drive_name: self.space_drive_name(),
        }
    }

    pub(in crate::app) fn run_hermes_chat_action(
        &mut self,
        action: ncrs_hermes_chat::Action,
    ) -> Task<Message> {
        match action {
            ncrs_hermes_chat::Action::Close => {
                self.hermes_chat.open = false;
                Task::none()
            }
            ncrs_hermes_chat::Action::PickFolder => {
                let start_in = if self.active_panel().remote().is_some() {
                    self.home.clone()
                } else {
                    self.active_panel().path.clone()
                };
                (self.pick_folder)(&start_in)
                    .map(|folder| Message::HermesChat(HermesChatMessage::FolderPicked(folder)))
            }
            ncrs_hermes_chat::Action::DownloadModel => {
                let card = self.open_and_download_ai_model();
                if self.chat_ai_on() {
                    card
                } else {
                    Task::batch([card, self.turn_on_ai()])
                }
            }
            ncrs_hermes_chat::Action::TurnOnAi => self.turn_on_ai(),
            ncrs_hermes_chat::Action::OpenSearch => {
                self.hermes_chat.open = false;
                self.open_search()
            }
            ncrs_hermes_chat::Action::SuggestRules { folder, pattern } => {
                self.suggest_rules_for(&folder, pattern)
            }
            ncrs_hermes_chat::Action::OpenSortDialog { folder } => {
                let sorted_folder = folder.or_else(|| {
                    let panel = self.active_panel();
                    (panel.remote().is_none() && !panel.is_virtual()).then(|| panel.path.clone())
                });
                self.open_once_dialog(sorted_folder)
            }
            ncrs_hermes_chat::Action::OpenRuleForm => {
                let target = self
                    .hermes
                    .filing_config
                    .targets
                    .first()
                    .map(|setting| setting.target.id.clone());
                self.run_hermes_flow(|hermes, ctx| {
                    ncrs_hermes_ui::open_rule_form(hermes, target, None, None, ctx)
                })
            }
            ncrs_hermes_chat::Action::TurnOnHermes => self.turn_on_hermes(),
            ncrs_hermes_chat::Action::ChangesLocked => self.refuse_locked_change(),
            ncrs_hermes_chat::Action::MeasureSpace => self.measure_space_for_chat(),
            ncrs_hermes_chat::Action::OpenSpace => self.open_space(),
            ncrs_hermes_chat::Action::SpaceRun(kind) => self.run_space_for_chat(kind),
            ncrs_hermes_chat::Action::SpaceDecide(target) => self.show_space_decide(target),
            ncrs_hermes_chat::Action::OpenCompose { text } => {
                let Some(state) = self.mail.as_mut().filter(|state| state.compose().is_some())
                else {
                    return Task::none();
                };
                if let Some(written) = text {
                    ncrs_mail_view::set_compose_text(state, written);
                }
                self.hermes_chat.open = false;
                self.shown_tab = ShownTab::Mail;
                Task::none()
            }
        }
    }

    /// The dialog with rule suggestions for the target at `folder`; a folder
    /// that is none yet becomes one first. `pattern` is tried first.
    fn suggest_rules_for(&mut self, folder: &Path, pattern: Option<String>) -> Task<Message> {
        let known = self
            .hermes
            .filing_config
            .targets
            .iter()
            .map(|setting| &setting.target)
            .find(|target| ncrs_config::config::same_folder(&target.path, folder))
            .map(|target| target.id.clone());
        match known {
            Some(target) => self.run_hermes_flow(|hermes, ctx| {
                ncrs_hermes_ui::open_suggest_scheme(hermes, target, pattern, ctx)
            }),
            None => self
                .with_hermes(|hermes, ctx| {
                    ncrs_hermes_ui::open_target_dialog(hermes, folder, pattern, ctx)
                })
                .map(Message::from),
        }
    }

    /// Off by the setting: the setting is switched on. Stopped on a card the
    /// user left: the module is built again.
    fn turn_on_hermes(&mut self) -> Task<Message> {
        if self.hermes.filing_config.enabled {
            return self.run_hermes_flow(ncrs_hermes_ui::restart_hermes_module);
        }
        if self.turning_hermes_on {
            return Task::none();
        }
        if self.config_path.is_none() {
            let reason = self.lang.text(Msg::FilingSetupNoConfigPath).to_owned();
            return self.hermes_not_turned_on(reason);
        }
        self.turning_hermes_on = true;
        self.update_settings(SettingsMessage::Change(SettingChange::HermesSwitch(true)))
    }

    /// The setting could not be saved: the chat says why, or the notice does
    /// when the chat is closed.
    pub(in crate::app) fn hermes_not_turned_on(&mut self, reason: String) -> Task<Message> {
        self.turning_hermes_on = false;
        if self.hermes_chat.open {
            return self.update_hermes_chat(HermesChatMessage::TurnOnFailed(reason));
        }
        let notice = fill_template(
            self.lang.text(Msg::HermesChatTurnOnFailed),
            &[("{reason}", &reason)],
        );
        self.show_notice(notice)
    }

    fn turn_on_ai(&mut self) -> Task<Message> {
        self.update_settings(SettingsMessage::Change(SettingChange::HermesSwitch(true)))
    }

    /// Shift+F2: the chat closes and the command line takes the keys.
    pub(in crate::app) fn hermes_chat_to_command_line(&mut self) -> Task<Message> {
        self.hermes_chat.open = false;
        self.update_command_line(CommandLineMessage::Focus)
    }

    pub(in crate::app) fn hermes_chat_area(&self) -> Container<'_, Message> {
        let chat = ncrs_hermes_chat::view(
            &self.hermes_chat,
            ncrs_hermes_chat::ViewCtx {
                disk_warning: self.disk_warning_percent(),
                space_key: self.monitor.space.key.as_str(),
                lang: self.lang,
                palette: &self.palette,
                now: chrono::DateTime::<chrono::Local>::from(self.wall_clock.now()),
            },
        )
        .map(Message::HermesChat);
        container(column![
            chat,
            fkeys::view_marked(&self.function_key_bar(), Some(1), &self.palette),
        ])
        .width(Length::Fill)
        .height(Length::Fill)
    }
}

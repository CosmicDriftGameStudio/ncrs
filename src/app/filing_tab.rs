//! The filing tab: what the rules make of the files of one source.

use crate::app::*;
use ncrs_filing_view::Action as Ask;
use ncrs_intake::SortSource;

use ncrs_config::panes::PaneKey;

impl App {
    fn filing_ctx(&self) -> ncrs_filing_view::Ctx {
        ncrs_filing_view::Ctx {
            lang: self.lang,
            access: self
                .hermes
                .filing
                .as_ref()
                .and_then(|module| module.sorting_access(Arc::clone(&self.trash))),
            mail_server: self.mail_server().map(ncrs_filing_view::Server),
            mail_accounts: self
                .mail_accounts
                .iter()
                .map(|account| (account.id.clone(), account.name.clone()))
                .collect(),
            explanation_hidden: self.filing_explanation_hidden,
            window_width: self.window_size.width,
            saved_left: self.saved_pane_size(PaneKey::FilingLeft),
        }
    }

    pub(in crate::app) fn filing_area(&self) -> Container<'_, Message> {
        let ctx = ncrs_filing_view::ViewCtx {
            lang: self.lang,
            palette: &self.palette,
            window: self.window_size,
            home: &self.home,
            explanation_hidden: self.filing_explanation_hidden,
            saved_left: self.saved_pane_size(PaneKey::FilingLeft),
        };
        container(ncrs_filing_view::view(&self.filing_view, ctx).map(Message::FilingView))
            .width(Length::Fill)
            .height(Length::Fill)
    }

    /// Opens the tab on the plan of `source`; `once` for a folder that is filed
    /// one time, otherwise the tab shows what its filing left open.
    pub fn open_filing_plan(&mut self, source: SortSource, once: bool) -> Task<Message> {
        let was_open = self.open_pages();
        let ctx = self.filing_ctx();
        let task = ncrs_filing_view::open(&mut self.filing_view, source, once, &ctx)
            .map(Message::FilingView);
        self.follow_opened_pages(was_open);
        self.shown_tab = ShownTab::Filing;
        task
    }

    /// Opens the plan of `source` with the row of `file`, a full path below the source, selected.
    pub fn open_filing_plan_at(
        &mut self,
        source: SortSource,
        file: &std::path::Path,
    ) -> Task<Message> {
        let relative = file
            .strip_prefix(&source.path)
            .unwrap_or(file)
            .to_path_buf();
        let opened = self.open_filing_plan(source, false);
        let selected = self.update_filing_tab(ncrs_filing_view::Message::Select(relative));
        Task::batch([opened, selected])
    }

    /// Opens the tab on the plan for the attachments of the mails of a mail folder.
    pub fn open_mail_filing_plan(&mut self, source: ncrs_intake::MailSortSource) -> Task<Message> {
        let was_open = self.open_pages();
        let ctx = self.filing_ctx();
        let task = ncrs_filing_view::open_mail(&mut self.filing_view, source, &ctx)
            .map(Message::FilingView);
        self.follow_opened_pages(was_open);
        self.shown_tab = ShownTab::Filing;
        self.sync_unsent_drafts();
        Task::batch([task, self.sync_blocked_accounts()])
    }

    /// The plan of a mailbox names the mails whose answer did not go out and lies in a draft folder.
    pub(in crate::app) fn sync_unsent_drafts(&mut self) {
        let drafts: std::collections::HashMap<_, _> = self
            .mail
            .as_ref()
            .map(ncrs_mail_view::unsent_drafts)
            .unwrap_or_default()
            .into_iter()
            .collect();
        if let Some(session) = self.filing_view.mail.as_mut() {
            session.unsent_drafts = drafts;
        }
    }

    pub(in crate::app) fn update_filing_tab(
        &mut self,
        message: ncrs_filing_view::Message,
    ) -> Task<Message> {
        let was_open = self.open_pages();
        let ctx = self.filing_ctx();
        let (task, asked) = ncrs_filing_view::update(&mut self.filing_view, message, &ctx);
        let action_task = match asked {
            Some(action) => self.run_filing_action(action),
            None => Task::none(),
        };
        self.follow_opened_pages(was_open);
        self.sync_unsent_drafts();
        Task::batch([task.map(Message::FilingView), action_task])
    }

    pub(in crate::app) fn run_filing_action(&mut self, action: Ask) -> Task<Message> {
        match action {
            Ask::Close => Task::none(),
            Ask::PaneResized(resized) => self.save_pane_size(PaneKey::FilingLeft, resized.size),
            Ask::OpenActivity => self.show_hermes_page(HermesPage::Activity),
            Ask::PickFolder { start } => self.pick_granted_folder(Some(start), |folder| {
                Message::FilingView(ncrs_filing_view::Message::FolderPicked(folder))
            }),
            Ask::OpenRuleForm {
                target,
                document,
                path,
            } => self.run_hermes_flow(|hermes, ctx| {
                ncrs_hermes_ui::open_rule_form(hermes, target, document, Some(&path), ctx)
            }),
            Ask::SuggestRule { source, path } => {
                let Some(shown_source) = self
                    .filing_source()
                    .filter(|shown| shown.path == source)
                    .cloned()
                else {
                    return Task::none();
                };
                self.run_hermes_flow(|hermes, ctx| {
                    ncrs_hermes_ui::open_suggest_rule(hermes, shown_source, path, ctx)
                })
            }
            Ask::AskUndoRun { run } => {
                let shown = self.show_hermes_page(HermesPage::Activity);
                let asked = self.run_hermes_flow(|hermes, ctx| {
                    ncrs_hermes_ui::update_activity(
                        hermes,
                        ncrs_hermes_ui::ActivityMessage::AskUndo(run),
                        ctx,
                    )
                });
                Task::batch([shown, asked])
            }
            Ask::EditRule(rule) => self.run_hermes_flow(|hermes, ctx| {
                ncrs_hermes_ui::update_activity(
                    hermes,
                    ncrs_hermes_ui::ActivityMessage::EditRule(rule),
                    ctx,
                )
            }),
            Ask::ShowMail(mail) => self.show_mail(mail),
            Ask::OpenAccounts => self.show_setting(crate::messages::SettingsFeature::Servers, None),
            Ask::SetExplanationHidden(hidden) => {
                if let Some(path) = self.config_path.as_deref() {
                    let _written =
                        ncrs_config::config::write_filing_explanation_hidden(path, hidden);
                }
                self.filing_explanation_hidden = hidden;
                Task::none()
            }
            // The tab asked and got a yes: the rule goes through the same answer as on the activity page.
            Ask::MakeAutomatic { rule, oks } => {
                let asked = self.run_hermes_flow(|hermes, ctx| {
                    ncrs_hermes_ui::update_rules(
                        hermes,
                        ncrs_hermes_ui::RulesMessage::AskAutomatic { rule, oks },
                        ctx,
                    )
                });
                let answered = self.run_hermes_flow(|hermes, ctx| {
                    ncrs_hermes_ui::update_rules(
                        hermes,
                        ncrs_hermes_ui::RulesMessage::AutomaticAnswer(true),
                        ctx,
                    )
                });
                Task::batch([asked, answered])
            }
            Ask::Filed { filed, .. } => {
                let told = if self.filing_view.mail.is_some() {
                    self.update_mail(ncrs_mail_view::Message::FiledByPlan(filed))
                } else {
                    Task::none()
                };
                let listed = self.with_hermes(|hermes, ctx| {
                    ncrs_hermes_ui::runs_changed(hermes, ctx).map(Message::from)
                });
                Task::batch([told, listed, self.reload_panels()])
            }
        }
    }

    fn filing_source(&self) -> Option<&SortSource> {
        self.filing_view
            .session
            .as_ref()
            .map(|session| &session.source)
    }
}

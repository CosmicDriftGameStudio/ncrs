use crate::app::*;

impl App {
    pub(in crate::app) fn overview_facts(&self) -> OverviewFacts {
        ncrs_hermes_ui::overview_facts(&self.hermes, &self.hermes_view_ctx())
    }

    /// Opens the settings on the page of Settings that shows this Hermes page.
    pub(in crate::app) fn show_hermes_page(&mut self, page: HermesPage) -> Task<Message> {
        self.show_setting(settings_feature_of(page), None)
    }

    /// Brings the Hermes state in line with the settings page that is up: the
    /// page is loaded when it is shown and let go when the settings leave it.
    pub(in crate::app) fn sync_hermes_page(&mut self) -> Task<Message> {
        let wanted = self.settings.page.as_ref().and_then(|state| {
            settings_ui::shown_feature(&self.settings_view(state)).and_then(hermes_page_of)
        });
        if wanted == self.hermes.open_page() {
            return Task::none();
        }
        match wanted {
            Some(page) => {
                let outcome =
                    self.with_hermes(|hermes, ctx| ncrs_hermes_ui::show_page(hermes, page, ctx));
                self.refresh_activity_trouble();
                self.run_hermes_outcome(outcome)
            }
            None => ncrs_hermes_ui::leave_pages(&mut self.hermes).map(Message::from),
        }
    }

    fn refresh_activity_trouble(&mut self) {
        let trouble = self.mail_trouble_lines();
        if let Some(page) = self.hermes.activity.as_mut() {
            page.set_mailbox_trouble(trouble);
        }
    }

    /// The messages of the Hermes pages that the pages answer on their own.
    pub(in crate::app) fn update_hermes_plain(&mut self, message: Message) -> Task<Message> {
        use ncrs_hermes_ui::Message as Page;
        let page = match message {
            Message::Filing(inner) => Page::Filing(inner),
            Message::FilingStatus(inner) => Page::FilingStatus(inner),
            Message::HermesOverview(inner) => Page::HermesOverview(inner),
            Message::Rules(inner) => Page::Rules(inner),
            Message::Sorting(inner) => Page::Sorting(inner),
            Message::Targets(inner) => Page::Targets(inner),
            Message::Suggest(inner) => Page::Suggest(inner),
            Message::SavedQueries(inner) => Page::SavedQueries(inner),
            Message::Tags(inner) => Page::Tags(inner),
            Message::Activity(inner) => Page::Activity(inner),
            Message::ContinuousFiled(result) => Page::ContinuousFiled(result),
            Message::MailAutomaticDone {
                account,
                folder,
                result,
            } => Page::MailAutomaticDone {
                account,
                folder,
                result,
            },
            Message::HermesColumn(inner) => Page::HermesColumn(inner),
            _ => return Task::none(),
        };
        let outcome = self.with_hermes(|hermes, ctx| ncrs_hermes_ui::update(hermes, page, ctx));
        self.refresh_activity_trouble();
        let ran = outcome.map_or_else(Task::none, |ran| self.run_hermes_outcome(ran));
        Task::batch([ran, self.restart_mail_once_the_index_exists()])
    }

    pub(in crate::app) fn open_saved_queries(&mut self) -> Task<Message> {
        self.show_hermes_page(HermesPage::SavedQueries)
    }

    /// The full-text lookup of Hermes, when its module is ready. Without an
    /// index it answers with an error, which the box shows as no section.
    pub(in crate::app) fn document_finder(&self) -> Option<DocumentFinder> {
        self.hermes
            .filing
            .as_ref()
            .and_then(FilingModule::document_finder)
    }

    /// Sends the user to the Hermes settings, where Hermes is switched on,
    /// with the reason in the status bar.
    pub(in crate::app) fn explain_hermes_is_off(&mut self) -> Task<Message> {
        let shown = self.show_setting(crate::messages::SettingsFeature::Ai, None);
        let reason = self.lang.text(Msg::StatusHermesIsOff).to_owned();
        self.set_status_error(&reason);
        shown
    }
}

fn settings_feature_of(page: HermesPage) -> crate::messages::SettingsFeature {
    use crate::messages::SettingsFeature;
    match page {
        HermesPage::Sorting => SettingsFeature::Hermes,
        HermesPage::SavedQueries => SettingsFeature::Reports,
        HermesPage::Tags => SettingsFeature::Tags,
        HermesPage::Inspection => SettingsFeature::ReadErrors,
        HermesPage::Activity => SettingsFeature::Activity,
    }
}

pub(in crate::app) fn hermes_page_of(
    feature: crate::messages::SettingsFeature,
) -> Option<HermesPage> {
    use crate::messages::SettingsFeature;
    match feature {
        SettingsFeature::Hermes => Some(HermesPage::Sorting),
        SettingsFeature::Reports => Some(HermesPage::SavedQueries),
        SettingsFeature::Tags => Some(HermesPage::Tags),
        SettingsFeature::ReadErrors => Some(HermesPage::Inspection),
        SettingsFeature::Activity => Some(HermesPage::Activity),
        _ => None,
    }
}

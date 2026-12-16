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

    pub(in crate::app) fn refresh_activity_trouble(&mut self) {
        let trouble = self.mail_trouble_lines();
        let synced_at = self.mail.as_ref().and_then(|state| state.synced_at());
        let sync = self.mail.as_ref().and_then(|state| {
            let progress = state.sync()?;
            let account_label = state
                .mailbox_of(&progress.account, &progress.folder)
                .map_or(progress.account.clone(), |mailbox| {
                    mailbox.account_label.clone()
                });
            Some(ncrs_hermes_ui::activity_page::MailSyncLine {
                account_label,
                done: progress.done,
                of: progress.of,
                minutes_left: state.sync_minutes_left(self.wall_clock.now()),
            })
        });
        let planned = self.mail.as_ref().map_or(0, |state| {
            state.count_with_status(ncrs_ui_kit::hermes_state::HermesFileState::Planned)
        });
        let conflicts = self
            .filing_view
            .mail
            .as_ref()
            .map_or_else(Vec::new, |session| {
                ncrs_filing::sorting::rules_on_the_same_mail(&session.rows)
            });
        let on_rules = self
            .filing_view
            .mail
            .as_ref()
            .map_or_else(Vec::new, |session| {
                ncrs_filing::sorting::attachments_per_rule(&session.rows)
            });
        if let Some(page) = self.hermes.activity.as_mut() {
            page.set_mail_planned(planned);
            page.set_rule_planned(on_rules);
            page.set_rule_conflicts(conflicts);
            page.set_mail_sync(sync);
            page.set_mailbox_trouble(trouble);
            page.set_mail_synced_at(synced_at);
        }
    }

    /// The messages of the Hermes pages that the pages answer on their own.
    pub(in crate::app) fn update_hermes_plain(&mut self, message: Message) -> Task<Message> {
        use ncrs_hermes_ui::Message as Page;
        let asks_about_rules = matches!(
            &message,
            Message::Tags(crate::messages::TagsMessage::Done { .. })
        );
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
        let focus = if asks_about_rules
            && self
                .hermes
                .tags
                .as_ref()
                .is_some_and(|tags_page| tags_page.shows_in_use())
        {
            self.focus_in_use_box()
        } else {
            Task::none()
        };
        let followed = self.follow_activity_reveal();
        Task::batch([
            ran,
            focus,
            followed,
            self.restart_mail_once_the_index_exists(),
        ])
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

impl App {
    /// A key of the read errors page for the file under the cursor: the page acts on the
    /// marked files when that file is one of them.
    pub(in crate::app) fn update_read_error_cursor_key(
        &mut self,
        key: ncrs_hermes_ui::ReadErrorCursorKey,
    ) -> Task<Message> {
        use ncrs_hermes_ui::{FilingStatusMessage, ReadErrorCursorKey};
        let Some(row) = self.settings.page.as_ref().map(|page| page.focus.row) else {
            return Task::none();
        };
        let ctx = self.hermes_view_ctx();
        let read_error_message = match key {
            ReadErrorCursorKey::ProcessAgain => {
                let files = ncrs_hermes_ui::read_error_targets(&self.hermes, row, &ctx);
                (!files.is_empty()).then_some(FilingStatusMessage::ProcessFilesAgain(files))
            }
            ReadErrorCursorKey::CopyReason => {
                ncrs_hermes_ui::read_error_file_at(&self.hermes, row, &ctx)
                    .map(|listed| FilingStatusMessage::CopyReason(listed.file))
            }
        };
        read_error_message.map_or_else(Task::none, |message| {
            self.update_hermes_plain(Message::FilingStatus(message))
        })
    }

    /// A key while the keyboard is in the detail pane of the activity page: the arrows walk its
    /// buttons, Enter and Space press the one it is on, Escape goes back to the list.
    pub(in crate::app) fn activity_detail_key(
        &mut self,
        key: ncrs_settings::focus::FocusKey,
    ) -> Option<Task<Message>> {
        use ncrs_settings::focus::FocusKey;
        let at = self.hermes.activity.as_ref()?.detail_focus()?;
        let row = self.settings.page.as_ref()?.focus.row;
        let ctx = self.hermes_view_ctx();
        let buttons = ncrs_hermes_ui::activity_detail_keys(&self.hermes, row, &ctx);
        let last = buttons.len().saturating_sub(1);
        let to = |hermes: &mut ncrs_hermes_ui::Hermes, focus: Option<usize>| {
            if let Some(page) = hermes.activity.as_mut() {
                page.set_detail_focus(focus);
            }
        };
        match key {
            FocusKey::Down | FocusKey::Right => to(&mut self.hermes, Some((at + 1).min(last))),
            FocusKey::Up | FocusKey::Left => to(&mut self.hermes, at.checked_sub(1)),
            FocusKey::Escape => to(&mut self.hermes, None),
            FocusKey::Back | FocusKey::CoarseLeft | FocusKey::CoarseRight | FocusKey::Home => {}
            FocusKey::Press | FocusKey::Space => {
                let message = buttons.get(at).cloned();
                to(&mut self.hermes, None);
                return Some(
                    message.map_or_else(Task::none, |pressed| self.update(Message::from(pressed))),
                );
            }
        }
        Some(Task::none())
    }

    /// Tab on the activity page goes between its two views, with the cursor on the first row.
    pub(in crate::app) fn switch_activity_view(&mut self) -> Task<Message> {
        use ncrs_hermes_ui::activity_page::ActivityView;
        let Some(page) = self.hermes.activity.as_mut() else {
            return Task::none();
        };
        page.switch_view(match page.view() {
            ActivityView::Journal => ActivityView::Rules,
            ActivityView::Rules => ActivityView::Journal,
        });
        self.update_settings(SettingsMessage::SetFocus(ncrs_settings::focus::Focus {
            row: 0,
            ..self
                .settings
                .page
                .as_ref()
                .map_or_else(Default::default, |current| current.focus)
        }))
    }

    /// Moves the cursor to the row a link asked the journal to show.
    pub(in crate::app) fn follow_activity_reveal(&mut self) -> Task<Message> {
        let Some(target) = self
            .hermes
            .activity
            .as_mut()
            .and_then(|page| page.take_reveal())
        else {
            return Task::none();
        };
        let ctx = self.hermes_view_ctx();
        let Some(row) = ncrs_hermes_ui::activity_revealed_row(&self.hermes, target, &ctx) else {
            return Task::none();
        };
        self.update_settings(SettingsMessage::SetFocus(ncrs_settings::focus::Focus {
            row,
            ..self
                .settings
                .page
                .as_ref()
                .map_or_else(Default::default, |page| page.focus)
        }))
    }
}

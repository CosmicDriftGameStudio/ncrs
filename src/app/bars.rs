use crate::app::*;

const APP_NAME: &str = "NC-rs";

/// F1, F2 and F10: the keys of the bar while the mail form is open.
const MAIL_FORM_KEY_SLOTS: [usize; 3] = [0, 1, 9];

impl App {
    pub fn title(&self) -> String {
        format!("{APP_NAME} – {}", self.active_panel().path.display())
    }

    pub fn theme(&self) -> Theme {
        theme::app_theme()
    }

    /// The error the status line shows: a job's, else the config's.
    pub fn status_error(&self) -> Option<&str> {
        self.job_error.as_deref().or(self.config_error.as_deref())
    }

    /// The keys the bar shows: the search's while it has the keys, else the
    /// panels'. A hit list is no folder, so F7 (new folder) is left out.
    pub(in crate::app) fn function_key_bar(
        &self,
    ) -> [Option<&'static str>; keymap::FUNCTION_KEY_COUNT] {
        if self.search_has_keys() {
            return self.search_function_keys;
        }
        let mut keys = self.function_keys;
        if self.mail_form_has_keys() {
            for (slot, key) in keys.iter_mut().enumerate() {
                if !MAIL_FORM_KEY_SLOTS.contains(&slot) {
                    *key = None;
                }
            }
        }
        if self.active_panel().is_hit_list() {
            if let Some(slot) = keys.get_mut(keymap::NEW_FOLDER_SLOT) {
                *slot = None;
            }
        }
        keys
    }

    /// The mail form is open in the panel that has the keys.
    fn mail_form_has_keys(&self) -> bool {
        self.mail_owns_side(self.panels.active)
            && self
                .mail
                .as_ref()
                .is_some_and(|mail| mail.compose().is_some())
    }

    /// The slots of the key bar whose action the active panel refuses, as
    /// F4 and F6 inside an archive; they are drawn faint.
    pub(in crate::app) fn function_key_dimmed(&self) -> [bool; keymap::FUNCTION_KEY_COUNT] {
        let panel = self.active_panel();
        if self.search_has_keys() {
            return [false; keymap::FUNCTION_KEY_COUNT];
        }
        self.keymap
            .function_key_actions(keymap::KeyScope::Panel)
            .map(|slot| {
                slot.map(KeyAction::message).is_some_and(|message| {
                    refusal_for(panel, &message).is_some() || self.is_refused_by_the_trash(&message)
                })
            })
    }

    /// What the bar's path field says while the active panel is a hit list:
    /// the query, where it ran and how many files it left, with the way back.
    pub(in crate::app) fn hit_line(&self) -> Option<statusbar::HitLine> {
        let panel = self.active_panel();
        let list = panel.hit_list.as_ref()?;
        let folders = panel.entries.iter().filter(|entry| entry.is_dir).count();
        let counts = (panel.entries.len() - folders, folders);
        let scope = titlebar::tab_label(&list.scope, &self.home, false, usize::MAX);
        Some(statusbar::HitLine {
            text: ncrs_files::hit_list_flow::hit_line_text(self.lang, list, counts, &scope),
            back_key: "Esc".to_owned(),
            back_label: self.lang.text(Msg::HitListBackHint).to_owned(),
        })
    }

    /// What the status bar shows instead of the panel's entry while the search
    /// has the keys: the cursor's file below the root.
    /// Empty without a cursor, so the panel's entry does not pose as the
    /// search's.
    /// The status line while the active panel shows mail.
    pub(in crate::app) fn mail_status(&self) -> Option<statusbar::MailStatus<Message>> {
        if !self.mail_owns_side(self.panels.active) {
            return None;
        }
        let state = self.mail.as_ref()?;
        let ctx = self.mail_view_ctx(&[]);
        if let Some((heading, draft)) = ncrs_mail_view::compose_status_words(state, self.lang) {
            return Some(statusbar::MailStatus {
                place: heading,
                activity: None,
                on_activity: Message::HermesPage(HermesPage::Activity),
                filed_today: Some(draft),
                waiting: None,
                sync: ncrs_mail_view::sync_text(state, ctx),
                notice: None,
            });
        }
        Some(statusbar::MailStatus {
            place: ncrs_mail_view::place_text(state, ctx),
            notice: state.notice().map(str::to_owned),
            activity: Some(self.lang.text(Msg::MailViewStatusActivity).to_owned()),
            on_activity: Message::HermesPage(HermesPage::Activity),
            filed_today: ncrs_mail_view::filed_today_text(state, ctx),
            waiting: self
                .filing_view
                .mail
                .as_ref()
                .and_then(|_| ncrs_mail_view::waiting_text(state, ctx)),
            sync: ncrs_mail_view::sync_text(state, ctx),
        })
    }

    /// The function key bar under file panels. On a file that came by mail the right end names
    /// the key that sends files by mail, as the mail boards draw it.
    pub(in crate::app) fn file_panel_function_keys(&self) -> Element<'_, Message> {
        let labels = self.function_key_bar();
        let dimmed = self.function_key_dimmed();
        if self.search_has_keys() {
            return self.search_function_keys_hinted(&labels, &dimmed);
        }
        if self.panels.mail_origin_of_cursor().is_none() {
            return fkeys::view_dimmed(&labels, &dimmed, &self.palette);
        }
        let send_key = self
            .keymap
            .shortcut_label(&KeyAction::SendByMail.message())
            .unwrap_or_default();
        let hints = [
            (send_key, self.lang.text(Msg::ActionSendByMail).to_owned()),
            (
                ncrs_ui_kit::format::menu_key_label().to_owned(),
                self.lang.text(Msg::MailViewHintMenu).to_owned(),
            ),
            (
                self.lang.text(Msg::MailViewHintSpaceKey).to_owned(),
                self.lang.text(Msg::MailViewHintMark).to_owned(),
            ),
            (
                "Tab".to_owned(),
                self.lang.text(Msg::MailViewHintOtherPanel).to_owned(),
            ),
        ];
        let side: Vec<ncrs_ui_kit::fkeys_hinted::SideHint<'_>> = hints
            .iter()
            .map(|(key, label)| ncrs_ui_kit::fkeys_hinted::SideHint { key, label })
            .collect();
        ncrs_ui_kit::fkeys_hinted::view_hinted(&labels, &dimmed, &side, &self.palette)
    }

    /// The keys of the search with, at the right end, what the other keys do while the search has them.
    fn search_function_keys_hinted<'a>(
        &self,
        labels: &[Option<&'a str>; keymap::FUNCTION_KEY_COUNT],
        dimmed: &[bool; keymap::FUNCTION_KEY_COUNT],
    ) -> Element<'a, Message> {
        let field_key = self
            .keymap
            .bindings_of(KeyAction::Search)
            .filter_map(keymap::binding_label)
            .last()
            .unwrap_or_default();
        let hints = [
            (
                "\u{23ce}".to_owned(),
                self.lang.text(Msg::SearchHintShowInOther).to_owned(),
            ),
            (field_key, self.lang.text(Msg::DialogHintTab).to_owned()),
            (
                "Tab".to_owned(),
                self.lang.text(Msg::MailViewHintOtherPanel).to_owned(),
            ),
            (
                self.lang.text(Msg::MailViewHintSpaceKey).to_owned(),
                self.lang.text(Msg::MailViewHintMark).to_owned(),
            ),
            (
                ncrs_ui_kit::format::menu_key_label().to_owned(),
                self.lang.text(Msg::MailViewHintMenu).to_owned(),
            ),
            (
                "Esc".to_owned(),
                self.lang.text(Msg::DialogHintEscape).to_owned(),
            ),
        ];
        let side: Vec<ncrs_ui_kit::fkeys_hinted::SideHint<'_>> = hints
            .iter()
            .map(|(key, label)| ncrs_ui_kit::fkeys_hinted::SideHint { key, label })
            .collect();
        let fitted =
            ncrs_ui_kit::fkeys_hinted::fit_side_hints(labels, &side, self.window_size.width);
        ncrs_ui_kit::fkeys_hinted::view_hinted(labels, dimmed, &fitted, &self.palette)
    }

    /// "Abgleich 14:19 · Privat · Gmail" at the right end of the bar over file panels, once the
    /// mail accounts have been read.
    pub(in crate::app) fn file_panels_mail_sync(&self) -> Option<String> {
        if let Some(learning) = self.learn_status() {
            return Some(learning);
        }
        if self.mail_accounts.is_empty() {
            return None;
        }
        match self.mail.as_ref() {
            Some(state) => ncrs_mail_view::sync_text(state, self.mail_view_ctx(&[])),
            None => self.mail_last_read.sync.clone(),
        }
    }

    /// "9 Regeln aus Vorschlägen: 6 mit OK, 3 automatisch · 4 Vorschläge neu" while the dialog of
    /// the rules learned from mail is open.
    fn learn_status(&self) -> Option<String> {
        let Some(ncrs_hermes_ui::suggest::Found::Mail(found)) =
            self.hermes.suggest.as_ref()?.found.as_ref()
        else {
            return None;
        };
        let rules = self.hermes.rules.as_ref()?;
        let taken = found.taken.iter().filter_map(|decided| decided.rule);
        let automatic = taken
            .clone()
            .filter(|rule| rules.mail_of(*rule).stage == ncrs_index::RuleStage::Automatic)
            .count();
        Some(learn_summary(
            self.lang,
            taken.count() - automatic,
            automatic,
            found.fresh.len(),
        ))
    }

    pub(in crate::app) fn search_status(&self) -> Option<String> {
        let status = self
            .search
            .status_with_hermes(self.search_has_keys(), self.lang)?;
        if status.is_empty() {
            return self
                .search
                .summary_line(&self.home, self.lang)
                .or(Some(status));
        }
        Some(status)
    }

    /// "Privat · etwa 6 min": the account and, once the rate is known, how long the read still takes.
    fn mail_sync_detail(&self, account: &str) -> String {
        let left = self
            .mail
            .as_ref()
            .and_then(|mail| mail.sync_minutes_left(self.wall_clock.now()));
        match left {
            Some(minutes) => format!(
                "{account} \u{b7} {}",
                ncrs_i18n::fill_template(
                    self.lang.text(Msg::JobMailSyncEta),
                    &[("{minutes}", &minutes.to_string())],
                )
            ),
            None => account.to_owned(),
        }
    }

    /// What the status bar shows about the queue: the running job, how far
    /// along it is, how many wait, and whether Escape will stop it.
    pub(in crate::app) fn job_status(&self) -> Option<statusbar::JobStatus> {
        let Some(running) = self.jobs.running() else {
            if let Some(tick) = self.space_progress.as_ref() {
                return Some(statusbar::JobStatus {
                    label: self.lang.text(Msg::SpaceTabTitle),
                    done: tick.done,
                    total: tick.total,
                    waiting: 0,
                    fraction: None,
                    abortable: false,
                    detail: None,
                });
            }
            if let Some(sync) = self.mail.as_ref().and_then(|mail| mail.sync()) {
                let name = self
                    .mail_accounts
                    .iter()
                    .find(|account| account.id == sync.account)
                    .map_or(sync.account.as_str(), |account| account.name.as_str());
                return Some(statusbar::JobStatus {
                    label: self.lang.text(Msg::JobMailSync),
                    done: sync.done,
                    total: sync.of,
                    waiting: 0,
                    fraction: None,
                    abortable: false,
                    detail: Some(self.mail_sync_detail(name)),
                });
            }
            // The folder size walks do not run through the queue.
            let progress = self.panels.folder_size_progress()?;
            return Some(statusbar::JobStatus {
                label: self.lang.text(Msg::JobFolderSizes),
                done: progress.done,
                total: progress.total,
                waiting: 0,
                fraction: None,
                abortable: true,
                detail: Some(progress.name),
            });
        };
        // The tick from the blocking thread, not a row counter: F5 on one
        // directory with fifty thousand files is one row and fifty thousand
        // items, and the bar has to say the second number.
        let (done, total) = match &self.job_progress {
            Some(tick) => (tick.done, tick.total),
            None => (0, running.total.unwrap_or(0)),
        };
        let file_progress = self.ops.running_progress();
        Some(statusbar::JobStatus {
            label: self.lang.text(running.kind.label()),
            done,
            total,
            fraction: file_progress
                .as_ref()
                .map(ncrs_ops::transfer::view::fraction_done),
            waiting: self.jobs.waiting() + self.ops.waiting.len(),
            // Escape belongs to the prompt while one is open, so the hint is
            // only true when nothing else is claiming the key.
            abortable: self.ops.prompt.is_none() && !self.ops.conflict_is_open(),
            detail: file_progress
                .and_then(|shown| ncrs_ops::transfer::view::status_detail(&shown, self.lang)),
        })
    }

    /// What a click on the job line opens: the queue when jobs wait, else the
    /// progress of the running one.
    pub(in crate::app) fn job_press(&self) -> Option<Message> {
        if !self.ops.waiting.is_empty() {
            return Some(Message::Ops(OpsMessage::Queue(
                ncrs_ops::QueueMessage::Open,
            )));
        }
        self.ops
            .running_progress()
            .is_some()
            .then_some(Message::Ops(OpsMessage::TransferDialog(
                TransferDialogMessage::ShowProgress,
            )))
    }

    /// "Firma: Passwort abgelehnt": the first mail account that is out of
    /// reach, for the right end of the status bar, in red.
    pub(in crate::app) fn mail_trouble_line(&self) -> Option<String> {
        let Some(mail) = self.mail.as_ref() else {
            return self.mail_failure_lines().into_iter().next();
        };
        self.mail_accounts.iter().find_map(|account| {
            let word = ncrs_mail_view::state_word(&mail.account_state(&account.id))?;
            Some(format!("{}: {}", account.name, self.lang.text(word)))
        })
    }

    /// Every mail account that is out of reach, worded "Firma: Passwort abgelehnt", for the
    /// activity page.
    pub(in crate::app) fn mail_trouble_lines(&self) -> Vec<String> {
        let Some(mail) = self.mail.as_ref() else {
            return self.mail_failure_lines();
        };
        self.mail_accounts
            .iter()
            .filter_map(|account| {
                let word = ncrs_mail_view::state_word(&mail.account_state(&account.id))?;
                Some(format!("{}: {}", account.name, self.lang.text(word)))
            })
            .collect()
    }

    /// The Mailboxes group of the drive menu: all inboxes first, then one row
    /// per account and folder, each with how many mails are new or why the
    /// account cannot be read.
    pub(in crate::app) fn drive_menu_mailboxes(&self) -> Vec<ncrs_files::volumes_view::MailboxRow> {
        use ncrs_files::volumes_view::{MailboxKind, MailboxRow, MailboxState};
        let new_in_inboxes: usize = self.mail.as_ref().map_or(0, |mail| {
            mail.mailboxes
                .iter()
                .filter(|mailbox| mailbox.is_inbox)
                .map(|mailbox| mailbox.unread)
                .sum()
        });
        let state_of = |account: &str, folder: &str| {
            let Some(mail) = self.mail.as_ref() else {
                return MailboxState::Quiet;
            };
            if let Some(word) = ncrs_mail_view::state_word(&mail.account_state(account)) {
                return MailboxState::Trouble(self.lang.text(word).to_owned());
            }
            match mail
                .mailbox_of(account, folder)
                .map_or(0, |mailbox| mailbox.unread)
            {
                0 => MailboxState::Quiet,
                count => MailboxState::New(count),
            }
        };
        let mut rows = Vec::new();
        if !self.mail_accounts.is_empty() {
            rows.push(MailboxRow {
                kind: MailboxKind::AllInboxes {
                    accounts: self.mail_accounts.len(),
                },
                account: String::new(),
                folder: String::new(),
                name: String::new(),
                address: String::new(),
                state: if new_in_inboxes == 0 {
                    MailboxState::Quiet
                } else {
                    MailboxState::New(new_in_inboxes)
                },
            });
        }
        // One row per account, on its inbox; the other folders are chosen in the list.
        for account in &self.mail_accounts {
            let read_inbox = self.mail.as_ref().and_then(|mail| {
                mail.mailboxes
                    .iter()
                    .find(|mailbox| mailbox.is_inbox && mailbox.account == account.id)
                    .map(|mailbox| mailbox.folder.clone())
            });
            let folder = read_inbox
                .or_else(|| {
                    account
                        .folders
                        .iter()
                        .find(|folder| folder.eq_ignore_ascii_case("INBOX"))
                        .or_else(|| account.folders.first())
                        .cloned()
                })
                .unwrap_or_else(|| "INBOX".to_owned());
            rows.push(MailboxRow {
                kind: MailboxKind::Folder,
                account: account.id.clone(),
                state: state_of(&account.id, &folder),
                folder,
                name: account.name.clone(),
                address: account.address.clone(),
            });
        }
        rows
    }

    /// Records why a job failed. The status bar reads it; nothing else does, so
    /// it is a string rather than a typed error — the layer that knew the kind
    /// already wrote the wording.
    pub(in crate::app) fn set_status_error(&mut self, reason: &str) {
        self.job_error = Some(reason.to_string());
        self.job_error_press = None;
        self.notice = None;
    }

    /// An error the user can press, for instance to open the trash in the Finder.
    pub(in crate::app) fn set_status_error_with_press(&mut self, reason: &str, press: Message) {
        self.set_status_error(reason);
        self.job_error_press = Some(press);
    }

    pub(in crate::app) fn filing_badge(&self) -> Option<statusbar::FilingBadge<Message>> {
        ncrs_hermes_ui::filing_badge(&self.hermes, self.lang).map(|badge| statusbar::FilingBadge {
            text: badge.text,
            failing: badge.failing,
            on_press: Message::FilingStatus(badge.on_press),
        })
    }

    /// The repository of the active panel, once git has been read.
    pub(in crate::app) fn git_line(&self) -> Option<statusbar::GitLine> {
        let summary = self.active_panel().git.summary.as_ref()?;
        let branch = summary
            .branch
            .clone()
            .or_else(|| summary.head_short.clone())?;
        Some(statusbar::GitLine {
            branch,
            ahead: summary.ahead,
            behind: summary.behind,
            changed: ncrs_i18n::fill_template(
                self.lang.text(Msg::StatusGitChanged),
                &[("{count}", &summary.changed.to_string())],
            ),
        })
    }

    pub(in crate::app) fn hermes_line(&self) -> Option<statusbar::HermesStatusLine<Message>> {
        let cursor = self.active_panel().selected_entry()?;
        let line = ncrs_hermes_ui::hermes_line(&self.hermes, Some(&cursor.path), self.lang)?;
        let question = line.is_question.then(|| statusbar::QuestionAnswer {
            explanation: line.explanation,
            key: self.keymap.shortcut_label(&Message::FilingStatus(
                ncrs_hermes_ui::FilingStatusMessage::OpenQuestion,
            )),
            link: self.lang.text(Msg::StatusAnswerQuestion).to_owned(),
            on_press: Message::FilingStatus(ncrs_hermes_ui::FilingStatusMessage::OpenQuestion),
        });
        Some(statusbar::HermesStatusLine {
            text: line.text,
            question,
        })
    }

    pub(in crate::app) fn title_bar_view(&self) -> Element<'_, Message> {
        let tab = |side: PanelSide| {
            let title = match self.search.view.as_ref() {
                _ if self.mail_owns_side(side) => {
                    titlebar::TabTitle::Mail(self.mail_tab_title(side))
                }
                _ if side == self.mail_side
                    && self.shown_tab != ShownTab::Panels
                    && self.mail.as_ref().is_some_and(|m| !m.is_reading()) =>
                {
                    titlebar::TabTitle::Mail(self.mail_tab_title(side))
                }
                // A mail opened from a file leaves that panel its folder; the tab beside it is the mail.
                _ if side == self.mail_side
                    && self
                        .mail
                        .as_ref()
                        .is_some_and(|m| m.is_reading() && m.back_to_list) =>
                {
                    titlebar::TabTitle::Mail(self.mail_tab_title(side))
                }
                _ if self.panel(side).is_hit_list() => {
                    let query = self
                        .panel(side)
                        .hit_list
                        .as_ref()
                        .map_or("", |list| list.query.as_str());
                    titlebar::TabTitle::HitList(fill_template(
                        self.lang.text(Msg::HitListTab),
                        &[("{query}", query)],
                    ))
                }
                Some(search) if self.search.open && side == self.search.side => {
                    titlebar::TabTitle::Search(ncrs_search::title_at(search, self.lang, &self.home))
                }
                _ => match self.ops.trash_view.as_ref() {
                    Some(view) if side == self.ops.trash_side => titlebar::TabTitle::Trash(
                        trash_ui::heading(view.reach, self.lang).to_owned(),
                    ),
                    _ => titlebar::TabTitle::Path {
                        path: &self.panel(side).path,
                        loading: self.panel(side).loading,
                    },
                },
            };
            titlebar::Tab {
                side,
                title,
                active: self.panels.active == side && self.shown_tab == ShownTab::Panels,
            }
        };
        titlebar::view(&titlebar::TitleBar {
            tabs: [tab(PanelSide::Left), tab(PanelSide::Right)],
            page_tabs: self.page_tabs(),
            window_width: self.window_size.width,
            first_tab: self.title_tabs_first,
            home: &self.home,
            lang: self.lang,
            palette: &self.palette,
        })
    }

    pub(in crate::app) fn open_pages(&self) -> tab_stops::OpenPages {
        tab_stops::OpenPages {
            settings: self.settings.page.is_some(),
            monitor: self.monitor.is_open(),
            viewer: self.viewer.is_open(),
            notes: self.notes.is_open(),
            filing: ncrs_filing_view::is_open(&self.filing_view),
            repos: self.repos.is_some(),
            space: self.space.is_some(),
            mail: self.mail_is_read(),
            git: self.git_tabs.ids(),
        }
    }

    pub(in crate::app) fn settings_shown(&self) -> bool {
        self.settings.page.is_some() && self.shown_tab == ShownTab::Settings
    }

    pub(in crate::app) fn monitor_shown(&self) -> bool {
        self.monitor.is_open() && self.shown_tab == ShownTab::Monitor
    }

    pub(in crate::app) fn viewer_shown(&self) -> bool {
        self.viewer.is_open() && self.shown_tab == ShownTab::Viewer
    }

    pub(in crate::app) fn notes_shown(&self) -> bool {
        self.notes.is_open() && self.shown_tab == ShownTab::Notes
    }

    pub(in crate::app) fn git_shown(&self) -> bool {
        self.shown_git_tab().is_some()
    }

    pub(in crate::app) fn repos_shown(&self) -> bool {
        self.repos.is_some() && self.shown_tab == ShownTab::Repos
    }

    pub(in crate::app) fn space_shown(&self) -> bool {
        self.space.is_some() && self.shown_tab == ShownTab::Space
    }

    /// The mail list and its preview sit in the two panels, until a mail is read on its own page.
    pub(in crate::app) fn mail_sides(&self) -> bool {
        self.shown_tab == ShownTab::Panels
            && self.mail.as_ref().is_some_and(|mail| !mail.is_reading())
    }

    /// The panel of `side` shows mail: the list side always, the other side while a mail is open
    /// in it (or the plan of "Einsortieren…"); otherwise it stays a file panel. A search open on a side keeps it:
    /// the results stand there and the mailbox on the other side.
    pub(in crate::app) fn mail_owns_side(&self, side: PanelSide) -> bool {
        self.mail_sides()
            && !(self.search.open && side == self.search.side)
            && (side == self.mail_side
                || self
                    .mail
                    .as_ref()
                    .is_some_and(|mail| mail.other_side_shown()))
    }

    pub(in crate::app) fn mail_is_read(&self) -> bool {
        self.mail.as_ref().is_some_and(|mail| mail.is_reading())
    }

    /// The page of a mail that is read.
    pub(in crate::app) fn mail_page_shown(&self) -> bool {
        self.mail.is_some() && self.shown_tab == ShownTab::Mail
    }

    /// Mail takes the keys: the reading page, or the panel that is active shows mail.
    pub(in crate::app) fn mail_shown(&self) -> bool {
        self.mail_page_shown() || self.mail_owns_side(self.panels.active)
    }

    pub(in crate::app) fn mail_tab_title(&self, side: PanelSide) -> String {
        let Some(state) = &self.mail else {
            return String::new();
        };
        let (list, preview) = ncrs_mail_view::side_titles(state, self.mail_view_ctx(&[]));
        if side == self.mail_side {
            list
        } else {
            preview
        }
    }

    pub(in crate::app) fn filing_shown(&self) -> bool {
        ncrs_filing_view::is_open(&self.filing_view) && self.shown_tab == ShownTab::Filing
    }

    pub(in crate::app) fn page_tabs(&self) -> Vec<titlebar::PageTabState> {
        let mut tabs = Vec::new();
        if self.settings.page.is_some() {
            tabs.push(titlebar::PageTabState {
                page: titlebar::PageTab::Settings,
                active: self.shown_tab == ShownTab::Settings,
            });
        }
        if self.monitor.is_open() {
            tabs.push(titlebar::PageTabState {
                page: titlebar::PageTab::System,
                active: self.shown_tab == ShownTab::Monitor,
            });
        }
        if self.viewer.is_open() {
            tabs.push(titlebar::PageTabState {
                page: titlebar::PageTab::Viewer(self.viewer.title().unwrap_or_default().to_owned()),
                active: self.shown_tab == ShownTab::Viewer,
            });
        }
        if self.notes.is_open() {
            tabs.push(titlebar::PageTabState {
                page: titlebar::PageTab::Notes,
                active: self.shown_tab == ShownTab::Notes,
            });
        }
        if self.repos.is_some() {
            tabs.push(titlebar::PageTabState {
                page: titlebar::PageTab::Repos,
                active: self.shown_tab == ShownTab::Repos,
            });
        }
        if self.space.is_some() {
            tabs.push(titlebar::PageTabState {
                page: titlebar::PageTab::Space(
                    self.space_last_scan
                        .as_ref()
                        .map(|scan| scan.volume_name.clone())
                        .filter(|name| !name.is_empty()),
                ),
                active: self.shown_tab == ShownTab::Space,
            });
        }
        if let Some(state) = self.mail.as_ref().filter(|mail| mail.is_reading()) {
            tabs.push(titlebar::PageTabState {
                page: titlebar::PageTab::Mail(ncrs_mail_view::tab_title(
                    state,
                    self.mail_view_ctx(&[]),
                )),
                active: self.shown_tab == ShownTab::Mail,
            });
        }
        for (id, state) in self.git_tabs.iter() {
            if let Some(title) = ncrs_git_view::tab_title(state, self.lang) {
                tabs.push(titlebar::PageTabState {
                    page: titlebar::PageTab::Git(id, title, state.name.clone()),
                    active: self.shown_tab == ShownTab::Git(id),
                });
            }
        }
        if let Some(title) = ncrs_filing_view::tab_title(&self.filing_view, self.lang) {
            tabs.push(titlebar::PageTabState {
                page: titlebar::PageTab::Filing(title),
                active: self.shown_tab == ShownTab::Filing,
            });
        }
        tabs
    }

    /// The name of the colour theme when the palette is one of the presets.
    pub(in crate::app) fn theme_name(&self) -> Option<String> {
        ThemePreset::ALL
            .into_iter()
            .find(|preset| preset.palette() == self.palette)
            .map(|preset| {
                let name = preset.name();
                let mut letters = name.chars();
                letters.next().map_or_else(String::new, |first| {
                    first.to_uppercase().chain(letters).collect()
                })
            })
    }
}

fn learn_summary(lang: Language, with_ok: usize, automatic: usize, fresh: usize) -> String {
    let counted = |count: usize, one: Msg, other: Msg| {
        if count == 1 {
            lang.text(one).to_owned()
        } else {
            ncrs_i18n::fill_template(lang.text(other), &[("{count}", &count.to_string())])
        }
    };
    ncrs_i18n::fill_template(
        lang.text(Msg::StatusLearnSummary),
        &[
            (
                "{rules}",
                &counted(
                    with_ok + automatic,
                    Msg::StatusLearnRulesOne,
                    Msg::StatusLearnRulesOther,
                ),
            ),
            ("{with_ok}", &with_ok.to_string()),
            ("{automatic}", &automatic.to_string()),
            (
                "{new}",
                &counted(fresh, Msg::StatusLearnNewOne, Msg::StatusLearnNewOther),
            ),
        ],
    )
}

#[cfg(test)]
mod learn_summary_tests {
    use super::*;

    #[test]
    fn the_learn_line_counts_in_singular_and_plural() {
        assert_eq!(
            learn_summary(Language::German, 6, 3, 4),
            "9 Regeln aus Vorschl\u{e4}gen: 6 mit OK, 3 automatisch \u{b7} 4 Vorschl\u{e4}ge neu"
        );
        assert_eq!(
            learn_summary(Language::English, 1, 0, 1),
            "1 rule from proposals: 1 with OK, 0 automatic \u{b7} 1 proposal new"
        );
    }
}

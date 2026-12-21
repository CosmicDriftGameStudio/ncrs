use crate::app::*;

impl App {
    /// Writes the current routing state into the cell the keyboard reads.
    ///
    /// A no-op before the first `subscription()` call, which is the only time
    /// there is no cell — the subscription creates it.
    pub(in crate::app) fn publish_key_state(&mut self) {
        let state = self.prompt_key_state();
        // An overlay answers Escape itself.
        let search_open = self.search_has_keys() && !self.overlay_is_open();
        let job_running = state.job_running;
        let line_drag = self.line_drag_given_up();
        let hermes_dialog = if state.top_modal() == Some(Modal::HermesDialog) {
            state.hermes_dialog
        } else {
            HermesDialogKeys::Closed
        };
        let mut input = self.input.lock();
        input.line_drag = line_drag;
        input.path_editing = state.path_editing;
        input.command_line = state.command_line;
        input.search_open = search_open;
        input.job_running = job_running;
        input.quick_open = state.quick_open;
        input.command_palette = state.command_palette;
        input.key_bindings = self
            .settings
            .key_bindings
            .as_ref()
            .is_some_and(|shortcuts| !shortcuts.is_recording());
        input.theme_fetch = state.theme_fetch;
        input.transfer_dialog = state.transfer_dialog;
        input.permissions_dialog = state.permissions_dialog;
        input.batch_rename_dialog = state.batch_rename_dialog;
        input.hermes_dialog = hermes_dialog;
        input.settings = self.settings_shown() && !self.blocking_overlay_is_open();
        input.tags_menu_key = input.settings
            && self
                .settings
                .page
                .as_ref()
                .is_some_and(|page| page.feature == ncrs_config::SettingsFeature::Tags)
            && self
                .hermes
                .tags
                .as_ref()
                .is_some_and(|page| !page.dialog_is_open() && page.row_menu().is_none());
        input.monitor = state.monitor;
        input.viewer = state.viewer;
        input.notes = self.notes_shown() && !self.blocking_overlay_is_open();
        input.notes_menu_key = input.notes
            && self.notes.key_mode() == ncrs_notes::KeyMode::Tree
            && !self.notes.searching();
        input.filing = self.filing_shown() && !self.blocking_overlay_is_open();
        input.filing_renaming = input.filing && state.filing_keys.renaming;
        // Escape leaves the bar through the same message that leaves a question.
        input.filing_question =
            input.filing && (state.filing_keys.question || state.filing_keys.bar);
        input.repos = self.repos_shown() && !self.blocking_overlay_is_open();
        input.mail = self.mail_shown() && !self.blocking_overlay_is_open();
        input.space = self.space_shown() && !self.blocking_overlay_is_open();
        input.git = self
            .shown_git_tab()
            .filter(|_| !self.blocking_overlay_is_open());
        input.repos_menu_key = input.repos && !state.repos_text && !state.repos_menu;
        input.mail_menu_key = input.mail
            && !state.mail_confirm
            && !state.mail_move
            && !state.mail_compose
            && !state.mail_menu;
        input.space_menu_key =
            input.space && !state.space_filter && !state.space_menu && !state.space_confirm;
        input.git_menu_key = input.git.is_some() && state.git_context.takes_menu_key();
        input.monitor_filter = self.monitor_shown()
            && self.monitor.filter_has_focus()
            && !self.blocking_overlay_is_open();
        input.monitor_menu = self.monitor_shown()
            && !self.monitor.filter_has_focus()
            && !self.blocking_overlay_is_open();
        drop(input);
        // `get` rather than `get_or_init`: the cell is created by the
        // subscription, and `update` must not create it — a cell nothing reads
        // would just be a value nobody sees. Before the first `subscription()`
        // call there is nothing to publish to, and that is fine: no keys have
        // been pressed yet.
        if let Some(cell) = self.key_state.get() {
            *cell
                .0
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = state;
        }
    }

    /// What gives up the drag of a line between two areas or columns, whichever tab has one.
    fn line_drag_given_up(&self) -> Option<Message> {
        use ncrs_ui_kit::splitter::SplitMessage::Cancelled;
        let git = self.git_tabs.iter().flat_map(|(id, state)| {
            [
                (
                    state.split.is_dragging(),
                    Message::GitView(id, ncrs_git_view::Message::Split(Cancelled)),
                ),
                (
                    state.column_split.is_dragging(),
                    Message::GitView(id, ncrs_git_view::Message::ColumnSplit(Cancelled)),
                ),
            ]
        });
        let repos = self.repos.as_ref();
        [
            (
                self.panels.split.is_dragging(),
                Message::Panel(PanelMessage::Split(Cancelled)),
            ),
            (
                self.monitor.split.is_dragging(),
                Message::Monitor(MonitorMessage::Split(Cancelled)),
            ),
            (
                self.notes.split.is_dragging(),
                Message::Notes(ncrs_notes::Message::Split(Cancelled)),
            ),
            (
                self.filing_view.split.is_dragging(),
                Message::FilingView(ncrs_filing_view::Message::Split(Cancelled)),
            ),
            (
                repos.is_some_and(|state| state.panes.is_dragging()),
                Message::Repos(ncrs_repos::Message::PaneSplit(Cancelled)),
            ),
            (
                repos.is_some_and(|state| state.split.is_dragging()),
                Message::Repos(ncrs_repos::Message::Split(Cancelled)),
            ),
            (
                self.space
                    .as_ref()
                    .is_some_and(|state| state.split.is_dragging()),
                Message::Space(ncrs_space_view::Message::Split(Cancelled)),
            ),
            (
                self.settings
                    .page
                    .as_ref()
                    .is_some_and(|page| page.split.is_dragging()),
                Message::Settings(SettingsMessage::Split(Cancelled)),
            ),
        ]
        .into_iter()
        .chain(git)
        .find_map(|(dragged, give_up)| dragged.then_some(give_up))
    }

    /// The state the key routing needs, cheap to clone.
    pub(in crate::app) fn prompt_key_state(&self) -> PromptKeyState {
        let job_running = self.jobs.is_busy() || self.panels.folder_size_run.is_some();
        let config_error = self.config_error.is_some();
        let volume_menu = self.panels.volume_menu.is_some();
        let mail_box = self.panels.mail_box().is_some();
        let header_menu = self.panels.header_menu.is_some();
        let context_menu = self.panels.context_menu.is_some();
        let favourite_menu = self.favourite_menu.is_some();
        let context_submenu = self
            .panels
            .context_menu
            .as_ref()
            .is_some_and(ContextMenu::submenu_is_open);
        let confirm_again = !self.hermes.confirm_again.is_empty();
        let hermes_dialog = self.hermes_dialog_keys();
        let activity_open = self.settings_shown()
            && self.hermes.open_page() == Some(HermesPage::Activity)
            && self.hermes.activity.is_some();
        let read_errors_open =
            self.settings_shown() && self.hermes.open_page() == Some(HermesPage::Inspection);
        let saved_query_edit = self.settings_shown()
            && self
                .hermes
                .saved_queries
                .as_ref()
                .is_some_and(ncrs_hermes_ui::saved_queries::SavedQueries::edit_is_open);
        let activity_page = self.settings_shown()
            && self.hermes.open_page() == Some(HermesPage::Activity)
            && ncrs_hermes_ui::enter_has_work(&self.hermes);
        let tags_menu = self.settings_shown()
            && self
                .hermes
                .tags
                .as_ref()
                .is_some_and(|page| page.row_menu().is_some());
        let appearance_page = self.settings_shown()
            && self.settings.page.as_ref().is_some_and(|page| {
                matches!(
                    page.feature,
                    crate::messages::SettingsFeature::Look
                        | crate::messages::SettingsFeature::Index
                )
            });
        let path_editing =
            self.panels.path_field.is_some() || self.panels.renaming_side().is_some();
        let command_line = self.command_line.is_focused();
        let search = self.search_has_keys();
        let trash = self.trash_has_keys();
        let hit_list = self.active_panel().is_hit_list();
        let quick_open = self.quick_open.is_some();
        let command_palette = self.command_palette.is_some();
        let key_bindings = self.settings.key_bindings.is_some();
        let key_bindings_recording = self
            .settings
            .key_bindings
            .as_ref()
            .is_some_and(KeyBindings::is_recording);
        let filing_card = self
            .hermes
            .filing
            .as_ref()
            .is_some_and(FilingModule::card_can_be_dismissed);
        let theme_fetch = self.settings.theme_fetch.is_some();
        let about = self.about.is_some();
        let ocr_models = self.settings.ocr_models.is_some();
        let ai_model = self.settings.ai_card_is_shown();
        let model_details_keys = self.settings.model_card_has_details();
        let grant_dialog = self.grant_dialog;
        let trial_dialog = self.store.locked_dialog().is_some();
        let connect_dialog = self.remote_ui.dialog.is_some();
        let compare_dialog = self.compare.dialog_is_open();
        let settings = self.settings_shown();
        let monitor = self.monitor_shown();
        let monitor_filter = monitor && self.monitor.filter_has_focus();
        let monitor_dialog = monitor && self.monitor.dialog_is_open();
        let monitor_menu = monitor && self.monitor.menu_is_open();
        let monitor_drive_focused = monitor && self.monitor.drive_list_has_focus();
        let monitor_bar_focused = self.monitor.bar_focus.filter(|_| monitor);
        let viewer = self.viewer_shown();
        let viewer_markdown = viewer && self.viewer.shows_markdown();
        let notes = self.notes_shown();
        let notes_keys = if notes {
            self.notes.key_mode()
        } else {
            ncrs_notes::KeyMode::Tree
        };
        let filing = self.filing_shown();
        let filing_keys = ncrs_filing_view::key_facts(&self.filing_view);
        let repos = self.repos_shown();
        let repos_text = repos && self.repos.as_ref().is_some_and(|state| state.takes_text());
        let repos_menu = repos && self.repos.as_ref().is_some_and(|state| state.menu_open());
        let mail = self.mail_shown();
        let mail_state = self.mail.as_ref().filter(|_| mail);
        let mail_confirm = mail_state.is_some_and(|state| state.confirm().is_some());
        let mail_move = mail_state
            .is_some_and(|state| state.move_picker().is_some() || state.filing().is_some());
        let mail_menu = mail_state.is_some_and(|state| state.row_menu().is_some());
        let mail_form = mail_state.and_then(|state| state.compose());
        let mail_compose = mail_form.is_some();
        let mail_draft_ask = mail_form.is_some_and(|form| form.ask.is_some());
        let mail_suggestions = mail_form.is_some_and(|form| !form.suggestions.is_empty());
        let space = self.space_shown();
        let space_filter = space
            && self
                .space
                .as_ref()
                .is_some_and(|state| state.filter_focused());
        let space_menu = space && self.space.as_ref().is_some_and(|state| state.menu_open());
        let space_confirm = space
            && self
                .space
                .as_ref()
                .is_some_and(|state| state.confirm().is_some());
        let git = self.shown_git_tab();
        let git_state = git.and_then(|id| self.git_tabs.get(id));
        let git_context = git_state
            .map(|state| state.key_context())
            .unwrap_or_default();
        let transfer_dialog = self.ops.transfer_dialog.is_some();
        let transfer_progress = self.ops.progress_mask_is_open();
        let permissions_dialog = self.ops.permissions_dialog.is_some();
        let batch_rename_dialog = self.ops.batch_rename.is_some();
        let start_over_dialog = self.start_over_dialog;
        let open_file_dialog = self.ops.open_file_dialog.is_some();
        let quit_dialog = self.ops.quit_dialog;
        let delete_dialog = match &self.ops.delete_dialog {
            None => DeleteKeys::Closed,
            Some(deletion) if deletion.permanent => DeleteKeys::Permanent,
            Some(_) => DeleteKeys::Trash,
        };
        let shared = PromptKeyState {
            keymap: Arc::clone(&self.keymap),
            git_keys: Arc::clone(&self.git_keys),
            repos_keys: Arc::clone(&self.repos_keys),
            space_keys: Arc::clone(&self.space_keys),
            mail_keys: Arc::clone(&self.mail_keys),
            job_running,
            config_error,
            delete_dialog,
            open_file_dialog,
            quit_dialog,
            start_over_dialog,
            volume_menu,
            mail_box,
            header_menu,
            context_menu,
            favourite_menu,
            context_submenu,
            confirm_again,
            hermes_dialog,
            activity_page,
            saved_query_edit,
            activity_open,
            read_errors_open,
            tags_menu,
            appearance_page,
            path_editing,
            command_line,
            search,
            trash,
            hit_list,
            quick_open,
            command_palette,
            key_bindings,
            key_bindings_recording,
            filing_card,
            theme_fetch,
            about,
            ocr_models,
            ai_model,
            model_details_keys,
            grant_dialog,
            trial_dialog,
            connect_dialog,
            compare_dialog,
            settings,
            monitor,
            monitor_filter,
            monitor_dialog,
            monitor_menu,
            monitor_drive_focused,
            monitor_bar_focused,
            viewer,
            viewer_markdown,
            notes,
            notes_keys,
            filing,
            filing_keys,
            git,
            repos,
            repos_text,
            repos_menu,
            mail,
            mail_confirm,
            mail_move,
            mail_menu,
            mail_compose,
            mail_draft_ask,
            mail_suggestions,
            space,
            space_filter,
            space_menu,
            space_confirm,
            git_context,
            // A conflict is asked while no prompt is open — the prompt is
            // gone by then, the transfer is what is running. Without this
            // the dialog's keys would fall through to the panels.
            conflict_open: self.ops.conflict_is_open(),
            transfer_dialog,
            transfer_progress,
            queue_mask: self.ops.queue_mask.is_some(),
            permissions_dialog,
            batch_rename_dialog,
            ..PromptKeyState::default()
        };
        match &self.ops.prompt {
            None => shared,
            Some(prompt) => PromptKeyState {
                open: true,
                busy: prompt.busy(),
                typed: prompt.name().into(),
                ..shared
            },
        }
    }
}

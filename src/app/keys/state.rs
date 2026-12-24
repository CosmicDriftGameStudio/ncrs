use crate::app::*;

impl App {
    /// Writes the current routing state into the cell the keyboard reads.
    ///
    /// A no-op before the first `subscription()` call, which is the only time
    /// there is no cell — the subscription creates it.
    pub(in crate::app) fn publish_key_state(&mut self) {
        let state = self.prompt_key_state();
        self.publish_input_state(&state, &mut self.input.lock());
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

    fn publish_input_state(&self, state: &PromptKeyState, input: &mut InputState) {
        let top = state.top_modal();
        let on_top = |modal: Modal| top == Some(modal);
        input.line_drag = self.line_drag_given_up();
        input.path_editing = state.path_editing;
        input.command_line = state.command_line;
        // An overlay answers Escape itself, and a page hides the search.
        input.search = state
            .search
            .filter(|_| state.page.is_none() && !self.overlay_is_open());
        input.trash_open = state.trash;
        input.job_running = state.job_running;
        input.quick_open = on_top(Modal::QuickOpen);
        input.command_palette = on_top(Modal::CommandPalette);
        input.key_bindings = on_top(Modal::KeyBindings) && !state.key_bindings_recording;
        input.theme_fetch = on_top(Modal::ThemeFetch);
        input.transfer_dialog = on_top(Modal::TransferDialog);
        input.permissions_dialog = on_top(Modal::Permissions);
        input.batch_rename_dialog = on_top(Modal::BatchRename);
        input.prompt = on_top(Modal::Prompt) && !state.busy;
        input.connect_dialog = on_top(Modal::Connect);
        input.hermes_dialog = if on_top(Modal::HermesDialog) {
            state.hermes_dialog
        } else {
            HermesDialogKeys::Closed
        };
        input.page = state.page;
        input.page_covered = self.blocking_overlay_is_open() || state.header_menu;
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
        let state = self.open_key_state();
        let mut input = InputState::default();
        self.publish_input_state(&state, &mut input);
        PromptKeyState {
            escape_answered: input.answers_an_ignored_escape(),
            ..state
        }
    }

    /// What is open and has the keys.
    fn open_key_state(&self) -> PromptKeyState {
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
        let path_editing =
            self.panels.path_field.is_some() || self.panels.renaming_side().is_some();
        let command_line = self.command_line.is_focused();
        let search = self.search_has_keys().then(|| self.search.key_mode());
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
            comparison: self.compare.run.is_some(),
            page: self.key_page(),
            // A conflict is asked while no prompt is open — the prompt is
            // gone by then, the transfer is what is running. Without this
            // the dialog's keys would fall through to the panels.
            conflict_open: self.ops.conflict.is_some(),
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

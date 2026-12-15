use crate::app::*;
use crate::messages::MenuMessage;
use ncrs_ui_kit::kit::{scrim, scrim_anchored};
use ncrs_ui_kit::popup_menu::{popup_layer, RightPress};

/// The box of the board is a card of this width, not the width of the window.
const MAIL_BOX_WIDTH: f32 = 580.0;

/// Over a mailbox the drive menu stands in the bottom right corner, above the key and status bars.
const MAIL_DRIVE_MENU_INSET_RIGHT: f32 = 16.0;
const MAIL_DRIVE_MENU_INSET_BOTTOM: f32 = 82.0;

impl App {
    /// The layer of `modal` over the window, if it has something to show.
    pub(in crate::app) fn modal_layer(&self, modal: Modal) -> Option<Element<'_, Message>> {
        let (window, lang, palette) = (self.window_size, self.lang, &self.palette);
        let focus = self.dialog_focus;
        let layer = match modal {
            Modal::HeaderMenu => ncrs_files::header_menu_view(
                self.panels.header_menu.as_ref()?,
                self.column_settings(),
                lang,
                palette,
            )
            .map(Message::Panel),
            Modal::FavouriteMenu => self.favourite_menu_view()?,
            Modal::ContextMenu => {
                let menu = self.panels.context_menu.as_ref()?;
                // A left press anywhere beside the menu closes it, the path
                // field and the column titles included: those take their own
                // clicks and would never report one. A right press passes
                // through, so another row's menu replaces this one.
                // A Ctrl+click on a Mac is a right click and passes through too.
                let on_dismiss = (!ncrs_files::ctx::is_context_click(self.modifiers))
                    .then_some(Message::Files(MenuMessage::ContextMenuClose));
                popup_layer(
                    context_menu_view::view(
                        menu,
                        lang,
                        &context_menu_view::EntryKeys {
                            context: &|action| self.keymap.shortcut_label(&action.message()),
                            hermes: &|action| self.keymap.shortcut_label(&action.message()),
                        },
                        palette,
                    )
                    .map(Message::from),
                    on_dismiss,
                    RightPress::PassThrough,
                )
            }
            Modal::VolumeMenu => {
                let menu = self.panels.volume_menu.as_ref()?;
                let card = volumes_view::view(
                    menu.side,
                    volumes_view::MenuRows {
                        volumes: &menu.volumes,
                        favourites: &menu.favourites,
                        mailboxes: &menu.mailboxes,
                        servers: &menu.servers,
                        trash: menu.trash,
                        home: &self.home,
                    },
                    menu.selected,
                    window,
                    lang,
                    palette,
                    volumes_view::MenuMessages {
                        on_click: Box::new(|index| {
                            Message::Panel(PanelMessage::VolumeMenuClick(index))
                        }),
                        on_close: Message::Panel(PanelMessage::VolumeMenuClose),
                    },
                );
                if self.mail_owns_side(menu.side) {
                    scrim_anchored(
                        card,
                        iced::alignment::Horizontal::Right,
                        iced::alignment::Vertical::Bottom,
                        iced::Padding::ZERO
                            .right(MAIL_DRIVE_MENU_INSET_RIGHT)
                            .bottom(MAIL_DRIVE_MENU_INSET_BOTTOM),
                    )
                } else {
                    scrim(card)
                }
            }
            Modal::MailBox => {
                let open = self.panels.mail_box()?;
                let send_key = self.keymap.shortcut_label(&Message::SendByMail);
                scrim(
                    iced::widget::container(
                        ncrs_files::mail_box_view(
                            open,
                            send_key,
                            self.wall_clock.now(),
                            lang,
                            palette,
                        )
                        .map(Message::MailBox),
                    )
                    .width(iced::Length::Fixed(MAIL_BOX_WIDTH))
                    .into(),
                )
            }
            Modal::Delete => {
                let deletion = self.ops.delete_dialog.as_ref()?;
                scrim(
                    delete_dialog_view::view(
                        &ncrs_ops::delete_subject(lang, deletion),
                        deletion.permanent,
                        focus,
                        window,
                        lang,
                        palette,
                    )
                    .map(Message::from),
                )
            }
            Modal::Quit => {
                scrim(ncrs_ops::quit_dialog::view(focus, window, lang, palette).map(Message::from))
            }
            Modal::OpenFile => {
                let name = self
                    .ops
                    .open_file_dialog
                    .as_ref()?
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let folder = self
                    .ops
                    .open_file_dialog
                    .as_deref()
                    .and_then(|path| path.parent())
                    .map(|dir| ncrs_ui_kit::format::home_relative(dir, &self.home))
                    .unwrap_or_default();
                scrim(
                    ncrs_ops::open_file::view(&name, &folder, focus, window, lang, palette)
                        .map(Message::from),
                )
            }
            Modal::BatchRename => scrim(
                ncrs_ops::batch_rename::view::view(
                    self.ops.batch_rename.as_ref()?,
                    window,
                    lang,
                    palette,
                )
                .map(Message::from),
            ),
            Modal::Permissions => scrim(
                ncrs_ops::permissions::view::view(
                    self.ops.permissions_dialog.as_ref()?,
                    focus,
                    window,
                    lang,
                    palette,
                )
                .map(Message::from),
            ),
            Modal::About => scrim(
                about_ui::view(
                    self.about.as_ref()?,
                    self.app_version,
                    focus,
                    window,
                    lang,
                    palette,
                )
                .map(Message::About),
            ),
            Modal::OcrModels => scrim(
                ocr_models_ui::view(
                    self.settings.ocr_models.as_ref()?,
                    focus,
                    window,
                    lang,
                    palette,
                )
                .map(Message::OcrModels),
            ),
            Modal::AiModel => scrim(
                ai_model_ui::view(
                    self.settings.ai_model.as_ref()?,
                    focus,
                    window,
                    lang,
                    palette,
                )
                .map(Message::AiModel),
            ),
            Modal::HermesDialog => scrim(
                ncrs_hermes_ui::dialogs(&self.hermes, &self.hermes_view_ctx())
                    .pop()?
                    .map(Message::from),
            ),
            Modal::ConfirmAgain => scrim(
                ncrs_hermes_ui::confirm_again_dialog(&self.hermes, &self.hermes_view_ctx())?
                    .map(Message::from),
            ),
            Modal::StartOver => scrim(
                hermes_overview_ui::start_over_dialog(
                    self.hermes
                        .filing
                        .as_ref()
                        .is_some_and(crate::filing::FilingModule::index_is_plain),
                    focus,
                    window,
                    lang,
                    palette,
                )
                .map(Message::from),
            ),
            Modal::Compare => scrim(
                ncrs_compare::view::dialog(&self.compare, window, lang, palette)?
                    .map(Message::from),
            ),
            Modal::Connect => scrim(
                remote_ui::view(self.remote_ui.dialog.as_ref()?, window, lang, palette)
                    .map(Message::from),
            ),
            Modal::Grant => scrim(grant_ui::view(focus, window, lang, palette)),
            Modal::TrialEnded => scrim(self.trial_ended_dialog()?),
            Modal::Conflict => scrim(
                conflict::view(
                    &self.ops,
                    lang,
                    palette,
                    focus,
                    window,
                    &self.transfer_keys(),
                    &self.home,
                )
                .map(Message::from),
            ),
            Modal::TransferDialog => scrim(
                transfer_ui::confirm(
                    self.ops.transfer_dialog.as_ref()?,
                    window,
                    &self.transfer_keys(),
                    lang,
                    palette,
                )
                .map(Message::from),
            ),
            Modal::Progress => scrim(
                transfer_ui::progress(
                    &self.ops.progress_mask()?,
                    focus,
                    window,
                    &self.transfer_keys(),
                    lang,
                    palette,
                )
                .map(Message::from),
            ),
            Modal::Queue => scrim(self.queue_mask_view()?),
            Modal::QuickOpen => scrim(
                quick_open_ui::view(self.quick_open.as_ref()?, window, lang, palette)
                    .map(Message::QuickOpen),
            ),
            Modal::KeyBindings => scrim(
                key_bindings_ui::view(self.settings.key_bindings.as_ref()?, window, lang, palette)
                    .map(Message::KeyBindings),
            ),
            Modal::CommandPalette => scrim(
                command_palette_ui::view(self.command_palette.as_ref()?, window, lang, palette)
                    .map(Message::CommandPalette),
            ),
            Modal::ThemeFetch => scrim(
                theme_fetch_ui::view(self.settings.theme_fetch.as_ref()?, window, lang, palette)
                    .map(Message::ThemeFetch),
            ),
            // The prompt takes every keystroke; the scrim swallows clicks
            // meant for the panels underneath.
            Modal::Prompt => {
                let prompt = self.ops.prompt.as_ref()?;
                let folder = ncrs_ui_kit::format::home_relative(prompt.parent(), &self.home);
                scrim(dialog::view(
                    prompt,
                    window,
                    lang,
                    palette,
                    &folder,
                    PromptMessages {
                        on_input: Box::new(|text| Message::Ops(OpsMessage::PromptInput(text))),
                        on_submit: Message::Ops(OpsMessage::PromptSubmit),
                        on_cancel: Message::Ops(OpsMessage::PromptCancel),
                        on_toggle_keep_folders: Message::Ops(OpsMessage::PromptToggleKeepFolders),
                        on_format: Box::new(|format| {
                            Message::Ops(OpsMessage::PromptFormat(format))
                        }),
                    },
                )?)
            }
        };
        Some(layer)
    }

    /// The menu or dialog of the page that is up, below every overlay of the
    /// modal stack.
    pub(in crate::app) fn page_dialog_layer(&self) -> Option<Element<'_, Message>> {
        if self.mail_sides() {
            let state = self.mail.as_ref()?;
            let ctx = self.mail_view_ctx(&self.hermes.filing_config.mail_sources);
            if let Some(over) = ncrs_mail_view::overlay(state, ctx) {
                return Some(over.map(Message::Mail));
            }
        }
        if let Some(menu) = ncrs_monitor::menu_view(&self.monitor, self.monitor_view_ctx()) {
            return Some(menu.map(Message::Monitor));
        }
        if let Some(dialog) = ncrs_monitor::dialog_view(&self.monitor, self.monitor_view_ctx()) {
            return Some(scrim(dialog.map(Message::Monitor)));
        }
        if let Some(dialog) = self
            .settings
            .page
            .as_ref()
            .filter(|_| self.settings_shown())
            .and_then(|state| {
                ncrs_settings::dialogs::open_dialog(&self.settings_view(state), self.window_size)
            })
        {
            return Some(scrim(dialog.map(Message::Settings)));
        }
        // The last one is on top: a rule over the proposals, a target over a source.
        let dialog = ncrs_hermes_ui::dialogs(&self.hermes, &self.hermes_view_ctx()).pop()?;
        Some(scrim(dialog.map(Message::from)))
    }
}

impl App {
    /// The list of the running and the waiting jobs.
    fn queue_mask_view(&self) -> Option<Element<'_, Message>> {
        let job = self.jobs.running().and_then(|_| self.job_status());
        let counted = job.as_ref().map(|shown| {
            fill_template(
                self.lang.text(Msg::JobProgress),
                &[
                    ("{done}", &shown.done.to_string()),
                    ("{total}", &shown.total.to_string()),
                ],
            )
        });
        let running = job.as_ref().map(|shown| ncrs_ops::queue::view::Running {
            // The label of a permissions change carries its counter.
            label: shown.label.split('{').next().unwrap_or_default().trim(),
            fraction: shown.fraction.unwrap_or(if shown.total == 0 {
                0.0
            } else {
                shown.done as f32 / shown.total as f32
            }),
            detail: shown
                .detail
                .as_deref()
                .or(counted.as_deref())
                .unwrap_or_default(),
        });
        ncrs_ops::queue::view::view(
            &self.ops,
            running,
            self.window_size,
            &self.home,
            self.lang,
            &self.palette,
        )
        .map(|mask| mask.map(Message::from))
    }

    /// The keys of the copy, conflict and progress masks as they are bound.
    fn transfer_keys(&self) -> ncrs_ops::keys::TransferKeys {
        let keymap = Arc::clone(&self.keymap);
        let label = |message| self.keymap.shortcut_label(&message);
        ncrs_ops::keys::TransferKeys {
            toggle_lists: label(Message::Ops(OpsMessage::ToggleLists)),
            next_policy: label(Message::Ops(OpsMessage::TransferDialog(
                TransferDialogMessage::NextPolicy,
            ))),
            abort: label(Message::Ops(OpsMessage::AbortJob)),
            claim: Rc::new(move |key, physical_key, modifiers| {
                transfer_key_for_press(&keymap, key, physical_key, modifiers)
            }),
        }
    }
}

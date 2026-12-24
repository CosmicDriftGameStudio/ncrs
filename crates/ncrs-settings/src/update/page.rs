use iced::Task;
use ncrs_config::config::{self, AiProviderChoice, Config, FilingWriteError};
use ncrs_config::SettingsFeature;
use ncrs_fs::runs_in_app_sandbox;
use ncrs_i18n::{fill_template, Msg};
use ncrs_ui_kit::focus::release_focus;
use ncrs_ui_kit::font;
use ncrs_ui_kit::page::question::Answer;

use super::{accounts, documents, keys, models, notes, on_open, own_server, theme};
use crate::action::Action;
use crate::ai_model::InstallOutcome;
use crate::ctx::Ctx;
use crate::focus::{Area, Focus, FocusKey};
use crate::message::{
    ColumnsEdit, KeyBindingsMessage, Message, OcrModelsMessage, SettingChange, SettingsMessage,
    ThemeFetchMessage,
};
use crate::question::Asking;
use crate::settings::TypeRuleEdit;
use crate::settings::{columns, SettingsState};
use crate::state::Settings;
use crate::theme_file::{
    copy_picked_theme_file, theme_file_entry, IncludeNotCopied, IncludeProblem,
};
use crate::write::{change_failure, write_failure, write_setting};

pub fn update(
    settings: &mut Settings,
    message: SettingsMessage,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) -> Task<Message> {
    match message {
        SettingsMessage::Split(bar) => {
            if let Some(state) = settings.page.as_mut() {
                let pane = crate::panes::nav_pane(ctx.window_width, ctx.nav_width);
                if let Some(resized) = state.split.update(bar, |_| pane) {
                    actions.push(Action::PaneResized(resized));
                }
            }
        }
        SettingsMessage::Toggle if settings.page.is_some() => {
            return leave_page(settings, ctx, close_settings);
        }
        SettingsMessage::Toggle => return open_settings(settings, ctx),
        SettingsMessage::SystemLoaded {
            terminals,
            fonts,
            integration,
        } => {
            if let Some(state) = settings.page.as_mut() {
                state.terminals = terminals;
                state.installed_fonts = fonts;
                state.integration = integration;
            }
        }
        SettingsMessage::DrivesLoaded(drives) => {
            return in_settings(settings, ctx, |state| {
                let current = state.config().map(|config| config.space.clone())?;
                let next = super::documents::with_drives_remembered(&current, &drives);
                state.space_drives = drives;
                (next != current).then_some(SettingChange::Space(next))
            });
        }
        SettingsMessage::Integrate { switch, on } => {
            let label = ctx.lang.text(Msg::SettingsExplorerMenuEntry).to_owned();
            let memory_dir = ctx
                .config_path
                .and_then(|path| path.parent())
                .map(std::path::Path::to_path_buf);
            return Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || {
                        let context = ncrs_handoff::integration::Context {
                            memory_dir: memory_dir.as_deref(),
                            menu_label: &label,
                        };
                        ncrs_handoff::integration::apply(switch, on, &context)
                    })
                    .await
                },
                |joined| {
                    let result = joined.unwrap_or_else(|join| Err(join.to_string()));
                    Message::Settings(SettingsMessage::Integrated(result))
                },
            );
        }
        SettingsMessage::Integrated(result) => match result {
            Ok(now) => {
                on_open(&mut settings.page, |state| state.integration = now);
            }
            Err(reason) => actions.push(Action::ShowNotice(fill_template(
                ctx.lang.text(Msg::SettingsIntegrationFailed),
                &[("{reason}", &reason)],
            ))),
        },
        SettingsMessage::ToggleFileListTags => {
            let switched = ncrs_config::file_list_tags::FileListTags {
                show: !ctx.file_list_tags.show,
                ..ctx.file_list_tags.clone()
            };
            return write_setting(settings, SettingChange::FileListTags(switched), ctx);
        }
        SettingsMessage::ChooseFileListTags => {
            return show_setting(settings, ctx, SettingsFeature::Tags, None);
        }
        SettingsMessage::Close
            if settings
                .page
                .as_ref()
                .is_some_and(|state| state.dialog_is_open()) =>
        {
            on_open(&mut settings.page, SettingsState::close_dialog)
        }
        SettingsMessage::Close => return leave_page(settings, ctx, close_settings),
        SettingsMessage::Select(feature)
            if settings
                .page
                .as_ref()
                .is_some_and(|state| state.feature != feature) =>
        {
            let reading = page_data(feature, ctx);
            let left = leave_page(settings, ctx, |held| {
                in_page(held, |state| {
                    state.feature = feature;
                    state.marked_row = None;
                    state.focus = Focus::default();
                })
            });
            return Task::batch([left, reading]);
        }
        SettingsMessage::Select(_) => {
            return in_page(settings, |state| {
                state.marked_row = None;
                state.focus = Focus::default();
            })
        }
        SettingsMessage::SetFocus(focus) => {
            return in_page(settings, |state| {
                state.focus = focus;
                super::documents::track_space_selection(state, ctx.home);
            })
        }
        SettingsMessage::FocusThen(row, then) => {
            on_open(&mut settings.page, |state| {
                if state.focus.area != Area::Rows || state.focus.row != row {
                    state.focus = Focus::in_rows(row);
                    super::documents::track_space_selection(state, ctx.home);
                }
            });
            if let Some(inner) = then {
                return update(settings, *inner, ctx, actions);
            }
        }
        // Without a question it needs the rows of the page; the app turns it into a step.
        SettingsMessage::FocusKey(key) => {
            let page = settings.page.as_mut();
            let question = page.and_then(|state| state.question.as_mut());
            if let (Some(open), FocusKey::Page(page_key)) = (question, key) {
                match open.buttons.key(page_key) {
                    Answer::Yes => return answered(settings, true, ctx, actions),
                    Answer::No => return answered(settings, false, ctx, actions),
                    Answer::Open => {}
                }
            }
        }
        SettingsMessage::Answer(yes) => return answered(settings, yes, ctx, actions),
        SettingsMessage::SearchChanged(query) => {
            return in_page(settings, |state| {
                state.query = query;
                state.marked_row = None;
                state.focus = Focus::SEARCH;
            })
        }
        SettingsMessage::SearchDone => {
            on_open(&mut settings.page, |state| state.focus = Focus::default());
            return release_focus();
        }
        SettingsMessage::ClearSearch => {
            return in_page(settings, |state| {
                state.query.clear();
                state.marked_row = None;
                state.focus = Focus::default();
            })
        }
        SettingsMessage::Edit { field, text } => {
            return in_page(settings, |state| {
                state.edit(field, text);
            })
        }
        SettingsMessage::Submit(field) => {
            return in_settings(settings, ctx, |state| state.submit(field))
        }
        SettingsMessage::TypeRule(TypeRuleEdit::Pick(row)) => {
            let apps_only = settings.page.as_ref().is_some_and(|state| state.sandboxed);
            actions.push(Action::PickRuleProgram { row, apps_only });
        }
        SettingsMessage::TypeRule(edit) => {
            return in_settings(settings, ctx, |state| state.edit_type_rule(edit));
        }
        SettingsMessage::ChooseProvider(provider) => {
            return in_settings(settings, ctx, |state| state.choose_provider(provider));
        }
        SettingsMessage::ChooseTerminal(choice) => {
            return in_settings(settings, ctx, |state| state.choose_terminal(choice));
        }
        SettingsMessage::PickProgram(kind) => {
            let apps_only = settings.page.as_ref().is_some_and(|state| state.sandboxed);
            actions.push(Action::PickProgram { kind, apps_only });
        }
        SettingsMessage::ProgramPicked {
            kind,
            path: Some(path),
        } => return in_settings(settings, ctx, |state| state.picked_program(kind, &path)),
        SettingsMessage::PickThemeFile => actions.push(Action::PickThemeFile),
        SettingsMessage::ThemeFilePicked(Some(path)) => {
            return theme_file_picked(settings, &path, ctx, actions);
        }
        SettingsMessage::ProgramPicked { path: None, .. }
        | SettingsMessage::ThemeFilePicked(None) => {}
        SettingsMessage::OpenThemeFetch => {
            return theme::update(settings, ThemeFetchMessage::Open, ctx, actions);
        }
        SettingsMessage::OpenKeyBindings => {
            return keys::update(settings, KeyBindingsMessage::Open, ctx, actions);
        }
        SettingsMessage::OpenOcrModels => {
            return models::update_ocr(settings, OcrModelsMessage::Open, ctx, actions);
        }
        SettingsMessage::ReadTextless => actions.push(Action::ReadTextlessOnRequest),
        SettingsMessage::AskWhyDiskFull => actions.push(Action::AskWhyDiskFull),
        SettingsMessage::OpenIndexSetup => actions.push(Action::OpenIndexSetup),
        SettingsMessage::OpenConfigFile => actions.push(Action::OpenConfigFile),
        SettingsMessage::ReloadConfig => actions.push(Action::ReloadConfig),
        SettingsMessage::OpenServerAdd => actions.push(Action::OpenServerAdd),
        SettingsMessage::OpenServer(url) => actions.push(Action::OpenServer(url)),
        SettingsMessage::Protection(position) => actions.push(Action::Protection(position)),
        forwarded @ (SettingsMessage::AddFolder(_)
        | SettingsMessage::SpaceListKey(_)
        | SettingsMessage::SelectSpaceFolder { .. }
        | SettingsMessage::RemoveSelectedSpaceFolder(_)
        | SettingsMessage::FolderPicked { .. }
        | SettingsMessage::FolderGranted { .. }
        | SettingsMessage::RemoveFolder(_)
        | SettingsMessage::ScanRepos
        | SettingsMessage::AddOwnDetail(_)
        | SettingsMessage::TogglePause
        | SettingsMessage::ToggleIndexMore
        | SettingsMessage::FactsLoaded(_)
        | SettingsMessage::MailFactsLoaded(_)
        | SettingsMessage::OpenAiModel
        | SettingsMessage::AskRemoveModel(_)
        | SettingsMessage::ModelRemoved { .. }) => {
            return documents::update(settings, forwarded, ctx, actions);
        }
        own @ (SettingsMessage::AiKey(_)
        | SettingsMessage::TestAiServer
        | SettingsMessage::AiChecked { .. }
        | SettingsMessage::ConfirmAiConsent(_)
        | SettingsMessage::WithdrawAiConsent(_)
        | SettingsMessage::WithdrawAllAiConsent
        | SettingsMessage::SetConsentDetails { .. }
        | SettingsMessage::SaveServer
        | SettingsMessage::AiKeyStored(_)
        | SettingsMessage::UsagePeriod(_)
        | SettingsMessage::UsageSelectDay(_)
        | SettingsMessage::UsageToggleDayTable
        | SettingsMessage::UsageToggleSort
        | SettingsMessage::UsageLoaded(..)) => return own_server::update(settings, own, ctx),
        SettingsMessage::Change(change) => return write_setting(settings, change, ctx),
        SettingsMessage::Accounts(accounts_message) => {
            return accounts::update(settings, accounts_message, ctx, actions);
        }
        SettingsMessage::Columns(edit) => return columns_edit(settings, edit, ctx),
        SettingsMessage::Notes(edit) => return notes::update(settings, edit, ctx, actions),
        SettingsMessage::Look(edit) => {
            return in_settings(settings, ctx, |state| state.look_edit(edit))
        }
        SettingsMessage::Store(button) => actions.push(Action::Store(button)),
        SettingsMessage::Favourites(edit) => actions.push(Action::EditFavourites(edit)),
        SettingsMessage::Written { change, result } => {
            return written(settings, change, result, ctx, actions);
        }
    }
    Task::none()
}

/// Closes the open question; a yes does what it asked about.
fn answered(
    settings: &mut Settings,
    yes: bool,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) -> Task<Message> {
    let question = settings
        .page
        .as_mut()
        .and_then(|state| state.question.take());
    match question.filter(|_| yes).map(|open| open.asking) {
        None => Task::none(),
        Some(Asking::RemoveModel { kind, .. }) => documents::remove_model(kind, ctx),
        Some(Asking::RemoveAccount(id)) => accounts::remove(settings, &id, ctx),
        Some(Asking::LeaveFolders(leave)) => accounts::leave_folders(settings, leave, ctx, actions),
        Some(Asking::ResetColors) => in_settings(settings, ctx, |state| Some(state.reset_colors())),
    }
}

fn columns_edit(settings: &mut Settings, edit: ColumnsEdit, ctx: &Ctx<'_>) -> Task<Message> {
    in_settings(settings, ctx, |state| {
        if let ColumnsEdit::Side(side) = edit {
            state.columns_side = side;
            return None;
        }
        let current = state.panel_columns();
        let changed = columns::edited(&current, state.edited_columns_side(), edit);
        (changed != current).then_some(SettingChange::Columns(changed))
    })
}

/// Writes the values typed on the page without Enter, one after the
/// other, and runs `then`. A wrong value keeps the page as it is: it shows
/// at its row and `then` does not run.
fn leave_page(
    settings: &mut Settings,
    ctx: &Ctx<'_>,
    then: impl FnOnce(&mut Settings) -> Task<Message>,
) -> Task<Message> {
    let Some(changes) = settings.page.as_mut().and_then(SettingsState::leave) else {
        return Task::none();
    };
    let writes = changes
        .into_iter()
        .map(|change| write_setting(settings, change, ctx))
        .reduce(Task::chain)
        .unwrap_or_else(Task::none);
    Task::batch([then(settings), writes])
}

/// Runs `edit` on the open tab.
pub(in crate::update) fn in_page(
    settings: &mut Settings,
    edit: impl FnOnce(&mut SettingsState),
) -> Task<Message> {
    on_open(&mut settings.page, edit);
    Task::none()
}

/// Runs `edit` on the open tab and writes the change it asks for.
pub(in crate::update) fn in_settings(
    settings: &mut Settings,
    ctx: &Ctx<'_>,
    edit: impl FnOnce(&mut SettingsState) -> Option<SettingChange>,
) -> Task<Message> {
    match settings.page.as_mut().and_then(edit) {
        Some(change) => write_setting(settings, change, ctx),
        None => Task::none(),
    }
}

fn theme_file_picked(
    settings: &mut Settings,
    path: &std::path::Path,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) -> Task<Message> {
    if let (true, Some(config_path)) = (ctx.sandbox_active, ctx.config_path) {
        return match copy_picked_theme_file(config_path, path) {
            Ok(copy) => {
                let written =
                    write_setting(settings, SettingChange::VscodeTheme(Some(copy.entry)), ctx);
                if let Some(problem) = copy.include_not_copied {
                    actions.push(Action::ShowNotice(include_not_copied_text(&problem, ctx)));
                }
                written
            }
            Err(error) => {
                settings.failure = Some(write_failure(&error, ctx));
                Task::none()
            }
        };
    }
    match theme_file_entry(ctx.config_path, path) {
        Some(file) => write_setting(settings, SettingChange::VscodeTheme(Some(file)), ctx),
        None => {
            settings.failure = Some(ctx.lang.text(Msg::SettingsProblemPathNotText).to_owned());
            Task::none()
        }
    }
}

fn include_not_copied_text(problem: &IncludeNotCopied, ctx: &Ctx<'_>) -> String {
    let reason = match &problem.reason {
        IncludeProblem::OutsideFolder => ctx
            .lang
            .text(Msg::SettingsThemeIncludeOutsideFolder)
            .to_owned(),
        IncludeProblem::Unreadable(reason) => reason.clone(),
    };
    fill_template(
        ctx.lang.text(Msg::SettingsThemeIncludeNotCopied),
        &[("{include}", &problem.name), ("{reason}", &reason)],
    )
}

fn written(
    settings: &mut Settings,
    change: SettingChange,
    result: Result<Box<Config>, FilingWriteError>,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) -> Task<Message> {
    match result {
        Ok(config) => {
            if !change.is_view_state() {
                settings.failure = None;
            }
            let mut keeping = Task::none();
            if let (SettingChange::MailAccounts(kept), Some(state)) =
                (&change, settings.page.as_ref())
            {
                if let Err(error) =
                    accounts::forget_removed(&crate::accounts::saved_accounts(state), kept, ctx)
                {
                    settings.failure = Some(crate::accounts::error_text(&error, "", ctx.lang));
                }
            }
            if let Some(state) = settings.page.as_mut() {
                state.written(&change, &config);
                if let SettingChange::AiProvider(AiProviderChoice::Http { endpoint, .. }) = &change
                {
                    if let Some(key) = state.ai_key.take() {
                        keeping = own_server::keep_key(endpoint.clone(), key, state.sandboxed, ctx);
                    }
                }
            }
            actions.push(Action::Apply { change, config });
            return keeping;
        }
        Err(error) => {
            if matches!(change, SettingChange::HermesSwitch(true)) {
                if let Some(card) = settings.ai_model.as_mut() {
                    card.set_outcome(InstallOutcome::StillOff);
                }
                actions.push(Action::HermesNotTurnedOn(write_failure(&error, ctx)));
                if settings.page.is_none() {
                    return Task::none();
                }
            }
            let failure = change_failure(&error, &change, ctx);
            let at_its_row = match settings.page.as_mut() {
                Some(state) => state.refused(&change, failure.clone()),
                None => false,
            };
            if !at_its_row {
                if settings.page.is_some() {
                    settings.failure = Some(failure);
                } else {
                    actions.push(Action::ShowNotice(failure));
                }
            }
        }
    }
    Task::none()
}

pub fn open_settings(settings: &mut Settings, ctx: &Ctx<'_>) -> Task<Message> {
    if ctx.dialog_open {
        return Task::none();
    }
    settings.failure = None;
    settings.page = Some(fresh_settings_state(ctx));
    Task::batch([
        release_focus(),
        load_system_lists(),
        load_drives(ctx.home.to_path_buf()),
    ])
}

/// Asks the drives for their size off the UI thread: a share that went away makes it slow.
fn load_drives(home: std::path::PathBuf) -> Task<Message> {
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || {
                ncrs_space::drives(&home)
                    .into_iter()
                    .map(|drive| {
                        let space = drive.space();
                        crate::message::DriveRow {
                            total: space.map_or(0, |measured| measured.total),
                            used: space.map_or(0, |measured| measured.total - measured.available),
                            is_home: drive.is_home_drive,
                            name: drive.name,
                        }
                    })
                    .collect()
            })
            .await
        },
        |joined| Message::Settings(SettingsMessage::DrivesLoaded(joined.unwrap_or_default())),
    )
}

/// Reads the terminals and fonts of this machine off the UI thread: finding
/// them asks the system and parses font files.
fn load_system_lists() -> Task<Message> {
    Task::perform(
        async move {
            tokio::task::spawn_blocking(|| {
                (
                    ncrs_fs::detect_terminals(),
                    font::installed_monospace(),
                    ncrs_handoff::integration::read(),
                )
            })
            .await
        },
        |joined| {
            let (terminals, fonts, integration) = joined.unwrap_or_default();
            Message::Settings(SettingsMessage::SystemLoaded {
                terminals,
                fonts,
                integration,
            })
        },
    )
}

/// The settings state as the tab starts, without the terminals and fonts of
/// this machine, which [`open_settings`] loads afterwards.
pub fn fresh_settings_state(ctx: &Ctx<'_>) -> SettingsState {
    let ocr_models_present = models::ocr_models_present(ctx.ocr_models_dir.as_deref());
    // Read again rather than kept from the start: the tab shows the values
    // as the file spells them, and the file may have changed since.
    let file = match ctx.config_path {
        Some(path) => config::load(path).map(Box::new),
        None => Ok(Box::default()),
    };
    let mut state = SettingsState::new(ocr_models_present, file, runs_in_app_sandbox());
    state.system_font = font::system_font();
    state.ai_model_present = ctx
        .ai_models_dir
        .as_deref()
        .is_some_and(crate::ai_model::model_is_installed);
    state
}

pub fn close_settings(settings: &mut Settings) -> Task<Message> {
    if settings.page.take().is_some() {
        settings.failure = None;
        release_focus()
    } else {
        Task::none()
    }
}

/// Opens the settings tab, unless something blocks it, on `feature`, with
/// `row` in view.
pub fn show_setting(
    settings: &mut Settings,
    ctx: &Ctx<'_>,
    feature: SettingsFeature,
    row: Option<String>,
) -> Task<Message> {
    // The field exists only on the card of an account whose password the server rejected; for
    // any other account focusing it finds nothing.
    let repair = if feature == SettingsFeature::Servers {
        iced::widget::operation::focus(crate::accounts::view::REPAIR_FIELD_ID)
    } else {
        Task::none()
    };
    Task::batch([
        open_on(settings, ctx, feature, row),
        ncrs_ui_kit::nav_list::chosen_into_view(),
        repair,
    ])
}

fn open_on(
    settings: &mut Settings,
    ctx: &Ctx<'_>,
    feature: SettingsFeature,
    row: Option<String>,
) -> Task<Message> {
    let reading = page_data(feature, ctx);
    if settings.page.is_some() {
        let left = leave_page(settings, ctx, |held| {
            in_page(held, |state| state.show(feature, row))
        });
        return Task::batch([left, reading]);
    }
    let opened = open_settings(settings, ctx);
    on_open(&mut settings.page, |state| state.show(feature, row));
    Task::batch([opened, reading])
}

/// What a page reads when it is shown: the Usage page, its log.
fn page_data(feature: SettingsFeature, ctx: &Ctx<'_>) -> Task<Message> {
    match feature {
        SettingsFeature::Usage => own_server::load_usage(ctx),
        _ => Task::none(),
    }
}

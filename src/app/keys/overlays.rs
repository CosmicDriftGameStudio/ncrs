use crate::app::*;
use crate::messages::{MenuMessage, StoreMessage};
use ncrs_ops::QueueMessage;
use ncrs_ui_kit::page::keys::{KeyMode as PageKeyMode, PageKey};

/// Which keys the open delete dialog answers to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum DeleteKeys {
    #[default]
    Closed,
    /// Enter confirms.
    Trash,
    /// Enter cancels; only the permanent-delete key (Shift+F8) pressed again confirms.
    Permanent,
}

/// What Escape sends while one of the small button dialogs is on top: the
/// about card, the OCR models card, the AI model card, the folder grant dialog
/// or the question before the Hermes index is removed.
pub(in crate::app) fn card_close_message(prompt: &PromptKeyState) -> Option<Message> {
    match prompt.top_modal()? {
        Modal::StartOver => {
            ncrs_hermes_ui::keys::hermes_card_close_message(&hermes_key_facts(prompt))
                .map(Message::from)
        }
        Modal::About => Some(Message::About(AboutMessage::Close)),
        Modal::OcrModels => Some(Message::OcrModels(OcrModelsMessage::Close)),
        Modal::AiModel => Some(Message::AiModel(AiModelMessage::Close)),
        Modal::Grant => Some(Message::Grant(GrantMessage::Later)),
        Modal::TrialEnded => Some(Message::Store(StoreMessage::LockedLater)),
        _ => None,
    }
}

/// Right unfolds and Left folds the details of an installed model card.
pub(in crate::app) fn model_details_key(
    prompt: &PromptKeyState,
    key: &Key,
    key_modifiers: Modifiers,
) -> Option<Message> {
    if !prompt.model_details_keys || !key_modifiers.is_empty() {
        return None;
    }
    let open = match key.as_ref() {
        Key::Named(Named::ArrowRight) => true,
        Key::Named(Named::ArrowLeft) => false,
        _ => return None,
    };
    match prompt.top_modal()? {
        Modal::OcrModels => Some(Message::OcrModels(OcrModelsMessage::SetDetails(open))),
        Modal::AiModel => Some(Message::AiModel(AiModelMessage::SetDetails(open))),
        _ => None,
    }
}

/// What the keys of the Hermes pages read of the prompt state.
fn hermes_key_facts(prompt: &PromptKeyState) -> ncrs_hermes_ui::keys::KeyFacts {
    ncrs_hermes_ui::keys::KeyFacts {
        start_over_dialog: prompt.start_over_dialog,
    }
}

pub(in crate::app) fn card_dialog_key(
    close: Message,
    key: Key,
    key_modifiers: Modifiers,
) -> Option<Message> {
    match key.as_ref() {
        Key::Named(Named::Escape) => Some(close),
        _ => dialog_focus_key(key, key_modifiers),
    }
}

/// Decides who a key press belongs to: the open prompt, or the bindings.
///
/// A free function because the subscription that calls it outlives `&self`.
/// One place, so a binding cannot end up half-modal: with a prompt open, Enter
/// submits instead of opening a directory, and Backspace edits text instead of
/// walking to the parent.
/// Keys while no prompt is open: the conflict dialog first, then the running
/// job, then the bindings.
///
/// The order matters and is not arbitrary. A conflict is asked *while* a job
/// runs, so if the job branch came first, Escape would stop the copy instead of
/// answering the question the app is waiting on.
pub(in crate::app) fn conflict_key(
    prompt: &PromptKeyState,
    key: Key,
    key_modifiers: Modifiers,
    scope: KeyScope,
) -> Option<Message> {
    let bound = || ops_bound(&prompt.keymap, &key, key_modifiers, scope);
    ncrs_ops::keys::conflict_key(&key, key_modifiers, bound).map(overlay_message)
}

fn overlay_message(pressed: OverlayKey) -> Message {
    match pressed {
        OverlayKey::Ops(message) => Message::Ops(message),
        OverlayKey::Button(button) => dialog_message(button),
        OverlayKey::Quit => Message::Quit,
    }
}

/// What a press is bound to, as far as the copy, conflict and progress overlays
/// care. The keys of their own are panel keys: a search toggle on the same chord
/// must not take them while a search is open.
fn ops_bound(
    keymap: &Keymap,
    key: &Key,
    key_modifiers: Modifiers,
    scope: KeyScope,
) -> Option<OverlayKey> {
    [scope, KeyScope::Panel].into_iter().find_map(|asked| {
        match bound_message(keymap, key, key_modifiers, asked)? {
            Message::Quit => Some(OverlayKey::Quit),
            Message::Ops(
                message @ (OpsMessage::AbortJob
                | OpsMessage::ToggleLists
                | OpsMessage::TransferDialog(TransferDialogMessage::NextPolicy)),
            ) => Some(OverlayKey::Ops(message)),
            _ => None,
        }
    })
}

/// The copy dialog's own keys, resolved as the key routing does it, for the
/// target field to claim before it types their character.
pub fn transfer_key_for_press(
    keymap: &Keymap,
    key: Key,
    physical_key: keyboard::key::Physical,
    modifiers: Modifiers,
) -> Option<ncrs_ops::OpsMessage> {
    let bound_key = binding_key(key, physical_key, modifiers);
    match bound_message(keymap, &bound_key, modifiers, KeyScope::Panel)? {
        Message::Ops(
            message @ (OpsMessage::ToggleLists
            | OpsMessage::TransferDialog(TransferDialogMessage::NextPolicy)),
        ) => Some(message),
        _ => None,
    }
}

pub(in crate::app) fn transfer_overlay_key(
    prompt: &PromptKeyState,
    key: &Key,
    key_modifiers: Modifiers,
    scope: KeyScope,
) -> Option<Message> {
    let bound = || ops_bound(&prompt.keymap, key, key_modifiers, scope);
    ncrs_ops::keys::transfer_overlay_key(
        prompt.transfer_dialog,
        key,
        is_not_typed_by_text_field(key, key_modifiers),
        bound,
    )
    .map(overlay_message)
}

/// The keys of the list of waiting jobs. Of the bindings only quitting and the
/// key that opened it, which closes it again, reach past it.
pub(in crate::app) fn queue_mask_key(
    prompt: &PromptKeyState,
    key: &Key,
    key_modifiers: Modifiers,
    scope: KeyScope,
) -> Option<Message> {
    let queue = |message| Message::Ops(OpsMessage::Queue(message));
    ncrs_ops::keys::queue_key(key, key_modifiers)
        .map(queue)
        .or_else(
            || match bound_message(&prompt.keymap, key, key_modifiers, scope)? {
                Message::Quit => Some(Message::Quit),
                Message::Ops(OpsMessage::Queue(QueueMessage::Open)) => {
                    Some(queue(QueueMessage::Close))
                }
                _ => None,
            },
        )
}

/// The press is the one that opens the menu of a row.
fn opens_the_menu(bound: Option<&Message>) -> bool {
    bound == Some(&KeyAction::ContextMenu.message())
}

pub(in crate::app) fn context_menu_key(
    prompt: &PromptKeyState,
    key: &Key,
    key_modifiers: Modifiers,
) -> Option<Message> {
    let bound = bound_message(&prompt.keymap, key, key_modifiers, KeyScope::Panel);
    ncrs_files::keys::context_menu_key(
        prompt.context_submenu,
        key,
        key_modifiers,
        opens_the_menu(bound.as_ref()),
    )
    .map(Message::Files)
}

/// The keys of the dialogs of the folder comparison. Of the bindings only quitting reaches past
/// them.
pub(in crate::app) fn compare_dialog_key(
    prompt: &PromptKeyState,
    key: &Key,
    key_modifiers: Modifiers,
    scope: KeyScope,
) -> Option<Message> {
    ncrs_compare::dialog_key(key, key_modifiers)
        .map(Message::Compare)
        .or_else(|| {
            bound_message(&prompt.keymap, key, key_modifiers, scope)
                .filter(|message| *message == Message::Quit)
        })
}

/// The keys of the connect dialog: its fields take the typing and Enter, Tab
/// goes from one to the next, Escape closes it. Of the bindings only quitting
/// reaches past it.
pub(in crate::app) fn connect_dialog_key(
    prompt: &PromptKeyState,
    key: &Key,
    key_modifiers: Modifiers,
    scope: KeyScope,
) -> Option<Message> {
    match key.as_ref() {
        Key::Named(Named::Escape) => Some(Message::Remote(RemoteMessage::Cancel)),
        Key::Named(Named::Enter) => Some(Message::Remote(RemoteMessage::Submit)),
        Key::Named(Named::Tab) => Some(Message::Remote(RemoteMessage::FocusField {
            backwards: key_modifiers.shift(),
        })),
        _ => quit_past_dialog(prompt, key, key_modifiers, scope),
    }
}

/// Quitting, the one binding that reaches past a dialog with text fields.
pub(in crate::app) fn quit_past_dialog(
    prompt: &PromptKeyState,
    key: &Key,
    key_modifiers: Modifiers,
    scope: KeyScope,
) -> Option<Message> {
    bound_message(&prompt.keymap, key, key_modifiers, scope)
        .filter(|message| *message == Message::Quit)
        .filter(|_| is_not_typed_by_text_field(key, key_modifiers))
}

pub(in crate::app) fn theme_fetch_key(
    prompt: &PromptKeyState,
    key: &Key,
    key_modifiers: Modifiers,
    scope: KeyScope,
) -> Option<Message> {
    let quits = || {
        bound_message(&prompt.keymap, key, key_modifiers, scope)
            .is_some_and(|message| message == Message::Quit)
            && is_not_typed_by_text_field(key, key_modifiers)
    };
    Some(
        match ncrs_settings::keys::theme_fetch_key(key, key_modifiers, quits)? {
            ThemeFetchKey::Message(message) => Message::ThemeFetch(message),
            ThemeFetchKey::Quit => Message::Quit,
        },
    )
}

/// Keys while the command line has the focus. The field types characters and
/// digits, so of the bindings only quitting and the key that focused the line
/// reach through, and only as keys the field does not type. Escape is
/// `InputState`'s; it arrives here only when the field lost its own focus.
pub(in crate::app) fn command_line_key(
    prompt: &PromptKeyState,
    key: &Key,
    key_modifiers: Modifiers,
    scope: KeyScope,
) -> Option<Message> {
    let bound = || {
        let Some(message) = bound_message(&prompt.keymap, key, key_modifiers, scope)
            .filter(|_| is_not_typed_by_text_field(key, key_modifiers))
        else {
            return CommandLineBound::Other;
        };
        if message == Message::Quit {
            CommandLineBound::Quit
        } else if message == KeyAction::CommandLine.message() {
            CommandLineBound::CommandLine
        } else {
            CommandLineBound::Other
        }
    };
    Some(
        match ncrs_palette::keys::command_line_key(key, key_modifiers, bound)? {
            CommandLineKey::Message(message) => Message::CommandLine(message),
            CommandLineKey::Quit => Message::Quit,
        },
    )
}

/// The keyboard shortcuts dialog: see `ncrs_settings::keys::key_bindings_key`.
pub(in crate::app) fn key_bindings_key(
    prompt: &PromptKeyState,
    key: &Key,
    key_modifiers: Modifiers,
) -> Option<Message> {
    ncrs_settings::keys::key_bindings_key(prompt.key_bindings_recording, key, key_modifiers)
        .map(Message::KeyBindings)
}

/// The bindings that reach past a page (Settings, System, viewer, notes,
/// filing, chat): quitting, the command list and every key that opens another
/// page or a card that stands over pages.
pub(in crate::app) fn is_page_spanning(message: &Message) -> bool {
    *message == Message::Quit
        || crate::keymap::PAGE_SPANNING_ACTIONS
            .into_iter()
            .any(|action| *message == action.message())
}

/// The tab shows no panel, so the panel keys do nothing. Of the bindings the
/// command list, the keys of the other pages and quitting reach through.
pub(in crate::app) fn settings_key(
    mode: PageKeyMode,
    list: Option<ncrs_hermes_ui::ListKeys>,
    key: &Key,
    key_modifiers: Modifiers,
    bound: Option<Message>,
) -> Option<Message> {
    let page = ncrs_settings::keys::settings_page_key(mode, key, key_modifiers);
    let own = match list.filter(|_| mode == PageKeyMode::List) {
        Some(keys) => {
            let menu_pressed = opens_the_menu(bound.as_ref());
            ncrs_hermes_ui::keys::list_key(keys, key, key_modifiers, menu_pressed)
                .map(Message::from)
                // On a page without a filter the settings search takes the key that asks for one.
                .or_else(|| {
                    page.filter(|message| {
                        keys.mode == PageKeyMode::List
                            && *message == SettingsMessage::FocusKey(FocusKey::Page(PageKey::Find))
                    })
                    .map(Message::Settings)
                })
        }
        None => page.map(Message::Settings),
    };
    own.or_else(|| {
        bound
            .filter(is_page_spanning)
            .filter(|_| is_not_typed_by_text_field(key, key_modifiers))
    })
}

/// The System page owns the keyboard. Of the bindings the command list, the
/// key that closes the page and quitting reach through.
pub(in crate::app) fn monitor_page_key(
    mode: PageKeyMode,
    on_drives: bool,
    key: &Key,
    key_modifiers: Modifiers,
    bound: Option<Message>,
) -> Option<Message> {
    let menu_pressed = opens_the_menu(bound.as_ref());
    ncrs_monitor::monitor_key(mode, on_drives, key, key_modifiers, menu_pressed)
        .map(Message::Monitor)
        .or_else(|| {
            bound
                .filter(is_page_spanning)
                .filter(|_| !mode.takes_text() || is_not_typed_by_text_field(key, key_modifiers))
        })
}

// A visible card whose footer promises "Esc: close" goes before the job
// (same thought as the delete dialog): a filing
// card, then a running job, then the config error. Unbound rather than
// bound to something that does nothing — a key that means different things
// depending on invisible state is worse than one that is simply free.
pub(in crate::app) fn escape_message(prompt: &PromptKeyState) -> Option<Message> {
    if prompt.filing_card {
        Some(Message::Filing(FilingMessage::Dismiss))
    } else if prompt.job_running {
        Some(Message::Ops(OpsMessage::AbortJob))
    } else if prompt.config_error {
        Some(Message::DismissConfigError)
    } else if prompt.hit_list {
        Some(Message::HitList(HitListMessage::BackToSearch))
    } else if prompt.comparison {
        Some(Message::Compare(CompareMessage::Done))
    } else {
        None
    }
}

/// Keys while the search view is up: see `ncrs_search::search_key`.
pub(in crate::app) fn search_key(
    prompt: &PromptKeyState,
    mode: PageKeyMode,
    key: &Key,
    key_modifiers: Modifiers,
) -> Option<Message> {
    let bound = bound_message(&prompt.keymap, key, key_modifiers, KeyScope::Search);
    if opens_the_menu(bound.as_ref()) {
        return bound.filter(|_| !mode.takes_text());
    }
    let facts = SearchKeyFacts {
        tag_or_toggle: bound.as_ref().and_then(tag_or_toggle),
        bound_untyped: bound.is_some() && is_not_typed_by_text_field(key, key_modifiers),
        type_ahead: match type_ahead_message(key, key_modifiers) {
            Some(Message::Panel(PanelMessage::TypeAhead(typed))) => Some(typed),
            _ => None,
        },
    };
    match ncrs_search::search_key(mode, key, key_modifiers, facts)? {
        SearchKey::Message(message) => Some(Message::Search(message)),
        SearchKey::Bound => bound,
    }
}

/// Keys while the trash view is up: it owns the cursor keys, Enter puts back,
/// and the tagging keys tag its rows. Of the other bindings only the few that
/// leave the view reach through; everything else, F5 and F8 included, does
/// nothing here.
pub(in crate::app) fn trash_key(
    prompt: &PromptKeyState,
    key: &Key,
    key_modifiers: Modifiers,
) -> Option<Message> {
    let bound = bound_message(&prompt.keymap, key, key_modifiers, KeyScope::Panel);
    let kind = match bound.as_ref() {
        Some(message) => {
            if let Some(tagging) = trash_tagging(message) {
                TrashBound::Tagging(tagging)
            } else if *message == Message::Quit {
                TrashBound::Quit
            } else if *message == Message::Panel(PanelMessage::SwitchPanel) {
                TrashBound::SwitchPanel
            } else if *message == KeyAction::CommandPalette.message() {
                TrashBound::CommandPalette
            } else if *message == KeyAction::RestoreLastDeletion.message() {
                TrashBound::RestoreLast
            } else if *message == KeyAction::OpenTrashInFinder.message() {
                TrashBound::OpenInFinder
            } else {
                TrashBound::Other
            }
        }
        None => TrashBound::Other,
    };
    let pressed = ncrs_ops::keys::trash_key(prompt.job_running, key, key_modifiers, kind)?;
    match pressed {
        TrashKey::Message(message) => Some(Message::Ops(OpsMessage::Trash(message))),
        TrashKey::AbortJob => Some(Message::Ops(OpsMessage::AbortJob)),
        TrashKey::Bound(_) => bound,
    }
}

/// The trash view's version of a bound tagging message.
fn trash_tagging(message: &Message) -> Option<TrashMessage> {
    match message {
        Message::Panel(PanelMessage::ToggleTag) => Some(TrashMessage::ToggleTag),
        Message::Panel(PanelMessage::TagMove(delta)) => Some(TrashMessage::TagMove(*delta)),
        Message::Panel(PanelMessage::TagAll) => Some(TrashMessage::TagAll),
        Message::Panel(PanelMessage::ClearTags) => Some(TrashMessage::ClearTags),
        _ => None,
    }
}

/// The search's version of a bound tagging or toggle message.
fn tag_or_toggle(message: &Message) -> Option<SearchMessage> {
    match message {
        Message::Panel(PanelMessage::ToggleTag) => Some(SearchMessage::ToggleTag),
        Message::Panel(PanelMessage::TagMove(delta)) => Some(SearchMessage::TagMove(*delta)),
        Message::Panel(PanelMessage::TagAll) => Some(SearchMessage::TagAll),
        Message::Panel(PanelMessage::ClearTags) => Some(SearchMessage::ClearTags),
        Message::Search(toggle) if toggle.is_toggle() => Some(toggle.clone()),
        _ => None,
    }
}

/// The search toggle a press is bound to, resolved as the key routing does it.
/// The search fields use it to claim the press before they type its character.
pub fn search_toggle_for_press(
    keymap: &Keymap,
    key: Key,
    physical_key: keyboard::key::Physical,
    modifiers: Modifiers,
) -> Option<SearchMessage> {
    let bound_key = binding_key(key, physical_key, modifiers);
    match bound_message(keymap, &bound_key, modifiers, KeyScope::Search)? {
        Message::Search(toggle) if toggle.is_toggle() => Some(toggle),
        _ => None,
    }
}

/// The viewer tab is up: it takes its own keys; of the bindings only the ones
/// that switch pages or quit pass.
pub(in crate::app) fn viewer_page_key(
    markdown: bool,
    key: &Key,
    key_modifiers: Modifiers,
    bound: Option<Message>,
) -> Option<Message> {
    if let Some(message) = ncrs_viewer::viewer_key(key, key_modifiers, markdown) {
        return Some(Message::Viewer(message));
    }
    bound.filter(is_page_spanning)
}

/// The notes tab is up: it takes its own keys; of the bindings only the ones
/// that switch pages or quit pass.
pub(in crate::app) fn notes_page_key(
    mode: PageKeyMode,
    editing: bool,
    key: &Key,
    key_modifiers: Modifiers,
    bound: Option<Message>,
) -> Option<Message> {
    let menu_pressed = opens_the_menu(bound.as_ref());
    if let Some(message) = ncrs_notes::notes_key(mode, editing, key, key_modifiers, menu_pressed) {
        return Some(Message::Notes(message));
    }
    bound.filter(is_page_spanning)
}

/// The filing tab is up: it takes its own keys; of the bindings only the ones
/// that switch pages or quit pass.
pub(in crate::app) fn filing_page_key(
    facts: ncrs_filing_view::KeyFacts,
    key: &Key,
    key_modifiers: Modifiers,
    bound: Option<Message>,
) -> Option<Message> {
    let menu_pressed = opens_the_menu(bound.as_ref());
    if let Some(message) = ncrs_filing_view::filing_key(key, key_modifiers, facts, menu_pressed) {
        return Some(Message::FilingView(message));
    }
    bound.filter(is_page_spanning)
}

/// The dialog of Hermes on top takes every key. Typing, and Enter in a text
/// field that answers it, never reach here.
pub fn hermes_dialog_key(
    dialog: HermesDialogKeys,
    key: &Key,
    key_modifiers: Modifiers,
) -> Option<Message> {
    let is_tab = matches!(key.as_ref(), Key::Named(Named::Tab));
    let is_escape = matches!(key.as_ref(), Key::Named(Named::Escape));
    match dialog {
        HermesDialogKeys::Closed => None,
        HermesDialogKeys::IndexSetup => {
            ncrs_hermes_ui::index_setup::index_setup_key(key).map(Message::from)
        }
        HermesDialogKeys::Suggest if key_modifiers.is_empty() => {
            ncrs_hermes_ui::keys::suggest_dialog_key(key).map(Message::from)
        }
        HermesDialogKeys::Suggest => None,
        HermesDialogKeys::Source => {
            ncrs_hermes_ui::keys::source_dialog_key(key, key_modifiers.shift()).map(Message::from)
        }
        HermesDialogKeys::Target | HermesDialogKeys::Rule if is_tab => {
            page_tab_message(key_modifiers)
        }
        HermesDialogKeys::Target => ncrs_hermes_ui::keys::target_dialog_key(key).map(Message::from),
        HermesDialogKeys::Question => {
            ncrs_hermes_ui::keys::question_key(key, key_modifiers).map(Message::from)
        }
        HermesDialogKeys::Report if is_escape => Some(Message::Settings(SettingsMessage::Close)),
        HermesDialogKeys::Report => {
            ncrs_hermes_ui::keys::saved_query_edit_key(key, key_modifiers).map(Message::from)
        }
        // Closes the dialog on top, and keeps one that holds typed input.
        HermesDialogKeys::Rule => is_escape.then_some(Message::Settings(SettingsMessage::Close)),
    }
}

/// The Git tab is up: it takes its own keys; of the bindings only the ones
/// that switch pages or quit pass.
pub(in crate::app) fn git_page_key(
    git: GitTabId,
    context: ncrs_git_view::KeyContext,
    git_keys: &ncrs_git_view::GitKeys,
    key: &Key,
    key_modifiers: Modifiers,
    bound: Option<Message>,
) -> Option<Message> {
    let menu_pressed = opens_the_menu(bound.as_ref());
    if let Some(message) =
        ncrs_git_view::git_view_key(git_keys, key, key_modifiers, context, menu_pressed)
    {
        return Some(Message::GitView(git, message));
    }
    bound.filter(is_page_spanning)
}

/// The Repos tab is up: it takes its own keys; of the bindings only the ones
/// that switch pages or quit pass.
pub(in crate::app) fn repos_page_key(
    mode: PageKeyMode,
    repos_keys: &ncrs_repos::ReposKeys,
    key: &Key,
    key_modifiers: Modifiers,
    bound: Option<Message>,
) -> Option<Message> {
    let app_key = match bound.as_ref() {
        menu if opens_the_menu(menu) => Some(ncrs_repos::AppKey::ContextMenu),
        Some(Message::OpenTerminal) => Some(ncrs_repos::AppKey::OpenTerminal),
        Some(Message::CopyToClipboard(ClipboardKind::Path)) => Some(ncrs_repos::AppKey::CopyPath),
        _ => None,
    };
    ncrs_repos::repos_key(repos_keys, mode, key, key_modifiers, app_key)
        .map(Message::Repos)
        .or_else(|| bound.filter(is_page_spanning))
}

/// The Platz tab is up: it takes its own keys; of the bindings only the ones
/// that switch pages or quit pass.
pub(in crate::app) fn space_page_key(
    mode: PageKeyMode,
    space_keys: &ncrs_space_view::SpaceKeys,
    key: &Key,
    key_modifiers: Modifiers,
    bound: Option<Message>,
) -> Option<Message> {
    let app_key = opens_the_menu(bound.as_ref()).then_some(ncrs_space_view::AppKey::ContextMenu);
    if let Some(message) = ncrs_space_view::space_key(space_keys, mode, key, key_modifiers, app_key)
    {
        return Some(Message::Space(message));
    }
    bound.filter(is_page_spanning)
}

/// The Mail tab is up: it takes its own keys; of the bindings only the ones that switch
/// pages or quit pass.
pub(in crate::app) fn mail_page_key(
    mode: ncrs_mail_view::KeyMode,
    mail_keys: &ncrs_mail_view::MailKeys,
    key: &Key,
    key_modifiers: Modifiers,
    bound: Option<Message>,
) -> Option<Message> {
    // Another page would leave the draft where nobody answers for it.
    let is_draft_question = mode.form && mode.page == PageKeyMode::Question;
    let answerable = bound.filter(|message| !is_draft_question || *message == Message::Quit);
    // Alt+F1 and Alt+F2 open the drive menu of their side, whose Mailboxes group picks the list.
    if let Some(Message::Files(MenuMessage::VolumeMenu(_))) = &answerable {
        return answerable;
    }
    let menu_pressed = opens_the_menu(answerable.as_ref());
    if let Some(message) =
        ncrs_mail_view::mail_key(mail_keys, key, key_modifiers, mode, menu_pressed)
    {
        return Some(Message::Mail(message));
    }
    answerable.filter(is_page_spanning)
}

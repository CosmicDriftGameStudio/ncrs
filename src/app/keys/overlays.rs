use crate::app::*;
use crate::messages::{MenuMessage, StoreMessage};
use ncrs_ops::QueueMessage;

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
    ncrs_ops::keys::conflict_key(&key, key_modifiers, bound).map(|pressed| match pressed {
        ConflictKey::Answer(choice) => {
            Message::from(ncrs_ops::OpsMessage::TransferConflict(choice))
        }
        ConflictKey::ToggleAll => Message::from(ncrs_ops::OpsMessage::ToggleConflictAll),
        ConflictKey::ToggleLists => Message::Ops(OpsMessage::ToggleLists),
        ConflictKey::Dialog(dialog) => dialog_message(dialog),
    })
}

/// What a press is bound to, as far as the copy, conflict and progress overlays
/// care. The keys of their own are panel keys: a search toggle on the same chord
/// must not take them while a search is open.
fn ops_bound(keymap: &Keymap, key: &Key, key_modifiers: Modifiers, scope: KeyScope) -> OpsBound {
    let classify = |message| match message {
        Some(Message::Quit) => OpsBound::Quit,
        Some(Message::Ops(OpsMessage::AbortJob)) => OpsBound::AbortJob,
        Some(Message::Ops(OpsMessage::ToggleLists)) => OpsBound::ToggleLists,
        Some(Message::Ops(OpsMessage::TransferDialog(TransferDialogMessage::NextPolicy))) => {
            OpsBound::NextPolicy
        }
        _ => OpsBound::Other,
    };
    match classify(bound_message(keymap, key, key_modifiers, scope)) {
        OpsBound::Other => classify(bound_message(keymap, key, key_modifiers, KeyScope::Panel)),
        found => found,
    }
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
    .map(|pressed| match pressed {
        TransferOverlayKey::Dialog(message) => Message::Ops(OpsMessage::TransferDialog(message)),
        TransferOverlayKey::Button(button) => dialog_message(button),
        TransferOverlayKey::ToggleLists => Message::Ops(OpsMessage::ToggleLists),
        TransferOverlayKey::AbortJob => Message::Ops(OpsMessage::AbortJob),
        TransferOverlayKey::Quit => Message::Quit,
    })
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

pub(in crate::app) fn context_menu_key(prompt: &PromptKeyState, key: &Key) -> Option<Message> {
    ncrs_files::keys::context_menu_key(prompt.context_submenu, key).map(|pressed| match pressed {
        ContextMenuKey::CloseSub => Message::Files(MenuMessage::ContextMenuCloseSub),
        ContextMenuKey::Close => Message::Files(MenuMessage::ContextMenuClose),
        ContextMenuKey::OpenSub => Message::Files(MenuMessage::ContextMenuOpenSub),
        ContextMenuKey::Activate => Message::Files(MenuMessage::ContextMenuActivate),
        ContextMenuKey::Move(delta) => Message::Files(MenuMessage::ContextMenuMove(delta)),
        ContextMenuKey::First => Message::Files(MenuMessage::ContextMenuFirst),
        ContextMenuKey::Last => Message::Files(MenuMessage::ContextMenuLast),
    })
}

/// The keys of the dialogs of the folder comparison: Enter does what the
/// button does, Escape closes. Of the bindings only quitting reaches past them.
pub(in crate::app) fn compare_dialog_key(
    prompt: &PromptKeyState,
    key: &Key,
    key_modifiers: Modifiers,
    scope: KeyScope,
) -> Option<Message> {
    match key.as_ref() {
        Key::Named(Named::Escape) => Some(Message::Compare(CompareMessage::Cancel)),
        Key::Named(Named::Enter) => Some(Message::Compare(CompareMessage::Confirm)),
        _ => bound_message(&prompt.keymap, key, key_modifiers, scope)
            .filter(|message| *message == Message::Quit),
    }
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
        _ => bound_message(&prompt.keymap, key, key_modifiers, scope)
            .filter(|message| *message == Message::Quit)
            .filter(|_| is_not_typed_by_text_field(key, key_modifiers)),
    }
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

/// The keys the rows of the tab take; Escape is `InputState`'s, which sees it
/// also when a text field has captured it.
fn settings_focus_key(key: &Key, modifiers: Modifiers) -> Option<FocusKey> {
    if modifiers == Modifiers::SHIFT {
        return match key.as_ref() {
            Key::Named(Named::ArrowLeft) => Some(FocusKey::CoarseLeft),
            Key::Named(Named::ArrowRight) => Some(FocusKey::CoarseRight),
            _ => None,
        };
    }
    if !modifiers.is_empty() {
        return None;
    }
    match key.as_ref() {
        Key::Named(Named::ArrowUp) => Some(FocusKey::Up),
        Key::Named(Named::ArrowDown) => Some(FocusKey::Down),
        Key::Named(Named::ArrowLeft) => Some(FocusKey::Left),
        Key::Named(Named::ArrowRight) => Some(FocusKey::Right),
        Key::Named(Named::Enter) => Some(FocusKey::Press),
        Key::Named(Named::Space) => Some(FocusKey::Space),
        Key::Named(Named::Home) => Some(FocusKey::Home),
        _ => None,
    }
}

/// ⌘N and ⌫ on the lists of the Platz page; the page ignores them anywhere else.
fn settings_list_key(
    key: &Key,
    modifiers: Modifiers,
) -> Option<ncrs_settings::message::SpaceListKey> {
    use ncrs_settings::message::SpaceListKey;
    match key.as_ref() {
        Key::Character("n") if modifiers == Modifiers::COMMAND => Some(SpaceListKey::Add),
        Key::Named(Named::Backspace) if modifiers.is_empty() => Some(SpaceListKey::Remove),
        _ => None,
    }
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
/// command list, the keys of the other pages and quitting reach through. A
/// card opened from the tab has the Escape first.
pub(in crate::app) fn settings_key(
    prompt: &PromptKeyState,
    key: &Key,
    key_modifiers: Modifiers,
    scope: KeyScope,
) -> Option<Message> {
    let bound = || {
        bound_message(&prompt.keymap, key, key_modifiers, scope)
            .filter(is_page_spanning)
            .filter(|_| is_not_typed_by_text_field(key, key_modifiers))
    };
    if matches!(key.as_ref(), Key::Named(Named::Escape)) {
        return None;
    }
    if prompt.saved_query_edit {
        if let Some(message) = ncrs_hermes_ui::keys::saved_query_edit_key(key, key_modifiers) {
            return Some(message.into());
        }
    }
    if prompt.tags_menu && key_modifiers.is_empty() {
        if let Some(message) = ncrs_hermes_ui::keys::tags_row_menu_key(key) {
            return Some(Message::from(message));
        }
    }
    if prompt.activity_page && key_modifiers.is_empty() {
        if let Some(message) = ncrs_hermes_ui::keys::activity_dialog_key(key) {
            return Some(Message::from(message));
        }
    }
    if prompt.activity_open {
        if let Some(message) = ncrs_hermes_ui::keys::activity_page_key(key, key_modifiers) {
            return Some(Message::from(message));
        }
    }
    if prompt.read_errors_open {
        if let Some(message) = read_errors_key(key, key_modifiers) {
            return Some(message);
        }
    }
    let backspace =
        matches!(key.as_ref(), Key::Named(Named::Backspace)) && key_modifiers.is_empty();
    if backspace && prompt.appearance_page {
        return Some(Message::Settings(SettingsMessage::FocusKey(FocusKey::Back)));
    }
    if let Some(focus_key) = settings_focus_key(key, key_modifiers) {
        return Some(Message::Settings(SettingsMessage::FocusKey(focus_key)));
    }
    if let Some(list_key) = settings_list_key(key, key_modifiers) {
        return Some(Message::Settings(SettingsMessage::SpaceListKey(list_key)));
    }
    match ncrs_settings::keys::settings_key(key, || bound().is_some())? {
        SettingsKey::Close => Some(Message::Settings(SettingsMessage::Close)),
        SettingsKey::Bound => bound(),
    }
}

/// The read errors page: R reads the file under the cursor again, ⌘C copies its technical
/// message and Shift+Right opens every group.
fn read_errors_key(key: &Key, key_modifiers: Modifiers) -> Option<Message> {
    use ncrs_hermes_ui::ReadErrorCursorKey;
    let status = |message| Some(Message::FilingStatus(message));
    match key.as_ref() {
        Key::Character(typed) if key_modifiers.is_empty() && typed.eq_ignore_ascii_case("r") => {
            status(FilingStatusMessage::CursorKey(
                ReadErrorCursorKey::ProcessAgain,
            ))
        }
        Key::Character(typed) if key_modifiers == Modifiers::COMMAND && typed == "c" => status(
            FilingStatusMessage::CursorKey(ReadErrorCursorKey::CopyReason),
        ),
        Key::Named(Named::ArrowRight) if key_modifiers == Modifiers::SHIFT => {
            status(FilingStatusMessage::OpenAllGroups)
        }
        _ => None,
    }
}

/// The System page owns the keyboard. Of the bindings the command list, the
/// key that closes the page and quitting reach through.
pub(in crate::app) fn monitor_page_key(
    prompt: &PromptKeyState,
    key: &Key,
    key_modifiers: Modifiers,
    scope: KeyScope,
) -> Option<Message> {
    let bound = bound_message(&prompt.keymap, key, key_modifiers, scope);
    let facts = ncrs_monitor::KeyFacts {
        filter_focused: prompt.monitor_filter,
        dialog_open: prompt.monitor_dialog,
        menu_open: prompt.monitor_menu,
        drive_focused: prompt.monitor_drive_focused,
        bar_focused: prompt.monitor_bar_focused,
        context_menu_pressed: bound == Some(KeyAction::ContextMenu.message()),
        bound_untyped: bound.as_ref().is_some_and(is_page_spanning)
            && is_not_typed_by_text_field(key, key_modifiers),
    };
    match ncrs_monitor::monitor_key(key, key_modifiers, facts)? {
        ncrs_monitor::MonitorKey::Message(message) => Some(Message::Monitor(message)),
        ncrs_monitor::MonitorKey::Bound => bound.filter(is_page_spanning),
    }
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
    } else {
        None
    }
}

/// Keys while the search view is up: see `ncrs_search::search_key`.
pub(in crate::app) fn search_key(
    prompt: &PromptKeyState,
    key: &Key,
    key_modifiers: Modifiers,
) -> Option<Message> {
    let bound = bound_message(&prompt.keymap, key, key_modifiers, KeyScope::Search);
    let facts = SearchKeyFacts {
        tag_or_toggle: bound.as_ref().and_then(tag_or_toggle),
        bound_untyped: bound.is_some() && is_not_typed_by_text_field(key, key_modifiers),
        type_ahead: match type_ahead_message(key, key_modifiers) {
            Some(Message::Panel(PanelMessage::TypeAhead(typed))) => Some(typed),
            _ => None,
        },
    };
    match ncrs_search::search_key(key, key_modifiers, facts)? {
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
    prompt: &PromptKeyState,
    key: &Key,
    key_modifiers: Modifiers,
    scope: KeyScope,
) -> Option<Message> {
    if let Some(message) = ncrs_viewer::viewer_key(key, key_modifiers, prompt.viewer_markdown) {
        return Some(Message::Viewer(message));
    }
    bound_message(&prompt.keymap, key, key_modifiers, scope).filter(is_page_spanning)
}

/// The notes tab is up: it takes its own keys; of the bindings only the ones
/// that switch pages or quit pass.
pub(in crate::app) fn notes_page_key(
    prompt: &PromptKeyState,
    key: &Key,
    key_modifiers: Modifiers,
    scope: KeyScope,
) -> Option<Message> {
    if let Some(message) = ncrs_notes::notes_key(key, key_modifiers, prompt.notes_keys) {
        return Some(Message::Notes(message));
    }
    bound_message(&prompt.keymap, key, key_modifiers, scope).filter(is_page_spanning)
}

/// The filing tab is up: it takes its own keys; of the bindings only the ones
/// that switch pages or quit pass.
pub(in crate::app) fn filing_page_key(
    prompt: &PromptKeyState,
    key: &Key,
    key_modifiers: Modifiers,
    scope: KeyScope,
) -> Option<Message> {
    if let Some(message) = ncrs_filing_view::filing_key(key, key_modifiers, prompt.filing_keys) {
        return Some(Message::FilingView(message));
    }
    bound_message(&prompt.keymap, key, key_modifiers, scope).filter(is_page_spanning)
}

/// The dialog of Hermes on top takes every key. Typing, and Enter in a text
/// field that answers it, never reach here.
pub(in crate::app) fn hermes_dialog_key(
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
        HermesDialogKeys::TargetRemoval => {
            ncrs_hermes_ui::keys::target_removal_key(key).map(Message::from)
        }
        HermesDialogKeys::Activity if key_modifiers.is_empty() => {
            if is_escape {
                Some(Message::Settings(SettingsMessage::Close))
            } else {
                ncrs_hermes_ui::keys::activity_dialog_key(key).map(Message::from)
            }
        }
        HermesDialogKeys::Activity => None,
        // Closes the dialog on top, and keeps one that holds typed input.
        HermesDialogKeys::Rule => is_escape.then_some(Message::Settings(SettingsMessage::Close)),
    }
}

/// The Git tab is up: it takes its own keys; of the bindings only the ones
/// that switch pages or quit pass.
pub(in crate::app) fn git_page_key(
    git: GitTabId,
    prompt: &PromptKeyState,
    key: &Key,
    key_modifiers: Modifiers,
    scope: KeyScope,
) -> Option<Message> {
    let bound = bound_message(&prompt.keymap, key, key_modifiers, scope);
    let menu_pressed = bound.as_ref() == Some(&KeyAction::ContextMenu.message());
    if let Some(message) = ncrs_git_view::git_view_key(
        &prompt.git_keys,
        key,
        key_modifiers,
        prompt.git_context,
        menu_pressed,
    ) {
        return Some(Message::GitView(git, message));
    }
    bound.filter(is_page_spanning)
}

/// The Repos tab is up: it takes its own keys; of the bindings only the ones
/// that switch pages or quit pass.
pub(in crate::app) fn repos_page_key(
    prompt: &PromptKeyState,
    key: &Key,
    key_modifiers: Modifiers,
    scope: KeyScope,
) -> Option<Message> {
    let bound = bound_message(&prompt.keymap, key, key_modifiers, scope);
    let app_key = match bound.as_ref() {
        Some(message) if *message == KeyAction::ContextMenu.message() => {
            Some(ncrs_repos::AppKey::ContextMenu)
        }
        Some(Message::OpenTerminal) => Some(ncrs_repos::AppKey::OpenTerminal),
        Some(Message::CopyToClipboard(ClipboardKind::Path)) => Some(ncrs_repos::AppKey::CopyPath),
        _ => None,
    };
    if let Some(message) = ncrs_repos::repos_key(
        &prompt.repos_keys,
        key,
        key_modifiers,
        prompt.repos_text,
        prompt.repos_menu,
        app_key,
    ) {
        return Some(Message::Repos(message));
    }
    bound.filter(is_page_spanning)
}

/// The Platz tab is up: it takes its own keys; of the bindings only the ones
/// that switch pages or quit pass.
pub(in crate::app) fn space_page_key(
    prompt: &PromptKeyState,
    key: &Key,
    key_modifiers: Modifiers,
    scope: KeyScope,
) -> Option<Message> {
    let bound = bound_message(&prompt.keymap, key, key_modifiers, scope);
    let app_key = bound
        .as_ref()
        .filter(|message| **message == KeyAction::ContextMenu.message())
        .map(|_| ncrs_space_view::AppKey::ContextMenu);
    let mode = ncrs_space_view::KeyMode {
        filter_focused: prompt.space_filter,
        menu_open: prompt.space_menu,
        confirm_open: prompt.space_confirm,
    };
    if let Some(message) =
        ncrs_space_view::space_key(&prompt.space_keys, key, key_modifiers, mode, app_key)
    {
        return Some(Message::Space(message));
    }
    bound.filter(is_page_spanning)
}

/// The Mail tab is up: it takes its own keys; of the bindings only the ones that switch
/// pages or quit pass.
pub(in crate::app) fn mail_page_key(
    prompt: &PromptKeyState,
    key: &Key,
    key_modifiers: Modifiers,
    scope: KeyScope,
) -> Option<Message> {
    let bound = bound_message(&prompt.keymap, key, key_modifiers, scope);
    // Alt+F1 and Alt+F2 open the drive menu of their side, whose Mailboxes group picks the list.
    if let Some(Message::Files(MenuMessage::VolumeMenu(_))) = &bound {
        return bound;
    }
    let mode = ncrs_mail_view::KeyMode {
        confirm_open: prompt.mail_confirm,
        move_open: prompt.mail_move,
        row_menu_open: prompt.mail_menu,
        compose_open: prompt.mail_compose,
        draft_ask_open: prompt.mail_draft_ask,
        suggestions_open: prompt.mail_suggestions,
    };
    if let Some(message) = ncrs_mail_view::mail_key(&prompt.mail_keys, key, key_modifiers, mode) {
        return Some(Message::Mail(message));
    }
    bound.filter(is_page_spanning)
}

pub(in crate::app) fn viewer_or_monitor_key(
    prompt: &PromptKeyState,
    key: &Key,
    key_modifiers: Modifiers,
    scope: KeyScope,
) -> Option<Message> {
    if prompt.filing {
        filing_page_key(prompt, key, key_modifiers, scope)
    } else if prompt.mail {
        mail_page_key(prompt, key, key_modifiers, scope)
    } else if prompt.space {
        space_page_key(prompt, key, key_modifiers, scope)
    } else if prompt.repos {
        repos_page_key(prompt, key, key_modifiers, scope)
    } else if let Some(git) = prompt.git {
        git_page_key(git, prompt, key, key_modifiers, scope)
    } else if prompt.notes {
        notes_page_key(prompt, key, key_modifiers, scope)
    } else if prompt.viewer {
        viewer_page_key(prompt, key, key_modifiers, scope)
    } else {
        monitor_page_key(prompt, key, key_modifiers, scope)
    }
}

//! What a key does while one of the operation overlays is up: the button
//! dialogs, the conflict question, the transfer dialog and the trash view.
//! The app asks the keymap what the key is bound to and passes that in as far
//! as the overlay lets it through.

use std::rc::Rc;

use iced::keyboard::key::{Named, Physical};
use iced::keyboard::{Key, Modifiers};
use ncrs_fs::transfer::OnConflict;

use crate::batch_rename::state::BatchRenameMessage;
use crate::message::{OpsMessage, PermissionsMessage, TransferDialogMessage, TrashMessage};
use crate::queue::QueueMessage;

/// What the copy, conflict and progress views show of the keys, as they are
/// bound, and how the target field hands them to the app before it types them.
#[derive(Clone)]
pub struct TransferKeys {
    pub toggle_lists: Option<String>,
    pub next_policy: Option<String>,
    pub abort: Option<String>,
    pub claim: Rc<dyn Fn(Key, Physical, Modifiers) -> Option<OpsMessage>>,
}

impl std::fmt::Debug for TransferKeys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TransferKeys")
            .field("toggle_lists", &self.toggle_lists)
            .field("next_policy", &self.next_policy)
            .field("abort", &self.abort)
            .finish_non_exhaustive()
    }
}

impl Default for TransferKeys {
    fn default() -> Self {
        Self {
            toggle_lists: None,
            next_policy: None,
            abort: None,
            claim: Rc::new(|_, _, _| None),
        }
    }
}

/// The keys every button dialog shares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogKey {
    /// Presses the focused button.
    Activate,
    Focus(isize),
}

/// Arrows and Tab move the focus, Enter presses the focused button.
pub fn dialog_focus_key(key: &Key, modifiers: Modifiers) -> Option<DialogKey> {
    match key.as_ref() {
        Key::Named(Named::Enter) => Some(DialogKey::Activate),
        Key::Named(Named::ArrowLeft) => Some(DialogKey::Focus(-1)),
        Key::Named(Named::ArrowRight) => Some(DialogKey::Focus(1)),
        Key::Named(Named::Tab) if modifiers.shift() => Some(DialogKey::Focus(-1)),
        Key::Named(Named::Tab) => Some(DialogKey::Focus(1)),
        _ => None,
    }
}

/// What a key does while a copy asks, waits for its confirmation or runs.
#[derive(Debug, Clone, PartialEq)]
pub enum OverlayKey {
    Ops(OpsMessage),
    /// Focus or press a button of the dialog.
    Button(DialogKey),
    Quit,
}

/// Keys while a copy asks what to do with a file that exists. `bound` is
/// asked only for a key the dialog does not know: whether it is bound to the
/// abort of a job or to the list.
pub fn conflict_key(
    key: &Key,
    modifiers: Modifiers,
    bound: impl FnOnce() -> Option<OverlayKey>,
) -> Option<OverlayKey> {
    let answer = |answer| Some(OverlayKey::Ops(OpsMessage::TransferConflict(answer)));
    match key.as_ref() {
        // Escape means "no" to a question, and "keep" is the no that does
        // not lose data. Cancelling the whole transfer is on the key that
        // already aborts a job (Ctrl+C on a Mac unless rebound).
        Key::Named(Named::Escape) => answer(Some(OnConflict::Skip)),
        // Space ticks "for all files", as it ticks a checkbox elsewhere.
        Key::Named(Named::Space) => Some(OverlayKey::Ops(OpsMessage::ToggleConflictAll)),
        // The fixed dialog keys before the configured one, so a rebound
        // abort key cannot take Enter or an arrow. The key that aborts a
        // job then cancels the whole operation.
        _ => dialog_focus_key(key, modifiers)
            .map(OverlayKey::Button)
            .or_else(|| match bound()? {
                OverlayKey::Ops(OpsMessage::AbortJob) => answer(None),
                lists @ OverlayKey::Ops(OpsMessage::ToggleLists) => Some(lists),
                _ => None,
            }),
    }
}

/// Keys while the transfer dialog or the progress mask is up. `bound` is asked
/// for a key the overlay does not know.
pub fn transfer_overlay_key(
    dialog_open: bool,
    key: &Key,
    not_typed_by_text_field: bool,
    bound: impl FnOnce() -> Option<OverlayKey>,
) -> Option<OverlayKey> {
    let next_policy = OverlayKey::Ops(OpsMessage::TransferDialog(
        TransferDialogMessage::NextPolicy,
    ));
    let abort = OverlayKey::Ops(OpsMessage::AbortJob);
    if dialog_open {
        let message = match key.as_ref() {
            Key::Named(Named::Escape) => TransferDialogMessage::Cancel,
            Key::Named(Named::Enter) => TransferDialogMessage::Confirm,
            Key::Named(Named::Tab) => TransferDialogMessage::ToggleKind,
            _ => {
                return bound().filter(|found| {
                    *found != abort && (*found != OverlayKey::Quit || not_typed_by_text_field)
                })
            }
        };
        return Some(OverlayKey::Ops(OpsMessage::TransferDialog(message)));
    }
    // The progress mask has no field. Escape stops the job, as it does with the
    // mask closed; Enter presses the focused button, which starts on sending it
    // to the background; the panel keys do nothing behind it.
    if key.as_ref() == Key::Named(Named::Escape) {
        return Some(abort);
    }
    dialog_focus_key(key, Modifiers::empty())
        .map(OverlayKey::Button)
        .or_else(|| bound().filter(|found| *found != next_policy))
}

/// Keys while the queue is up: the arrows select, with Shift they change the
/// order. Escape only closes it, the running job goes on.
pub fn queue_key(key: &Key, modifiers: Modifiers) -> Option<QueueMessage> {
    let shifts = modifiers == Modifiers::SHIFT;
    if !shifts && !modifiers.is_empty() {
        return None;
    }
    match key.as_ref() {
        Key::Named(Named::ArrowUp) if shifts => Some(QueueMessage::Shift(-1)),
        Key::Named(Named::ArrowDown) if shifts => Some(QueueMessage::Shift(1)),
        Key::Named(Named::ArrowUp) => Some(QueueMessage::Move(-1)),
        Key::Named(Named::ArrowDown) => Some(QueueMessage::Move(1)),
        Key::Named(Named::Home) => Some(QueueMessage::First),
        Key::Named(Named::End) => Some(QueueMessage::Last),
        Key::Named(Named::Backspace | Named::Delete) => Some(QueueMessage::Remove),
        Key::Named(Named::Escape | Named::Enter) => Some(QueueMessage::Close),
        Key::Character(typed) if !shifts && typed.eq_ignore_ascii_case("c") => {
            Some(QueueMessage::Continue)
        }
        _ => None,
    }
}

/// What a press is bound to, as far as the trash view cares.
#[derive(Debug, Clone, PartialEq)]
pub enum TrashBound {
    /// A tagging key, as the trash view's own message.
    Tagging(TrashMessage),
    Quit,
    SwitchPanel,
    CommandPalette,
    RestoreLast,
    OpenInFinder,
    Other,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TrashKey {
    Message(TrashMessage),
    AbortJob,
    /// A binding that reaches through the trash view.
    Bound(TrashBound),
}

/// Keys while the trash view is up: it owns the cursor keys, Enter puts back,
/// and the tagging keys tag its rows. Of the other bindings only the few that
/// leave the view reach through; everything else, F5 and F8 included, does
/// nothing here.
pub fn trash_key(
    job_running: bool,
    key: &Key,
    modifiers: Modifiers,
    bound: TrashBound,
) -> Option<TrashKey> {
    let trash = |message| Some(TrashKey::Message(message));
    if let TrashBound::Tagging(message) = bound {
        return trash(message);
    }
    if (modifiers - Modifiers::SHIFT).is_empty() {
        match key.as_ref() {
            Key::Named(Named::Escape) if job_running => return Some(TrashKey::AbortJob),
            Key::Named(Named::Escape) => return trash(TrashMessage::Close),
            Key::Named(Named::ArrowUp) => return trash(TrashMessage::Move(-1)),
            Key::Named(Named::ArrowDown) => return trash(TrashMessage::Move(1)),
            Key::Named(Named::PageUp) => return trash(TrashMessage::Page(-1)),
            Key::Named(Named::PageDown) => return trash(TrashMessage::Page(1)),
            Key::Named(Named::Home) => return trash(TrashMessage::First),
            Key::Named(Named::End) => return trash(TrashMessage::Last),
            Key::Named(Named::Enter) => return trash(TrashMessage::Restore),
            _ => {}
        }
    }
    match bound {
        TrashBound::Tagging(_) | TrashBound::Other => None,
        passes => Some(TrashKey::Bound(passes)),
    }
}

/// What a key does in the permissions dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PermissionsKey {
    Message(PermissionsMessage),
    Dialog(DialogKey),
}

/// Keys while the permissions dialog is up: Escape closes it, Tab moves
/// between the buttons and Enter presses the focused one. The arrows are the
/// octal field's, so they do not move the focus here.
pub fn permissions_key(key: &Key, modifiers: Modifiers) -> Option<PermissionsKey> {
    match key.as_ref() {
        Key::Named(Named::Escape) => Some(PermissionsKey::Message(PermissionsMessage::Cancel)),
        Key::Named(Named::Enter | Named::Tab) => {
            dialog_focus_key(key, modifiers).map(PermissionsKey::Dialog)
        }
        _ => None,
    }
}

/// Keys while the batch rename dialog is up: Escape closes it, Enter renames.
pub fn batch_rename_key(key: &Key) -> Option<BatchRenameMessage> {
    match key.as_ref() {
        Key::Named(Named::Escape) => Some(BatchRenameMessage::Cancel),
        Key::Named(Named::Enter) => Some(BatchRenameMessage::Confirm),
        _ => None,
    }
}

#[cfg(test)]
mod progress_mask_tests {
    use super::*;

    #[test]
    fn enter_presses_the_focused_button_of_the_progress_mask_and_escape_stops_the_job() {
        assert_eq!(
            transfer_overlay_key(false, &Key::Named(Named::Enter), true, || None),
            Some(OverlayKey::Button(DialogKey::Activate))
        );
        assert_eq!(
            transfer_overlay_key(false, &Key::Named(Named::Tab), true, || None),
            Some(OverlayKey::Button(DialogKey::Focus(1)))
        );
        assert_eq!(
            transfer_overlay_key(false, &Key::Named(Named::Escape), true, || None),
            Some(OverlayKey::Ops(OpsMessage::AbortJob))
        );
    }
}

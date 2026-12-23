use crate::app::*;

/// An overlay over the panels or a page: a dialog, a card, a menu or the
/// prompt. The view draws the one on top and the keys go to it. The dialogs
/// and menus that belong to a page are the page's and come after these.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Modal {
    HeaderMenu,
    FavouriteMenu,
    ContextMenu,
    VolumeMenu,
    MailBox,
    Delete,
    Quit,
    OpenFile,
    BatchRename,
    Permissions,
    About,
    OcrModels,
    AiModel,
    ConfirmAgain,
    StartOver,
    Compare,
    Connect,
    Grant,
    TrialEnded,
    Conflict,
    TransferDialog,
    Queue,
    Progress,
    QuickOpen,
    KeyBindings,
    CommandPalette,
    ThemeFetch,
    Prompt,
    HermesDialog,
}

/// Which dialog of Hermes has the keys. They open over every tab, so the keys
/// go to them before any page.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum HermesDialogKeys {
    #[default]
    Closed,
    /// The rules Hermes proposes.
    Suggest,
    /// A source, or the one-off filing of a folder.
    Source,
    /// A target, over the dialog of a source or alone.
    Target,
    /// The question before a target is removed.
    TargetRemoval,
    /// The dialog of a rule, apart from the one over the settings, which have
    /// keys for it.
    Rule,
    /// A question of the activity page.
    Activity,
    /// A report that is edited, exported or about to be deleted. Only the
    /// dialog that edits it has keys besides Escape.
    Report { editing: bool },
    /// The dialog that sets up the index, which lies over every other.
    IndexSetup,
}

impl PromptKeyState {
    /// The open overlays, the one on top first. Most are opened only while
    /// nothing else is up; this order decides for the ones that arrive on
    /// their own (a conflict, the progress of a job, the grant at the start).
    pub fn modal_stack(&self) -> Vec<Modal> {
        [
            (self.header_menu, Modal::HeaderMenu),
            (self.favourite_menu, Modal::FavouriteMenu),
            (self.context_menu, Modal::ContextMenu),
            (self.volume_menu, Modal::VolumeMenu),
            (self.mail_box, Modal::MailBox),
            (self.delete_dialog != DeleteKeys::Closed, Modal::Delete),
            (self.quit_dialog, Modal::Quit),
            (self.open_file_dialog, Modal::OpenFile),
            (self.batch_rename_dialog, Modal::BatchRename),
            (self.permissions_dialog, Modal::Permissions),
            (self.about, Modal::About),
            (self.ocr_models, Modal::OcrModels),
            (self.ai_model, Modal::AiModel),
            (
                self.hermes_dialog != HermesDialogKeys::Closed,
                Modal::HermesDialog,
            ),
            (self.confirm_again, Modal::ConfirmAgain),
            (self.start_over_dialog, Modal::StartOver),
            (self.compare_dialog, Modal::Compare),
            (self.connect_dialog, Modal::Connect),
            (self.grant_dialog, Modal::Grant),
            (self.trial_dialog, Modal::TrialEnded),
            (self.conflict_open, Modal::Conflict),
            (self.transfer_dialog, Modal::TransferDialog),
            (self.queue_mask, Modal::Queue),
            (self.transfer_progress, Modal::Progress),
            (self.quick_open, Modal::QuickOpen),
            (self.key_bindings, Modal::KeyBindings),
            (self.command_palette, Modal::CommandPalette),
            (self.theme_fetch, Modal::ThemeFetch),
            (self.open, Modal::Prompt),
        ]
        .into_iter()
        .filter_map(|(open, modal)| open.then_some(modal))
        .collect()
    }

    /// The overlay on top, which the view draws and the keys go to.
    pub fn top_modal(&self) -> Option<Modal> {
        self.modal_stack().first().copied()
    }
}

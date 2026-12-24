//! The settings: the settings page, the key bindings page, the fetch of color
//! themes and the pages of the text recognition and AI models.

pub mod about;
pub mod accounts;
pub mod action;
pub mod ai_consent;
pub mod ai_model;
pub mod ai_server;
pub mod ctx;
pub mod dialogs;
pub mod download_error;
pub mod facts;
pub mod focus;
pub mod folders;
pub mod key_bindings;
pub mod keys;
pub mod look;
pub mod message;
pub mod model_details;
pub mod model_removal;
pub mod ocr_models;
pub mod open_vsx;
pub mod panes;
pub mod question;
pub mod settings;
pub mod state;
pub mod theme_fetch;
pub mod theme_file;
pub mod trial_ended;
pub mod update;
pub mod vsix;
pub mod write;

pub use action::Action;
pub use ai_server::{check_ai_server, store_ai_key, AiCheckJob, AiCheckResult};
pub use ctx::{Ctx, Services};
pub use key_bindings::GitShortcut;
pub use message::{
    AiModelMessage, FavouritesEdit, KeyBindingsMessage, Message, OcrModelsMessage, SettingChange,
    SettingField, SettingsMessage, StoreButton, TerminalChoice, ThemeFetchMessage,
};
pub use panes::Split;
pub use state::Settings;
pub use update::{
    close_settings, fresh_settings_state, ocr_models_present, open_settings, press_ai_model_button,
    show_setting, update,
};

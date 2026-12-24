//! The questions the settings ask before something goes for good.

use std::path::PathBuf;

use ncrs_ui_kit::kit::Tone;
use ncrs_ui_kit::page::question::Question;

use crate::facts::ModelKind;
use crate::settings::{FolderLeave, SettingsState};

/// What the user is asked about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asking {
    RemoveModel {
        kind: ModelKind,
        /// The folder the question names; `None` without a data folder.
        folder: Option<PathBuf>,
    },
    /// The id of the mailbox.
    RemoveAccount(String),
    LeaveFolders(FolderLeave),
    /// Every own color of the theme.
    ResetColors,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenQuestion {
    pub asking: Asking,
    pub buttons: Question,
}

impl SettingsState {
    /// Every question starts on Cancel, also one left on the red button before.
    pub fn ask(&mut self, asking: Asking) {
        self.question = Some(OpenQuestion {
            asking,
            buttons: Question::new(Tone::Danger),
        });
    }
}

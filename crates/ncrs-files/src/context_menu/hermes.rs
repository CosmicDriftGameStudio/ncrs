//! The Hermes submenu: its entries and which of them apply to the file.

use ncrs_i18n::Msg;

/// What an entry of the Hermes submenu does with the file under the cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HermesAction {
    /// Opens the filing tab for the folder under the cursor.
    FileOnce,
    /// Opens the dialog of a new source at the folder.
    WatchSource,
    /// The same dialog for a folder that is a source.
    ChangeSource,
    AddTarget,
    ChangeTarget,
    ProcessAgain,
    Exclude,
    Include,
    Inspect,
}

impl HermesAction {
    #[cfg(any(test, feature = "test-support"))]
    pub const ALL: [HermesAction; 9] = [
        HermesAction::FileOnce,
        HermesAction::WatchSource,
        HermesAction::ChangeSource,
        HermesAction::AddTarget,
        HermesAction::ChangeTarget,
        HermesAction::ProcessAgain,
        HermesAction::Exclude,
        HermesAction::Include,
        HermesAction::Inspect,
    ];

    /// Every Hermes entry works on the file or folder under the cursor, whose
    /// path inside an archive is no place Hermes knows.
    pub fn allowed_in_archive(self) -> bool {
        match self {
            HermesAction::FileOnce
            | HermesAction::WatchSource
            | HermesAction::ChangeSource
            | HermesAction::AddTarget
            | HermesAction::ChangeTarget
            | HermesAction::ProcessAgain
            | HermesAction::Exclude
            | HermesAction::Include
            | HermesAction::Inspect => false,
        }
    }

    /// Hermes knows no place on a server either.
    pub fn allowed_on_server(self) -> bool {
        match self {
            HermesAction::FileOnce
            | HermesAction::WatchSource
            | HermesAction::ChangeSource
            | HermesAction::AddTarget
            | HermesAction::ChangeTarget
            | HermesAction::ProcessAgain
            | HermesAction::Exclude
            | HermesAction::Include
            | HermesAction::Inspect => false,
        }
    }

    /// What the menu says next to the entry while it is greyed out.
    pub fn unavailable_note(self) -> Option<Msg> {
        match self {
            HermesAction::WatchSource
            | HermesAction::ChangeSource
            | HermesAction::AddTarget
            | HermesAction::ChangeTarget => Some(Msg::HermesMenuOnlyFolders),
            HermesAction::Inspect => Some(Msg::HermesMenuOnlyReadErrors),
            HermesAction::FileOnce
            | HermesAction::ProcessAgain
            | HermesAction::Exclude
            | HermesAction::Include => None,
        }
    }

    pub fn label(self) -> Msg {
        match self {
            HermesAction::FileOnce => Msg::HermesMenuFileOnce,
            HermesAction::WatchSource => Msg::HermesMenuWatchSource,
            HermesAction::ChangeSource => Msg::HermesMenuChangeSource,
            HermesAction::AddTarget => Msg::HermesMenuAddTarget,
            HermesAction::ChangeTarget => Msg::HermesMenuChangeTarget,
            HermesAction::ProcessAgain => Msg::HermesMenuProcessAgain,
            HermesAction::Exclude => Msg::HermesMenuExclude,
            HermesAction::Include => Msg::HermesMenuInclude,
            HermesAction::Inspect => Msg::HermesMenuInspect,
        }
    }
}

/// How the Hermes entry is built: which of its commands apply to the file.
pub struct HermesMenu<'a> {
    /// The file is excluded, so the menu offers to include it.
    pub excluded: bool,
    /// The folder is a source or a target, so the menu offers to change it.
    pub is_source: bool,
    pub is_target: bool,
    pub is_enabled: &'a dyn Fn(HermesAction) -> bool,
    /// Why an entry is greyed out, for those whose reason is not fixed.
    pub unavailable: &'a dyn Fn(HermesAction) -> Option<Msg>,
}

impl std::fmt::Debug for HermesMenu<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HermesMenu")
            .field("excluded", &self.excluded)
            .field("is_source", &self.is_source)
            .field("is_target", &self.is_target)
            .finish_non_exhaustive()
    }
}

pub fn sub_groups(hermes: &HermesMenu<'_>) -> [Vec<HermesAction>; 4] {
    let either = |applies: bool, then: HermesAction, otherwise: HermesAction| {
        if applies {
            then
        } else {
            otherwise
        }
    };
    [
        vec![HermesAction::FileOnce],
        vec![
            either(
                hermes.is_source,
                HermesAction::ChangeSource,
                HermesAction::WatchSource,
            ),
            either(
                hermes.is_target,
                HermesAction::ChangeTarget,
                HermesAction::AddTarget,
            ),
        ],
        vec![HermesAction::ProcessAgain],
        vec![
            either(
                hermes.excluded,
                HermesAction::Include,
                HermesAction::Exclude,
            ),
            HermesAction::Inspect,
        ],
    ]
}

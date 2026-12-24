//! The page that has the keys, as one value. Every question about the keys of a page is a match
//! over all of them here, so that a new page does not compile until each one is answered.
#![deny(clippy::wildcard_enum_match_arm)]

use crate::app::*;
use ncrs_hermes_ui::{ListKeys, ListMessage};
use ncrs_ui_kit::page::keys::{KeyMode as PageKeyMode, PageKey};
use ncrs_ui_kit::page::list_page::PageMessage;

/// The page that has the keys, each with what its keys depend on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyPage {
    Settings {
        mode: PageKeyMode,
        /// The lists of the settings, while they have the keys.
        list: Option<ListKeys>,
    },
    Monitor {
        mode: PageKeyMode,
        on_drives: bool,
    },
    Viewer {
        /// Tab switches between rendered and source.
        markdown: bool,
    },
    Notes {
        mode: PageKeyMode,
        /// The text has the keys, not a one-line field.
        editing: bool,
    },
    Git {
        id: GitTabId,
        context: ncrs_git_view::KeyContext,
    },
    Repos(PageKeyMode),
    Space(PageKeyMode),
    Mail(ncrs_mail_view::KeyMode),
    Filing(ncrs_filing_view::KeyFacts),
}

impl App {
    /// The page that has the keys; `None` while the panels, a search or the trash have them.
    pub(in crate::app) fn key_page(&self) -> Option<KeyPage> {
        match self.shown_tab {
            // The mailbox lies in a panel until a mail is read on its own page.
            ShownTab::Panels => self
                .mail_owns_side(self.panels.active)
                .then(|| self.mail_key_page())
                .flatten(),
            ShownTab::Mail => self.mail_key_page(),
            ShownTab::Settings => self.settings.page.as_ref().map(|page| KeyPage::Settings {
                mode: page.key_mode(),
                list: self.hermes_list_keys(),
            }),
            ShownTab::Monitor => self.monitor.is_open().then(|| KeyPage::Monitor {
                mode: self.monitor.key_mode(),
                on_drives: self.monitor.drive_list_has_focus(),
            }),
            ShownTab::Viewer => self.viewer.is_open().then(|| KeyPage::Viewer {
                markdown: self.viewer.shows_markdown(),
            }),
            ShownTab::Notes => self.notes.is_open().then(|| KeyPage::Notes {
                mode: self.notes.key_mode(),
                editing: self.notes.editing(),
            }),
            ShownTab::Git(id) => self.git_tabs.get(id).map(|state| KeyPage::Git {
                id,
                context: state.key_context(),
            }),
            ShownTab::Repos => self
                .repos
                .as_ref()
                .map(|state| KeyPage::Repos(state.key_mode())),
            ShownTab::Space => self
                .space
                .as_ref()
                .map(|state| KeyPage::Space(state.key_mode())),
            ShownTab::Filing => ncrs_filing_view::is_open(&self.filing_view)
                .then(|| KeyPage::Filing(ncrs_filing_view::key_facts(&self.filing_view))),
        }
    }

    fn mail_key_page(&self) -> Option<KeyPage> {
        self.mail
            .as_ref()
            .map(|state| KeyPage::Mail(state.key_mode()))
    }

    /// The keys of the list the settings show, while the keyboard is in it.
    pub(in crate::app) fn hermes_list_keys(&self) -> Option<ListKeys> {
        let in_rows = self
            .settings
            .page
            .as_ref()
            .is_some_and(|page| page.focus.area == ncrs_settings::focus::Area::Rows);
        ncrs_hermes_ui::list_keys(&self.hermes)
            .filter(|keys| in_rows || keys.mode != PageKeyMode::List)
    }
}

pub(in crate::app) const fn hermes_list_message(key: PageKey) -> Message {
    Message::HermesList(ListMessage::Page(PageMessage::Key(key)))
}

const fn settings_page_message(key: PageKey) -> Message {
    Message::Settings(SettingsMessage::FocusKey(FocusKey::Page(key)))
}

const fn monitor_page_message(key: PageKey) -> Message {
    Message::Monitor(MonitorMessage::Page(PageMessage::Key(key)))
}

const fn notes_page_message(key: PageKey) -> Message {
    Message::Notes(ncrs_notes::Message::Page(PageMessage::Key(key)))
}

const fn git_page_message(id: GitTabId, key: PageKey) -> Message {
    Message::GitView(id, ncrs_git_view::Message::Key(key))
}

const fn repos_page_message(key: PageKey) -> Message {
    Message::Repos(ncrs_repos::Message::Page(PageMessage::Key(key)))
}

const fn space_page_message(key: PageKey) -> Message {
    Message::Space(ncrs_space_view::Message::Page(PageMessage::Key(key)))
}

const fn mail_page_message(key: PageKey) -> Message {
    Message::Mail(ncrs_mail_view::Message::key(key))
}

const fn filing_page_message(key: PageKey) -> Message {
    Message::FilingView(ncrs_filing_view::Message::Page(PageMessage::Key(key)))
}

/// The key that opens the menu of a row also shuts it.
fn opens_or_shuts_the_menu(mode: PageKeyMode) -> bool {
    matches!(mode, PageKeyMode::List | PageKeyMode::Menu)
}

impl KeyPage {
    /// What a press does on the page. Of the bindings only the ones that reach past a page count.
    pub(in crate::app) fn key(
        &self,
        prompt: &PromptKeyState,
        key: &Key,
        key_modifiers: Modifiers,
        scope: KeyScope,
    ) -> Option<Message> {
        let bound = bound_message(&prompt.keymap, key, key_modifiers, scope);
        match *self {
            Self::Settings { mode, list } => settings_key(mode, list, key, key_modifiers, bound),
            Self::Monitor { mode, on_drives } => {
                monitor_page_key(mode, on_drives, key, key_modifiers, bound)
            }
            Self::Viewer { markdown } => viewer_page_key(markdown, key, key_modifiers, bound),
            Self::Notes { mode, editing } => {
                notes_page_key(mode, editing, key, key_modifiers, bound)
            }
            Self::Git { id, context } => {
                git_page_key(id, context, &prompt.git_keys, key, key_modifiers, bound)
            }
            Self::Repos(mode) => {
                repos_page_key(mode, &prompt.repos_keys, key, key_modifiers, bound)
            }
            Self::Space(mode) => {
                space_page_key(mode, &prompt.space_keys, key, key_modifiers, bound)
            }
            Self::Mail(mode) => mail_page_key(mode, &prompt.mail_keys, key, key_modifiers, bound),
            Self::Filing(facts) => filing_page_key(facts, key, key_modifiers, bound),
        }
    }

    /// Tab asks the widgets whether a text field has the keyboard (`TabInPage`); otherwise it is
    /// a key of the page like any other.
    pub(in crate::app) fn tab_goes_through_the_widgets(&self) -> bool {
        match self {
            Self::Settings { .. } => true,
            Self::Monitor { .. }
            | Self::Repos(_)
            | Self::Viewer { .. }
            | Self::Notes { .. }
            | Self::Git { .. }
            | Self::Space(_)
            | Self::Mail(_)
            | Self::Filing(_) => false,
        }
    }

    /// What Escape does whatever field took it.
    pub fn escape(&self) -> Message {
        const KEY: PageKey = PageKey::Escape;
        match self {
            Self::Settings { .. } => settings_page_message(KEY),
            Self::Monitor { .. } => monitor_page_message(KEY),
            Self::Viewer { .. } => Message::Viewer(ncrs_viewer::Message::Close),
            Self::Notes { .. } => notes_page_message(KEY),
            Self::Git { id, .. } => git_page_message(*id, KEY),
            Self::Repos(_) => repos_page_message(KEY),
            Self::Space(_) => space_page_message(KEY),
            Self::Mail(_) => mail_page_message(KEY),
            Self::Filing(_) => filing_page_message(KEY),
        }
    }

    /// Whether [`Self::escape`] goes before the command line, which may still have the focus.
    pub fn escape_goes_before_the_command_line(&self) -> bool {
        match self {
            Self::Monitor { .. } => true,
            Self::Settings { .. }
            | Self::Viewer { .. }
            | Self::Notes { .. }
            | Self::Git { .. }
            | Self::Repos(_)
            | Self::Space(_)
            | Self::Mail(_)
            | Self::Filing(_) => false,
        }
    }

    /// What a tap of Option sends; `None` where there is no menu to open or shut.
    pub fn menu_key(&self) -> Option<Message> {
        const KEY: PageKey = PageKey::Menu;
        let (takes_it, message) = match self {
            Self::Settings { mode, list } => (
                *mode == PageKeyMode::List
                    && list.is_some_and(|keys| opens_or_shuts_the_menu(keys.mode)),
                hermes_list_message(KEY),
            ),
            Self::Monitor { mode, .. } => {
                (opens_or_shuts_the_menu(*mode), monitor_page_message(KEY))
            }
            Self::Viewer { .. } => return None,
            Self::Notes { mode, .. } => (opens_or_shuts_the_menu(*mode), notes_page_message(KEY)),
            Self::Git { id, context } => (context.takes_menu_key(), git_page_message(*id, KEY)),
            Self::Repos(mode) => (opens_or_shuts_the_menu(*mode), repos_page_message(KEY)),
            Self::Space(mode) => (opens_or_shuts_the_menu(*mode), space_page_message(KEY)),
            Self::Mail(mode) => (opens_or_shuts_the_menu(mode.page), mail_page_message(KEY)),
            Self::Filing(facts) => (
                facts.session && opens_or_shuts_the_menu(facts.mode),
                filing_page_message(KEY),
            ),
        };
        takes_it.then_some(message)
    }

    /// A text field of the page may have the focus. Where this says no and a field took Escape
    /// all the same, the field has given up the keyboard and the page does not answer the key.
    pub fn takes_text(&self) -> bool {
        match self {
            Self::Settings { .. } => true,
            Self::Monitor { mode, .. } | Self::Repos(mode) | Self::Space(mode) => mode.takes_text(),
            Self::Notes { mode, .. } => mode.takes_text(),
            Self::Mail(mode) => mode.page.takes_text(),
            Self::Filing(facts) => facts.mode.takes_text(),
            Self::Git { context, .. } => context.takes_text(),
            Self::Viewer { .. } => false,
        }
    }

    /// What the menu bar enables on the page: nothing that would act on the panels behind it.
    #[cfg(any(target_os = "macos", test))]
    pub(in crate::app) fn menu_availability(&self) -> Availability {
        match self {
            Self::Mail(mode) if mode.form => Availability::Form,
            Self::Mail(_)
            | Self::Settings { .. }
            | Self::Notes { .. }
            | Self::Monitor { .. }
            | Self::Viewer { .. }
            | Self::Git { .. }
            | Self::Repos(_)
            | Self::Space(_)
            | Self::Filing(_) => Availability::PageKeys,
        }
    }
}

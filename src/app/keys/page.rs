//! The page that has the keys, as one value. Every question about the keys of a page is a match
//! over all of them here, so that a new page does not compile until each one is answered.
#![deny(clippy::wildcard_enum_match_arm)]

use crate::app::*;
use crate::messages::SettingsFeature;

/// The page that has the keys, each with what its keys depend on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyPage {
    Settings(SettingsKeyFacts),
    Monitor(MonitorKeyFacts),
    Viewer {
        /// Tab switches between rendered and source.
        markdown: bool,
    },
    Notes {
        mode: ncrs_notes::KeyMode,
        searching: bool,
    },
    Git {
        id: GitTabId,
        context: ncrs_git_view::KeyContext,
    },
    Repos {
        /// The filter has the focus or the clone dialog is up.
        text: bool,
        menu: bool,
    },
    Space(ncrs_space_view::KeyMode),
    Mail(ncrs_mail_view::KeyMode),
    Filing(ncrs_filing_view::KeyFacts),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct SettingsKeyFacts {
    /// The activity page is on show and something waits: Enter follows it.
    pub activity_waits: bool,
    /// The activity page is on show: "/" filters it and Tab switches its view.
    pub activity_open: bool,
    /// The dialog of a report is up: it has keys of its own for the hits.
    pub saved_query_edit: bool,
    /// The read errors page is on show: R reads the file under the cursor again, ⌘C copies its
    /// message and Shift+Right opens every group.
    pub read_errors_open: bool,
    /// The menu of the row of a tag is up: the arrows and Enter are its.
    pub tags_menu: bool,
    /// The Appearance or Index page is on show: Backspace takes the color row under the keyboard
    /// back, or removes the folder row.
    pub backspace_resets_row: bool,
    /// The tags page is on show with no dialog or menu of its own: the menu key opens the menu of
    /// the tag the keyboard is on.
    pub tags_menu_key: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct MonitorKeyFacts {
    /// The filter field has the focus: it types the letters.
    pub filter: bool,
    /// The question before a task is ended is up.
    pub dialog: bool,
    pub menu: bool,
    /// The drive list has the cursor.
    pub drives: bool,
    /// The bar between two areas that has the keys.
    pub bar: Option<ncrs_monitor::Split>,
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
            ShownTab::Settings => self
                .settings
                .page
                .as_ref()
                .map(|page| KeyPage::Settings(self.settings_key_facts(page.feature))),
            ShownTab::Monitor => self.monitor.is_open().then(|| {
                KeyPage::Monitor(MonitorKeyFacts {
                    filter: self.monitor.filter_has_focus(),
                    dialog: self.monitor.dialog_is_open(),
                    menu: self.monitor.menu_is_open(),
                    drives: self.monitor.drive_list_has_focus(),
                    bar: self.monitor.bar_focus,
                })
            }),
            ShownTab::Viewer => self.viewer.is_open().then(|| KeyPage::Viewer {
                markdown: self.viewer.shows_markdown(),
            }),
            ShownTab::Notes => self.notes.is_open().then(|| KeyPage::Notes {
                mode: self.notes.key_mode(),
                searching: self.notes.searching(),
            }),
            ShownTab::Git(id) => self.git_tabs.get(id).map(|state| KeyPage::Git {
                id,
                context: state.key_context(),
            }),
            ShownTab::Repos => self.repos.as_ref().map(|state| KeyPage::Repos {
                text: state.takes_text(),
                menu: state.menu_open(),
            }),
            ShownTab::Space => self.space.as_ref().map(|state| {
                KeyPage::Space(ncrs_space_view::KeyMode {
                    filter_focused: state.filter_focused(),
                    menu_open: state.menu_open(),
                    confirm_open: state.confirm().is_some(),
                })
            }),
            ShownTab::Filing => ncrs_filing_view::is_open(&self.filing_view)
                .then(|| KeyPage::Filing(ncrs_filing_view::key_facts(&self.filing_view))),
        }
    }

    fn mail_key_page(&self) -> Option<KeyPage> {
        self.mail.as_ref().map(|state| {
            let form = state.compose();
            KeyPage::Mail(ncrs_mail_view::KeyMode {
                confirm_open: state.confirm().is_some(),
                move_open: state.move_picker().is_some() || state.filing().is_some(),
                row_menu_open: state.row_menu().is_some(),
                compose_open: form.is_some(),
                draft_ask_open: form.is_some_and(|open| open.ask.is_some()),
                suggestions_open: form.is_some_and(|open| !open.suggestions.is_empty()),
            })
        })
    }

    fn settings_key_facts(&self, feature: SettingsFeature) -> SettingsKeyFacts {
        let hermes_page = self.hermes.open_page();
        let on_activity = hermes_page == Some(HermesPage::Activity);
        let tags = self.hermes.tags.as_ref();
        SettingsKeyFacts {
            activity_waits: on_activity && ncrs_hermes_ui::enter_has_work(&self.hermes),
            activity_open: on_activity && self.hermes.activity.is_some(),
            saved_query_edit: self
                .hermes
                .saved_queries
                .as_ref()
                .is_some_and(ncrs_hermes_ui::saved_queries::SavedQueries::edit_is_open),
            read_errors_open: hermes_page == Some(HermesPage::Inspection),
            tags_menu: tags.is_some_and(|page| page.row_menu().is_some()),
            backspace_resets_row: feature == SettingsFeature::Look
                || feature == SettingsFeature::Index,
            tags_menu_key: feature == SettingsFeature::Tags
                && tags.is_some_and(|page| !page.dialog_is_open() && page.row_menu().is_none()),
        }
    }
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
            Self::Settings(facts) => settings_key(facts, key, key_modifiers, bound),
            Self::Monitor(facts) => monitor_page_key(facts, key, key_modifiers, bound),
            Self::Viewer { markdown } => viewer_page_key(markdown, key, key_modifiers, bound),
            Self::Notes { mode, .. } => notes_page_key(mode, key, key_modifiers, bound),
            Self::Git { id, context } => {
                git_page_key(id, context, &prompt.git_keys, key, key_modifiers, bound)
            }
            Self::Repos { text, menu } => {
                repos_page_key(text, menu, &prompt.repos_keys, key, key_modifiers, bound)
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
            Self::Settings(_) => true,
            Self::Monitor(facts) => !(facts.filter || facts.dialog || facts.menu),
            Self::Repos { text, menu } => !(*text || *menu),
            Self::Viewer { .. }
            | Self::Notes { .. }
            | Self::Git { .. }
            | Self::Space(_)
            | Self::Mail(_)
            | Self::Filing(_) => false,
        }
    }

    /// What Escape does whatever field took it; `None` leaves it to [`Self::key`], which sees it
    /// only when no field did.
    pub fn escape(&self) -> Option<Message> {
        match self {
            Self::Settings(_) => Some(Message::Settings(SettingsMessage::FocusKey(
                FocusKey::Escape,
            ))),
            Self::Monitor(facts) => facts
                .filter
                .then_some(Message::Monitor(MonitorMessage::Escape)),
            Self::Viewer { .. } => None,
            Self::Notes { .. } => Some(Message::Notes(ncrs_notes::Message::Escape)),
            Self::Git { id, .. } => Some(Message::GitView(*id, ncrs_git_view::Message::Escape)),
            Self::Repos { .. } => Some(Message::Repos(ncrs_repos::Message::Escape)),
            Self::Space(_) => Some(Message::Space(ncrs_space_view::Message::Escape)),
            Self::Mail(_) => Some(Message::Mail(ncrs_mail_view::Message::Escape)),
            Self::Filing(facts) => Some(if facts.renaming {
                Message::FilingView(ncrs_filing_view::Message::RenameCancel)
            } else if facts.question || facts.bar {
                // The bar is left through the same message as a question.
                Message::FilingView(ncrs_filing_view::Message::QuestionLeave)
            } else {
                // The plan stays; Escape only goes back to the panels.
                Message::ShowTab(ShownTab::Panels)
            }),
        }
    }

    /// Whether [`Self::escape`] goes before the command line, which may still have the focus.
    pub fn escape_goes_before_the_command_line(&self) -> bool {
        match self {
            Self::Monitor(_) => true,
            Self::Settings(_)
            | Self::Viewer { .. }
            | Self::Notes { .. }
            | Self::Git { .. }
            | Self::Repos { .. }
            | Self::Space(_)
            | Self::Mail(_)
            | Self::Filing(_) => false,
        }
    }

    /// What a tap of Option sends; `None` where it opens nothing.
    pub fn menu_key(&self) -> Option<Message> {
        match self {
            Self::Settings(facts) => facts.tags_menu_key.then_some(Message::OpenTagsRowMenu),
            Self::Monitor(facts) => {
                (!facts.filter).then_some(Message::Monitor(MonitorMessage::MenuKey))
            }
            Self::Viewer { .. } | Self::Filing(_) => None,
            Self::Notes { mode, searching } => (*mode == ncrs_notes::KeyMode::Tree && !searching)
                .then_some(Message::Notes(ncrs_notes::Message::OpenMenuKey)),
            Self::Git { id, context } => context
                .takes_menu_key()
                .then_some(Message::GitView(*id, ncrs_git_view::Message::OpenMenuKey)),
            Self::Repos { text, menu } => {
                (!(*text || *menu)).then_some(Message::Repos(ncrs_repos::Message::OpenMenuKey))
            }
            Self::Space(mode) => (!(mode.filter_focused || mode.menu_open || mode.confirm_open))
                .then_some(Message::Space(ncrs_space_view::Message::OpenMenuKey)),
            Self::Mail(mode) => {
                (!(mode.confirm_open || mode.move_open || mode.compose_open || mode.row_menu_open))
                    .then_some(Message::Mail(ncrs_mail_view::Message::OpenMenuKey))
            }
        }
    }

    /// Whether [`Self::menu_key`] counts also while a field or a search of the panels behind the
    /// page is still open.
    pub fn menu_key_ignores_the_panels(&self) -> bool {
        match self {
            Self::Settings(_) => true,
            Self::Monitor(_)
            | Self::Viewer { .. }
            | Self::Notes { .. }
            | Self::Git { .. }
            | Self::Repos { .. }
            | Self::Space(_)
            | Self::Mail(_)
            | Self::Filing(_) => false,
        }
    }

    /// Whether the page keeps a tap of Option from the panels also under a dialog.
    pub fn stops_the_tap_under_a_dialog(&self) -> bool {
        match self {
            Self::Monitor(_) | Self::Viewer { .. } => true,
            Self::Settings(_)
            | Self::Notes { .. }
            | Self::Git { .. }
            | Self::Repos { .. }
            | Self::Space(_)
            | Self::Mail(_)
            | Self::Filing(_) => false,
        }
    }

    /// A text field of the page may have the focus.
    pub(in crate::app) fn takes_text(&self) -> bool {
        match self {
            Self::Settings(_) | Self::Notes { .. } => true,
            Self::Monitor(facts) => facts.filter,
            Self::Repos { text, .. } => *text,
            Self::Space(mode) => mode.filter_focused,
            Self::Filing(facts) => facts.renaming,
            Self::Viewer { .. } | Self::Git { .. } | Self::Mail(_) => false,
        }
    }

    /// What the menu bar enables on the page; `None` where it is the same as over the panels.
    #[cfg(any(target_os = "macos", test))]
    pub(in crate::app) fn menu_availability(&self) -> Option<Availability> {
        match self {
            Self::Mail(mode) if mode.compose_open => Some(Availability::Form),
            Self::Mail(_) | Self::Settings(_) | Self::Notes { .. } => Some(Availability::PageKeys),
            Self::Monitor(_)
            | Self::Viewer { .. }
            | Self::Git { .. }
            | Self::Repos { .. }
            | Self::Space(_)
            | Self::Filing(_) => None,
        }
    }
}

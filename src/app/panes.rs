//! The sizes the user dragged panes to, the same for every tab.

use ncrs_config::git_view::GitViewSettings;
use ncrs_config::panes::{PaneKey, PaneSizes};
use ncrs_settings::message::SettingChange;

use crate::app::*;

/// What is on its way to the config. A held arrow changes a size many times a second: with one
/// write at a time, and the newest state after it, an older size never ends up last in the file.
#[derive(Debug, Default)]
pub struct ViewWrites {
    panes: Option<PaneSizes>,
    git_view: Option<GitViewSettings>,
}

impl App {
    /// The size saved for `pane`: `[panes]`, else the width an older version
    /// saved in `[git_view]`; `None` where the standard size holds.
    pub(in crate::app) fn saved_pane_size(&self, pane: PaneKey) -> Option<u16> {
        self.pane_sizes
            .get(pane)
            .or_else(|| self.git_view_settings.legacy_pane(pane))
    }

    /// Takes the size of `pane` at once and writes it to `[panes]`; `None`
    /// brings back the standard size. The width an older version saved is
    /// dropped with it, or it would come back after a reset.
    pub(in crate::app) fn save_pane_size(
        &mut self,
        pane: PaneKey,
        size: Option<u16>,
    ) -> Task<Message> {
        let sizes = self.pane_sizes.with(pane, size);
        let view = self.git_view_settings.without_legacy_pane(pane);
        let saved_view = self.save_git_view(view);
        if sizes == self.pane_sizes {
            return saved_view;
        }
        self.pane_sizes = sizes;
        Task::batch([saved_view, self.write_panes()])
    }

    fn write_panes(&mut self) -> Task<Message> {
        if self.config_path.is_none() || self.view_writes.panes.is_some() {
            return Task::none();
        }
        let sizes = self.pane_sizes.clone();
        self.view_writes.panes = Some(sizes.clone());
        self.update_settings(SettingsMessage::Change(SettingChange::Panes(sizes)))
    }

    pub(in crate::app) fn write_git_view(&mut self) -> Task<Message> {
        if self.config_path.is_none() || self.view_writes.git_view.is_some() {
            return Task::none();
        }
        let settings = self.git_view_settings.clone();
        self.view_writes.git_view = Some(settings.clone());
        self.update_settings(SettingsMessage::Change(SettingChange::GitView(settings)))
    }

    /// The write of `change` ended, well or not: what was set since then is written now.
    pub(in crate::app) fn view_write_ended(&mut self, change: &SettingChange) -> Task<Message> {
        match change {
            SettingChange::Panes(_) => match self.view_writes.panes.take() {
                Some(written) if written != self.pane_sizes => self.write_panes(),
                _ => Task::none(),
            },
            SettingChange::GitView(_) => match self.view_writes.git_view.take() {
                Some(written) if written != self.git_view_settings => self.write_git_view(),
                _ => Task::none(),
            },
            _ => Task::none(),
        }
    }
}

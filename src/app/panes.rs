//! The sizes the user dragged panes to, the same for every tab.

use ncrs_config::panes::PaneKey;

use crate::app::*;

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
        self.pane_sizes = sizes.clone();
        if self.config_path.is_none() {
            return saved_view;
        }
        let saved = self.update_settings(ncrs_settings::message::SettingsMessage::Change(
            ncrs_settings::message::SettingChange::Panes(sizes),
        ));
        Task::batch([saved_view, saved])
    }
}

//! What the state changes and the drawing of the pages read from the app.

use std::path::Path;

use iced::Size;
use ncrs_config::file_list_tags::FileListTags;
use ncrs_config::palette::ThemePreset;
use ncrs_hermes_ui::ctx::PanelFacts;
use ncrs_hermes_ui::{Bin, Ctx, ViewCtx};
use ncrs_i18n::Language;
use ncrs_index::Kinds;

pub fn with_ctx<R>(lang: Language, step: impl FnOnce(&Ctx<'_>) -> R) -> R {
    let kinds = Kinds::default();
    let tags = FileListTags::default();
    let palette = ThemePreset::Cosmic.palette();
    let home = Path::new("/home/anna");
    let panel = |side| PanelFacts {
        side,
        directory: home,
        request_id: 0,
        readable: true,
        visible: Vec::new(),
    };
    step(&Ctx {
        lang,
        kinds: &kinds,
        file_list_tags: &tags,
        start_over_dialog_open: false,
        hermes_is_restarting: false,
        search_open: false,
        jobs_busy: false,
        watching_allowed: true,
        trash: Bin(ncrs_fs::system_trash(None)),
        filing_tab_source: None,
        config_path: None,
        mail_accounts: &[],
        mail_server: None,
        home,
        filing_status_shortcut: None,
        active_panel_path: home,
        other_panel_path: home,
        now: std::time::SystemTime::now(),
        panels: [
            panel(ncrs_core::PanelSide::Left),
            panel(ncrs_core::PanelSide::Right),
        ],
        cursor_row: None,
        overlay_open: false,
        action_sources: Vec::new(),
        mail_folders: Vec::new(),
        view: ViewCtx {
            lang,
            palette: &palette,
            window_size: Size::new(1740.0, 1130.0),
            file_list_tags: &tags,
            jobs_busy: false,
            ai_download: None,
            home,
            ocr_models_present: false,
            system_reads_scans: false,
        },
    })
}

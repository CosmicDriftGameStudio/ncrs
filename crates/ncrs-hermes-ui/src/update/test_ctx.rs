//! What the state changes read from the app, for the tests of this module.

use std::path::Path;

use ncrs_config::file_list_tags::FileListTags;
use ncrs_config::palette::Palette;
use ncrs_core::PanelSide;
use ncrs_i18n::Language;
use ncrs_index::Kinds;

use crate::ctx::{Bin, Ctx, PanelFacts};
use crate::view::ViewCtx;

/// The facts that differ from test to test.
#[derive(Default)]
pub struct CtxFacts<'a> {
    pub config_path: Option<&'a Path>,
    pub filing_tab_source: Option<&'a Path>,
    pub jobs_busy: bool,
}

pub fn with_ctx<R>(facts: CtxFacts<'_>, step: impl FnOnce(&Ctx<'_>) -> R) -> R {
    let kinds = Kinds::default();
    let tags = FileListTags::default();
    let palette = Palette::default();
    let nowhere = Path::new("/nowhere");
    let panel = |side| PanelFacts {
        side,
        directory: nowhere,
        request_id: 0,
        readable: true,
        visible: Vec::new(),
    };
    step(&Ctx {
        lang: Language::English,
        kinds: &kinds,
        file_list_tags: &tags,
        start_over_dialog_open: false,
        hermes_is_restarting: false,
        search_open: false,
        jobs_busy: facts.jobs_busy,
        watching_allowed: true,
        trash: Bin(ncrs_fs::system_trash(None)),
        filing_tab_source: facts.filing_tab_source,
        config_path: facts.config_path,
        mail_accounts: &[],
        mail_server: None,
        home: nowhere,
        filing_status_shortcut: None,
        active_panel_path: nowhere,
        other_panel_path: nowhere,
        now: std::time::SystemTime::now(),
        panels: [panel(PanelSide::Left), panel(PanelSide::Right)],
        cursor_row: None,
        overlay_open: false,
        action_sources: Vec::new(),
        mail_folders: Vec::new(),
        view: ViewCtx {
            lang: Language::English,
            palette: &palette,
            window_size: iced::Size::new(1740.0, 1130.0),
            file_list_tags: &tags,
            jobs_busy: false,
            ai_download: None,
            home: nowhere,
            ocr_models_present: false,
            system_reads_scans: false,
        },
    })
}

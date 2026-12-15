//! What the tests of several flows share.

use std::path::PathBuf;
use std::sync::Arc;

use ncrs_core::PanelSide;
use ncrs_fs as fs;
use ncrs_fs::remote::session::Pool;
use ncrs_fs::remote::KnownHostsFiles;
use ncrs_i18n::Language;

use crate::ctx::FlowCtx;

/// Runs `step` with a context of two empty local panels.
pub fn with_ctx<R>(jobs_busy: bool, step: impl FnOnce(&FlowCtx<'_>) -> R) -> R {
    let trash = fs::system_trash(None);
    let sandbox = fs::SandboxAccess::inactive();
    let remote = Arc::new(Pool::over_tcp(KnownHostsFiles::default()));
    step(&FlowCtx {
        lang: Language::default(),
        trash: &trash,
        trash_rows: 10,
        jobs_busy,
        start_blocked: false,
        transfer_dialog_open: false,
        has_job_error: false,
        sandbox: &sandbox,
        source_side: PanelSide::Left,
        left_archive: None,
        right_archive: None,
        left_server: None,
        right_server: None,
        left_folder: PathBuf::new(),
        right_folder: PathBuf::new(),
        remote: &remote,
        permanent_delete_key: None,
        restore_last_key: None,
        index: None,
        model: None,
    })
}

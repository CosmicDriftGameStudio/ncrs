//! The question about many documents without text, put by the button: a yes that queues nothing
//! says so.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    clippy::indexing_slicing,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

use std::path::{Path, PathBuf};

use ncrs_config::file_list_tags::FileListTags;
use ncrs_hermes_ui::message::HermesFileMessage;
use ncrs_hermes_ui::update::update;
use ncrs_hermes_ui::{Action, Bin, Ctx, Hermes, Message};
use ncrs_i18n::{Language, Msg};
use ncrs_index::Kinds;

fn with_ctx<R>(step: impl FnOnce(&Ctx<'_>) -> R) -> R {
    let kinds = Kinds::default();
    let tags = FileListTags::default();
    let nowhere = Path::new("/nowhere");
    let panel = |side| ncrs_hermes_ui::ctx::PanelFacts {
        side,
        directory: nowhere,
        request_id: 0,
        readable: true,
        visible: Vec::new(),
    };
    let ctx = Ctx {
        lang: Language::English,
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
        home: nowhere,
        filing_status_shortcut: None,
        active_panel_path: nowhere,
        other_panel_path: nowhere,
        now: std::time::SystemTime::now(),
        panels: [
            panel(ncrs_core::PanelSide::Left),
            panel(ncrs_core::PanelSide::Right),
        ],
        cursor_row: None,
        overlay_open: false,
        action_sources: Vec::new(),
        mail_folders: Vec::new(),
    };
    step(&ctx)
}

fn many_documents() -> Vec<PathBuf> {
    (0..201)
        .map(|number| PathBuf::from(format!("/Scans/{number}.pdf")))
        .collect()
}

#[test]
fn a_yes_to_the_button_question_that_queues_nothing_says_so() {
    with_ctx(|ctx| {
        let mut hermes = Hermes::default();
        let message = Message::HermesFile(HermesFileMessage::TextlessFoundOnRequest(Ok(
            many_documents(),
        )));
        update(&mut hermes, message, ctx);
        assert_eq!(hermes.confirm_again.len(), 1, "the question is up");

        let (_, actions) = update(
            &mut hermes,
            Message::HermesFile(HermesFileMessage::ConfirmProcessAgain),
            ctx,
        )
        .unwrap();
        let none_queued = ctx.lang.text(Msg::StatusHermesTextlessNoneQueued);
        assert!(
            actions
                .iter()
                .any(|action| matches!(action, Action::ShowNotice(text) if text == none_queued)),
            "{actions:?}"
        );
    });
}

#[test]
fn a_yes_to_the_start_question_that_queues_nothing_stays_silent() {
    with_ctx(|ctx| {
        let mut hermes = Hermes::default();
        update(
            &mut hermes,
            Message::HermesFile(HermesFileMessage::TextlessFound(Ok(many_documents()))),
            ctx,
        );
        let (_, actions) = update(
            &mut hermes,
            Message::HermesFile(HermesFileMessage::ConfirmProcessAgain),
            ctx,
        )
        .unwrap();
        assert!(
            !actions
                .iter()
                .any(|action| matches!(action, Action::ShowNotice(_))),
            "{actions:?}"
        );
    });
}

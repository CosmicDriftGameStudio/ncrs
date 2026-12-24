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

mod support;

use std::path::PathBuf;

use ncrs_hermes_ui::message::HermesFileMessage;
use ncrs_hermes_ui::update::update;
use ncrs_hermes_ui::{Action, Ctx, Hermes, Message};
use ncrs_i18n::{Language, Msg};

fn with_ctx<R>(step: impl FnOnce(&Ctx<'_>) -> R) -> R {
    support::with_ctx(Language::English, step)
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

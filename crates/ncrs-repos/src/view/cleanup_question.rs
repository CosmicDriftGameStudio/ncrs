//! The question before the clean-up deletes: what goes, and in bold what undo does not bring back.

use iced::Element;
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::confirm::{confirm_dialog, Confirm, ConfirmButton};
use ncrs_ui_kit::frame::DialogSize;
use ncrs_ui_kit::kit::Tone;

use crate::cleanup::{Cleanup, CleanupMessage};
use crate::ctx::ViewCtx;
use crate::message::{Message, Ui};
use crate::state::State;

const ESCAPE_KEY: &str = "Esc";

/// How many of one thing, in words; none for zero.
fn counted(count: usize, one: Msg, many: Msg, lang: Language) -> Option<String> {
    match count {
        0 => None,
        1 => Some(lang.text(one).to_owned()),
        _ => Some(fill_template(
            lang.text(many),
            &[("{count}", &count.to_string())],
        )),
    }
}

/// Branches, worktrees and the branches on the server that go with them.
fn going(cleanup: &Cleanup) -> (usize, usize, usize) {
    let (mut branches, mut worktrees, mut on_server) = (0, 0, 0);
    for repo in cleanup.offering() {
        let Some(plan) = cleanup.plan_for(repo) else {
            continue;
        };
        branches += plan.branches.len();
        worktrees += plan.worktrees.len();
        if plan.delete_remote {
            // A worktree takes its branch along, on the server too.
            on_server += plan
                .worktrees
                .iter()
                .map(|worktree| &worktree.branch)
                .chain(&plan.branches)
                .filter(|branch| branch.remote_tip.is_some())
                .count();
        }
    }
    (branches, worktrees, on_server)
}

pub(in crate::view) fn cleanup_question<'a>(
    state: &'a State,
    ctx: ViewCtx<'a>,
) -> Option<Element<'a, Message>> {
    let cleanup = state.cleanup.as_ref()?;
    let question = cleanup.question?;
    let lang = ctx.lang;
    let (branches, worktrees, on_server) = going(cleanup);
    let (entries, repos) = cleanup.ticked();
    let numbers = [
        ("{count}", &*entries.to_string()),
        ("{repos}", &*repos.to_string()),
    ];
    let branches_text = counted(
        branches,
        Msg::CleanupAskBranchOne,
        Msg::CleanupAskBranches,
        lang,
    );
    let worktrees_text = counted(
        worktrees,
        Msg::CleanupAskWorktreeOne,
        Msg::CleanupAskWorktrees,
        lang,
    );
    let what = match (branches_text, worktrees_text) {
        (Some(one), Some(other)) => fill_template(
            lang.text(Msg::CleanupAskBoth),
            &[("{branches}", &one), ("{worktrees}", &other)],
        ),
        (one, other) => one.or(other).unwrap_or_default(),
    };
    let lasting: Vec<String> = [
        counted(
            worktrees,
            Msg::CleanupAskNoteWorktree,
            Msg::CleanupAskNoteWorktrees,
            lang,
        ),
        counted(
            on_server,
            Msg::CleanupAskNoteRemoteOne,
            Msg::CleanupAskNoteRemote,
            lang,
        ),
    ]
    .into_iter()
    .flatten()
    .collect();
    let title = if repos == 1 {
        Msg::CleanupAskTitle
    } else {
        Msg::ReposCleanupAskTitle
    };
    let answer = |yes| Message::Ui(Ui::Cleanup(CleanupMessage::Answered(yes)));
    Some(confirm_dialog(
        Confirm {
            title: fill_template(lang.text(title), &numbers),
            body: format!(
                "{} {}",
                fill_template(lang.text(Msg::CleanupAskBody), &[("{what}", &what)]),
                lang.text(Msg::ReposCleanupUndoHint)
            ),
            note: (!lasting.is_empty()).then(|| lasting.join(" ")),
            list: None,
            cancel: ConfirmButton {
                label: lang.text(Msg::GitViewDialogCancel),
                key: Some(ESCAPE_KEY.to_owned()),
            },
            confirm: ConfirmButton {
                label: &cleanup.confirm_label,
                key: None,
            },
            tone: Tone::Danger,
            focus: question.focus(),
            on_cancel: answer(false),
            on_confirm: answer(true),
            window: ctx.window,
            lang,
            size: DialogSize::Medium,
            hint: None,
        },
        ctx.palette,
    ))
}

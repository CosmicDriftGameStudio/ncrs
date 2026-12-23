//! The question before a clean-up deletes branches and worktrees: what goes, and in bold what
//! undo does not bring back.

use iced::{Element, Size};
use ncrs_i18n::{fill_template, Language, Msg};

use crate::confirm::{confirm_dialog, Confirm, ConfirmButton, ConfirmFocus};
use crate::frame::DialogSize;
use crate::kit::Tone;
use crate::palette::Palette;

/// How much goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CleanupNumbers {
    pub repos: usize,
    pub branches: usize,
    pub worktrees: usize,
    /// Branches on the server, also those of the worktrees.
    pub on_server: usize,
}

/// How many of one thing, in words; none for zero.
fn counted(count: usize, one: Msg, many: Msg, lang: Language) -> Option<String> {
    let number = count.to_string();
    let text = lang.text(if count == 1 { one } else { many });
    (count > 0).then(|| fill_template(text, &[("{count}", &number)]))
}

/// `on_answer` is what Cancel and the red button send.
pub fn cleanup_question<'a, M: Clone + 'a>(
    goes: CleanupNumbers,
    focus: ConfirmFocus,
    on_answer: impl Fn(bool) -> M,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Element<'a, M> {
    let say = |count, one, many| counted(count, one, many, lang);
    let what = match (
        say(
            goes.branches,
            Msg::CleanupAskBranchOne,
            Msg::CleanupAskBranches,
        ),
        say(
            goes.worktrees,
            Msg::CleanupAskWorktreeOne,
            Msg::CleanupAskWorktrees,
        ),
    ) {
        (Some(branches), Some(worktrees)) => fill_template(
            lang.text(Msg::CleanupAskBoth),
            &[("{branches}", &branches), ("{worktrees}", &worktrees)],
        ),
        (branches, worktrees) => branches.or(worktrees).unwrap_or_default(),
    };
    let lasting: Vec<String> = [
        say(
            goes.worktrees,
            Msg::CleanupAskNoteWorktree,
            Msg::CleanupAskNoteWorktrees,
        ),
        say(
            goes.on_server,
            Msg::CleanupAskNoteRemoteOne,
            Msg::CleanupAskNoteRemote,
        ),
    ]
    .into_iter()
    .flatten()
    .collect();
    let (title, confirm) = if goes.repos == 1 {
        (Msg::CleanupAskTitle, Msg::GitViewCleanupConfirm)
    } else {
        (Msg::ReposCleanupAskTitle, Msg::ReposCleanupConfirm)
    };
    let entries = (goes.branches + goes.worktrees).to_string();
    let repos = goes.repos.to_string();
    let filled = |text| {
        fill_template(
            lang.text(text),
            &[("{count}", &entries), ("{repos}", &repos)],
        )
    };
    confirm_dialog(
        Confirm {
            title: filled(title),
            body: format!(
                "{} {}",
                fill_template(lang.text(Msg::CleanupAskBody), &[("{what}", &what)]),
                lang.text(Msg::ReposCleanupUndoHint)
            ),
            note: (!lasting.is_empty()).then(|| lasting.join(" ")),
            list: None,
            cancel: ConfirmButton::new(
                lang.text(Msg::GitViewDialogCancel),
                Some(lang.text(Msg::SpaceKeyNameEscape)),
            ),
            confirm: ConfirmButton::new(
                filled(confirm),
                (focus == ConfirmFocus::Confirm).then_some("\u{21b5}"),
            ),
            tone: Tone::Danger,
            focus,
            on_cancel: on_answer(false),
            on_confirm: on_answer(true),
            window,
            lang,
            size: DialogSize::Medium,
            hint: None,
        },
        palette,
    )
}

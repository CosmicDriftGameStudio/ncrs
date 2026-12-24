//! What lies over the Git tab: the dialogs, the one for a new branch
//! and the notice about a push or login that failed.

use iced::widget::{column, Space, Stack};
use iced::Element;
use ncrs_git::PullStrategy;
use ncrs_i18n::{fill_template, Msg};
use ncrs_ui_kit::action_rows::{banner, BannerTone};
use ncrs_ui_kit::confirm::{confirm_dialog, Confirm, ConfirmButton, ConfirmFocus};
use ncrs_ui_kit::frame::{DialogSize, EnterKey, Frame};
use ncrs_ui_kit::kit::{
    button, dim, error_line, labelled_checkbox, paragraph, radio_choice, scrim, text_field, Check,
    Tone, ENTER_KEY,
};
use ncrs_ui_kit::page::question::Question as Buttons;
use ncrs_ui_kit::popup_menu::{popup_layer, RightPress};
use ncrs_ui_kit::theme::{size, spacing};

use crate::actions::{Dialog, IgnoreChoice, NewBranch, Notice, Question, RenameBranch};
use crate::cleanup::Phase;
use crate::ctx::ViewCtx;
use crate::message::Message;
use crate::notice::not_restored_text;
use crate::state::State;

pub const NAME_ID: &str = "git-new-branch-name";
pub const RENAME_ID: &str = "git-rename-branch-name";

fn new_branch_dialog<'a>(draft: &'a NewBranch, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let lang = ctx.lang;
    let mut name_field = column![
        paragraph(lang.text(Msg::GitViewNewBranchName), palette),
        text_field(
            lang.text(Msg::GitViewNewBranchNamePlaceholder),
            &draft.name,
            NAME_ID,
            Some(Message::NewBranchNameChanged),
            Message::CreateBranch,
            palette,
        ),
    ]
    .spacing(spacing::XS);
    if let Some(problem) = &draft.problem {
        name_field = name_field.push(error_line(problem.as_str(), palette));
    }
    let content = column![
        name_field,
        dim(
            fill_template(
                lang.text(Msg::GitViewNewBranchFrom),
                &[("{from}", &draft.from)],
            ),
            palette,
        ),
        labelled_checkbox(
            if draft.checkout {
                Check::On
            } else {
                Check::Off
            },
            Some(Message::ToggleNewBranchCheckout),
            Some(lang.text(Msg::GitViewNewBranchCheckout)),
            palette,
        ),
    ]
    .spacing(spacing::M);
    Frame::new(
        lang.text(Msg::GitViewNewBranchTitle),
        content,
        DialogSize::Medium,
        ctx.window,
        lang,
        palette,
    )
    .ask(
        Msg::GitViewDialogCancel,
        Message::CloseDialog,
        (
            lang.text(Msg::GitViewNewBranchCreate),
            draft.problem.is_none().then_some(Message::CreateBranch),
            Tone::Primary,
        ),
        EnterKey::Cap,
    )
    .into_element()
}

/// What a question shows besides its two buttons.
pub(in crate::view) struct Asked<'a> {
    pub title: String,
    pub body: String,
    /// The rows to choose from, where the question has them.
    pub list: Option<Element<'a, Message>>,
    pub confirm: &'a str,
    pub tone: Tone,
}

pub(in crate::view) fn asking<'a>(
    asked: Asked<'a>,
    buttons: Buttons,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    let lang = ctx.lang;
    let focus = buttons.focus();
    confirm_dialog(
        Confirm {
            title: asked.title,
            body: asked.body,
            note: None,
            list: asked.list,
            cancel: ConfirmButton::new(
                lang.text(Msg::GitViewDialogCancel),
                Some(lang.text(Msg::SpaceKeyNameEscape)),
            ),
            confirm: ConfirmButton::new(
                asked.confirm,
                (focus == ConfirmFocus::Confirm).then_some(ENTER_KEY),
            ),
            tone: asked.tone,
            focus,
            on_cancel: Message::CloseDialog,
            on_confirm: Message::ConfirmDialog,
            window: ctx.window,
            lang,
            size: DialogSize::Medium,
            hint: None,
        },
        ctx.palette,
    )
}

fn ignore_dialog<'a>(
    path: &str,
    folder: Option<&str>,
    extension: Option<&str>,
    chosen: IgnoreChoice,
    buttons: Buttons,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    let lang = ctx.lang;
    let choice = |label: String, which: IgnoreChoice| {
        radio_choice(
            &label,
            chosen == which,
            Message::IgnoreChoiceChanged(which),
            ctx.palette,
        )
    };
    let mut rows = column![choice(
        fill_template(lang.text(Msg::GitViewIgnoreFile), &[("{path}", path)]),
        IgnoreChoice::File,
    )]
    .spacing(spacing::XS);
    if let Some(directory) = folder {
        rows = rows.push(choice(
            fill_template(
                lang.text(Msg::GitViewIgnoreFolder),
                &[("{folder}", directory)],
            ),
            IgnoreChoice::Folder,
        ));
    }
    if let Some(ending) = extension {
        rows = rows.push(choice(
            fill_template(lang.text(Msg::GitViewIgnoreExtension), &[("{ext}", ending)]),
            IgnoreChoice::Extension,
        ));
    }
    asking(
        Asked {
            title: lang.text(Msg::GitViewIgnoreTitle).to_owned(),
            body: String::new(),
            list: Some(rows.into()),
            confirm: lang.text(Msg::GitViewIgnoreConfirm),
            tone: Tone::Primary,
        },
        buttons,
        ctx,
    )
}

/// What the question about the marked branches says: the ones that go, and the ones left out.
fn deleting_text(names: &[String], skipped: &[String], ctx: ViewCtx<'_>) -> String {
    let mut text = fill_template(
        ctx.lang.text(Msg::GitViewAskDeleteBranchesText),
        &[
            ("{count}", &names.len().to_string()),
            ("{names}", &names.join(", ")),
        ],
    );
    if !skipped.is_empty() {
        text.push_str("\n\n");
        text.push_str(&fill_template(
            ctx.lang.text(Msg::GitViewAskDeleteBranchesSkipped),
            &[("{names}", &skipped.join(", "))],
        ));
    }
    text
}

fn question_dialog<'a>(
    question: &'a Question,
    buttons: Buttons,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    let lang = ctx.lang;
    let (title, text, button_label) = match question {
        Question::DiscardFile { path } => (
            Msg::GitViewAskDiscardFileTitle,
            fill_template(
                lang.text(Msg::GitViewAskDiscardFileText),
                &[("{name}", path)],
            ),
            Msg::GitViewAskDiscardButton,
        ),
        Question::DiscardAll { count } => (
            Msg::GitViewAskDiscardAllTitle,
            fill_template(
                lang.text(Msg::GitViewAskDiscardAllText),
                &[("{count}", &count.to_string())],
            ),
            Msg::GitViewAskDiscardButton,
        ),
        Question::DeleteBranch { name } => (
            Msg::GitViewAskDeleteBranchTitle,
            fill_template(
                lang.text(Msg::GitViewAskDeleteBranchText),
                &[("{name}", name)],
            ),
            Msg::GitViewAskDeleteButton,
        ),
        Question::DeleteBranches { names, skipped } => (
            Msg::GitViewAskDeleteBranchesTitle,
            deleting_text(names, skipped, ctx),
            Msg::GitViewAskDeleteButton,
        ),
        Question::DeleteOnRemote { remote, branch, .. } => (
            Msg::GitViewAskDeleteRemoteTitle,
            fill_template(
                lang.text(Msg::GitViewAskDeleteRemoteText),
                &[("{branch}", branch), ("{remote}", remote)],
            ),
            Msg::GitViewAskDeleteButton,
        ),
        Question::Ignore {
            path,
            folder,
            extension,
            chosen,
        } => {
            return ignore_dialog(
                path,
                folder.as_deref(),
                extension.as_deref(),
                *chosen,
                buttons,
                ctx,
            );
        }
        Question::ResetHard { .. } => {
            return super::commit_menu::reset_dialog(question, buttons, ctx)
        }
        Question::ForcePush { plan } => {
            return super::sync_menu::force_push_dialog(plan, buttons, ctx)
        }
        Question::RemoveWorktree {
            path,
            ignored_files,
        } => {
            let mut text = fill_template(
                lang.text(Msg::GitViewAskRemoveWorktreeText),
                &[("{name}", &path.display().to_string())],
            );
            if !ignored_files.is_empty() {
                let files = ncrs_ui_kit::check_rows::named_files(ignored_files, lang);
                text.push(' ');
                text.push_str(&fill_template(
                    lang.text(Msg::GitViewAskRemoveWorktreeIgnored),
                    &[("{files}", &files)],
                ));
            }
            (
                Msg::GitViewAskRemoveWorktreeTitle,
                text,
                Msg::GitViewAskDeleteButton,
            )
        }
        Question::DropStash { message, .. } => (
            Msg::GitViewAskDropStashTitle,
            fill_template(
                lang.text(Msg::GitViewAskDropStashText),
                &[("{name}", message)],
            ),
            Msg::GitViewAskDeleteButton,
        ),
    };
    asking(
        Asked {
            title: lang.text(title).to_owned(),
            body: text,
            list: None,
            confirm: lang.text(button_label),
            tone: Tone::Danger,
        },
        buttons,
        ctx,
    )
}

fn rename_dialog<'a>(rename: &'a RenameBranch, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let lang = ctx.lang;
    let content = column![
        paragraph(lang.text(Msg::GitViewRenameLabel), palette),
        text_field(
            "",
            &rename.name,
            RENAME_ID,
            Some(Message::RenameNameChanged),
            Message::ConfirmDialog,
            palette,
        ),
    ]
    .spacing(spacing::XS);
    let changed = !rename.name.trim().is_empty() && rename.name.trim() != rename.from;
    Frame::new(
        lang.text(Msg::GitViewRenameTitle),
        content,
        DialogSize::Medium,
        ctx.window,
        lang,
        palette,
    )
    .ask(
        Msg::GitViewDialogCancel,
        Message::CloseDialog,
        (
            lang.text(Msg::GitViewRenameButton),
            changed.then_some(Message::ConfirmDialog),
            Tone::Primary,
        ),
        EnterKey::Cap,
    )
    .into_element()
}

pub fn notice_banner<'a>(notice: &'a Notice, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let lang = ctx.lang;
    let (headline, text, details, actions) = match notice {
        Notice::PushRejected { branch, behind } => (
            lang.text(Msg::GitViewPushRejected).to_owned(),
            fill_template(
                lang.text(Msg::GitViewPushRejectedText),
                &[("{branch}", branch), ("{count}", &behind.to_string())],
            ),
            None,
            vec![button(
                lang.text(Msg::GitViewPushRejectedAction),
                Some(Message::PullFirst),
                Tone::Primary,
                palette,
            )],
        ),
        Notice::AuthFailed {
            remote,
            output,
            details_open,
        } => (
            fill_template(lang.text(Msg::GitViewAuthFailed), &[("{remote}", remote)]),
            lang.text(Msg::GitViewAuthFailedText).to_owned(),
            details_open.then(|| output.clone()),
            vec![
                button(
                    lang.text(Msg::GitViewNoticeDetails),
                    Some(Message::ToggleNoticeDetails),
                    Tone::Secondary,
                    palette,
                ),
                button(
                    lang.text(Msg::GitViewAuthFailedRetry),
                    Some(Message::Retry),
                    Tone::Primary,
                    palette,
                ),
            ],
        ),
        Notice::NetworkFailed {
            output,
            details_open,
        } => (
            lang.text(Msg::GitViewNetworkFailed).to_owned(),
            lang.text(Msg::GitViewNetworkFailedText).to_owned(),
            details_open.then(|| output.clone()),
            vec![
                button(
                    lang.text(Msg::GitViewNoticeDetails),
                    Some(Message::ToggleNoticeDetails),
                    Tone::Secondary,
                    palette,
                ),
                button(
                    lang.text(Msg::GitViewAuthFailedRetry),
                    Some(Message::Retry),
                    Tone::Primary,
                    palette,
                ),
            ],
        ),
        Notice::BranchNotMerged { branch } => (
            lang.text(Msg::GitViewBranchNotMerged).to_owned(),
            fill_template(
                lang.text(Msg::GitViewBranchNotMergedText),
                &[("{branch}", branch)],
            ),
            None,
            vec![button(
                lang.text(Msg::GitViewBranchNotMergedAction),
                Some(Message::DeleteBranchAnyway),
                Tone::Danger,
                palette,
            )],
        ),
        Notice::BranchesNotMerged {
            branches, failure, ..
        } => (
            lang.text(Msg::GitViewBranchesNotMerged).to_owned(),
            fill_template(
                lang.text(Msg::GitViewBranchesNotMergedText),
                &[
                    ("{count}", &branches.len().to_string()),
                    ("{branches}", &branches.join(", ")),
                ],
            ),
            failure.clone(),
            vec![button(
                lang.text(Msg::GitViewBranchNotMergedAction),
                Some(Message::DeleteBranchAnyway),
                Tone::Danger,
                palette,
            )],
        ),
        Notice::BranchesCheckedOut { branches } => (
            lang.text(Msg::GitViewBranchesCheckedOut).to_owned(),
            fill_template(
                lang.text(Msg::GitViewBranchesCheckedOutText),
                &[("{branches}", &branches.join(", "))],
            ),
            None,
            Vec::new(),
        ),
        Notice::NeedsPullStrategy => (
            lang.text(Msg::GitViewNeedsStrategy).to_owned(),
            lang.text(Msg::GitViewNeedsStrategyText).to_owned(),
            None,
            vec![
                button(
                    lang.text(Msg::GitViewNeedsStrategyMerge),
                    Some(Message::PullWith(PullStrategy::Merge)),
                    Tone::Secondary,
                    palette,
                ),
                button(
                    lang.text(Msg::GitViewNeedsStrategyRebase),
                    Some(Message::PullWith(PullStrategy::Rebase)),
                    Tone::Primary,
                    palette,
                ),
            ],
        ),
        Notice::LeaseRejected => (
            lang.text(Msg::GitViewLeaseRejected).to_owned(),
            lang.text(Msg::GitViewLeaseRejectedText).to_owned(),
            None,
            vec![button(
                lang.text(Msg::GitViewLeaseRejectedFetch),
                Some(Message::Fetch),
                Tone::Primary,
                palette,
            )],
        ),
        Notice::NothingToCommit => (
            lang.text(Msg::GitViewNothingToCommit).to_owned(),
            lang.text(Msg::GitViewNothingToCommitText).to_owned(),
            None,
            Vec::new(),
        ),
        Notice::CommitTitleMissing => (
            lang.text(Msg::GitViewCommitTitleMissing).to_owned(),
            lang.text(Msg::GitViewCommitTitleMissingText).to_owned(),
            None,
            Vec::new(),
        ),
        Notice::UnresolvedConflicts { count } => (
            lang.text(Msg::GitViewUnresolvedConflicts).to_owned(),
            fill_template(
                lang.text(Msg::GitViewUnresolvedConflictsText),
                &[("{count}", &count.to_string())],
            ),
            None,
            Vec::new(),
        ),
        Notice::StashConflicts { count } => (
            lang.text(Msg::GitViewStashConflicts).to_owned(),
            fill_template(
                lang.text(Msg::GitViewStashConflictsText),
                &[("{count}", &count.to_string())],
            ),
            None,
            Vec::new(),
        ),
        Notice::UndoNotSafe => (
            lang.text(Msg::GitViewUndoNotSafe).to_owned(),
            lang.text(Msg::GitViewUndoNotSafeText).to_owned(),
            None,
            Vec::new(),
        ),
        Notice::InvalidName { name } => (
            lang.text(Msg::GitViewInvalidName).to_owned(),
            fill_template(lang.text(Msg::GitViewInvalidNameText), &[("{name}", name)]),
            None,
            Vec::new(),
        ),
        Notice::DiscardFolder { path } => (
            lang.text(Msg::GitViewDiscardFolder).to_owned(),
            fill_template(
                lang.text(Msg::GitViewDiscardFolderText),
                &[("{path}", path)],
            ),
            None,
            Vec::new(),
        ),
        Notice::DiscardWouldLose { path } => (
            lang.text(Msg::GitViewDiscardFolder).to_owned(),
            fill_template(
                lang.text(Msg::GitViewDiscardWouldLoseText),
                &[("{path}", path)],
            ),
            None,
            Vec::new(),
        ),
        Notice::DiscardRolledBack {
            output,
            details_open,
        } => (
            lang.text(Msg::GitViewDiscardRolledBack).to_owned(),
            lang.text(Msg::GitViewDiscardRolledBackText).to_owned(),
            details_open.then(|| output.clone()),
            vec![button(
                lang.text(Msg::GitViewNoticeDetails),
                Some(Message::ToggleNoticeDetails),
                Tone::Secondary,
                palette,
            )],
        ),
        Notice::DiscardNotRestored {
            files,
            conflicts,
            kept_in,
        } => (
            lang.text(Msg::GitViewDiscardNotRestored).to_owned(),
            not_restored_text(lang, files, conflicts, kept_in.as_deref()),
            None,
            Vec::new(),
        ),
        Notice::SwitchRolledBack {
            output,
            details_open,
        } => (
            lang.text(Msg::GitViewSwitchRolledBack).to_owned(),
            lang.text(Msg::GitViewSwitchRolledBackText).to_owned(),
            details_open.then(|| output.clone()),
            vec![button(
                lang.text(Msg::GitViewNoticeDetails),
                Some(Message::ToggleNoticeDetails),
                Tone::Secondary,
                palette,
            )],
        ),
        Notice::StashKept {
            stash,
            output,
            details_open,
        } => (
            lang.text(Msg::GitViewSwitchStashKept).to_owned(),
            fill_template(
                lang.text(Msg::GitViewSwitchStashKeptText),
                &[("{stash}", stash)],
            ),
            details_open.then(|| output.clone()),
            vec![button(
                lang.text(Msg::GitViewNoticeDetails),
                Some(Message::ToggleNoticeDetails),
                Tone::Secondary,
                palette,
            )],
        ),
        Notice::Other {
            output,
            details_open,
        } => (
            lang.text(Msg::GitViewOtherFailed).to_owned(),
            lang.text(Msg::GitViewOtherFailedText).to_owned(),
            details_open.then(|| output.clone()),
            vec![button(
                lang.text(Msg::GitViewNoticeDetails),
                Some(Message::ToggleNoticeDetails),
                Tone::Secondary,
                palette,
            )],
        ),
    };
    let asks = matches!(
        notice,
        Notice::BranchNotMerged { .. }
            | Notice::BranchesNotMerged { .. }
            | Notice::NeedsPullStrategy
            | Notice::LeaseRejected
    );
    let mut buttons = vec![button(
        lang.text(if asks {
            Msg::GitViewDialogCancel
        } else {
            Msg::GitViewNoticeDismiss
        }),
        Some(Message::DismissNotice),
        Tone::Secondary,
        palette,
    )];
    buttons.extend(actions);
    banner(
        BannerTone::Failure,
        headline,
        Some(text),
        details,
        buttons,
        palette,
    )
}

/// The page with the menu or the dialog over it, if one is open.
pub fn over<'a>(
    page: Stack<'a, Message>,
    state: &'a State,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    // One layer more, never a wrapper: the lists of the page keep their scroll position.
    let ask = |dialog: Element<'a, Message>| Some(scrim(dialog));
    let dialog = match &state.actions.dialog {
        Some(Dialog::Ask(question, buttons)) => ask(question_dialog(question, *buttons, ctx)),
        Some(Dialog::Rename(rename)) => ask(rename_dialog(rename, ctx)),
        Some(Dialog::Tag(draft)) => ask(super::commit_menu::tag_dialog(draft, ctx)),
        Some(Dialog::Cleanup(dialog)) => {
            ask(super::cleanup::cleanup_dialog(dialog, &state.name, ctx))
        }
        Some(Dialog::Credential(login)) => ask(super::credentials::credential_dialog(login, ctx)),
        None if state.actions.new_branch.is_some() => {
            let draft = state.actions.new_branch.as_ref();
            draft.and_then(|draft| ask(new_branch_dialog(draft, ctx)))
        }
        None if state.actions.sync_menu.is_some() => {
            // The header stays live: its buttons close the menu themselves.
            let below_header = size::PICKER_HEADER + spacing::HEAD_GAP;
            let catcher = popup_layer(
                Space::new().into(),
                Some(Message::CloseMenu),
                RightPress::Dismiss,
            );
            Some(column![Space::new().height(below_header), catcher].into())
        }
        None => None,
    };
    let question = match &state.actions.dialog {
        Some(Dialog::Cleanup(dialog)) => match &dialog.phase {
            Phase::Asking(buttons) => ask(super::cleanup::question(dialog, buttons.focus(), ctx)),
            _ => None,
        },
        _ => None,
    };
    page.push(dialog).push(question).into()
}

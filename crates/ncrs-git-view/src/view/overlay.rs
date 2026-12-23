//! What lies over the Git tab: the context menus, the dialog for a new branch
//! and the notice about a push or login that failed.

use iced::widget::{column, stack, Space};
use iced::{Element, Point};
use ncrs_git::PullStrategy;
use ncrs_i18n::{fill_template, Msg};
use ncrs_ui_kit::action_rows::{banner, BannerTone};
use ncrs_ui_kit::confirm::{confirm_dialog, Confirm, ConfirmButton, ConfirmFocus};
use ncrs_ui_kit::frame::{DialogSize, Frame};
use ncrs_ui_kit::kit::{
    button, dim, enter_button, error_line, labelled_checkbox, paragraph, radio_choice, scrim,
    text_field, Check, Tone, ENTER_KEY,
};
use ncrs_ui_kit::page::question::Question as Buttons;
use ncrs_ui_kit::popup_menu::{
    menu_rows_height, popup_layer, popup_menu_rows_in, MenuRow, PopupEntry, RightPress,
};
use ncrs_ui_kit::theme::{size, spacing};
use ncrs_ui_kit::tree_list::{LIST_INSET, ROW_OVERHEAD, TREE_INDENT};

use super::file_menu;
use crate::actions::{
    ConflictAction, Dialog, IgnoreChoice, MenuAction, MenuTarget, NewBranch, Notice, OpenMenu,
    Question, RenameBranch, Side,
};
use crate::cleanup::Phase;
use crate::ctx::ViewCtx;
use crate::file_views::{self, FileAction};
use crate::git_keys::GitKeys;
use crate::message::Message;
use crate::notice::not_restored_text;
use crate::shortcuts::Shortcut;
use crate::state::State;
use crate::update::menu_target_of;

pub const MENU_WIDTH: f32 = 300.0;
pub const NAME_ID: &str = "git-new-branch-name";
pub const RENAME_ID: &str = "git-rename-branch-name";

fn row(
    keys: &GitKeys,
    label: String,
    shortcut: Shortcut,
    message: Message,
    enabled: bool,
) -> MenuRow<Message> {
    MenuRow::Entry(PopupEntry {
        label,
        key: Some(shortcut.label(keys)).filter(|key| !key.is_empty()),
        is_selected: false,
        on_press: enabled.then_some(message),
        on_hover: None,
    })
}

fn entry(keys: &GitKeys, label: String, action: MenuAction, enabled: bool) -> MenuRow<Message> {
    row(
        keys,
        label,
        Shortcut::of_menu(action),
        Message::MenuPressed(action),
        enabled,
    )
}

/// The same entry, drawn as one that destroys something.
fn danger(row: MenuRow<Message>) -> MenuRow<Message> {
    match row {
        MenuRow::Entry(entry) => MenuRow::Danger(entry),
        other => other,
    }
}

fn checked_out(state: &State) -> String {
    state
        .overview
        .as_ref()
        .and_then(|overview| overview.local.iter().find(|branch| branch.is_current))
        .map(|branch| branch.name.clone())
        .unwrap_or_default()
}

fn rows_of(state: &State, menu: &OpenMenu, ctx: ViewCtx<'_>) -> Vec<MenuRow<Message>> {
    let lang = ctx.lang;
    let text = |msg| lang.text(msg).to_owned();
    let writable = state.actions.unavailable.is_none();
    let entry = |label, action, enabled: bool| entry(ctx.keys, label, action, enabled && writable);
    let current = checked_out(state);
    let with_current = |msg| fill_template(lang.text(msg), &[("{branch}", &current)]);
    match &menu.target {
        MenuTarget::Commit(sha) => state
            .row_of_commit(sha)
            .map(|row| super::commit_menu::rows(state, menu, row, ctx))
            .unwrap_or_default(),
        &MenuTarget::LocalBranch(index) => {
            let branch = state
                .overview
                .as_ref()
                .and_then(|overview| overview.local.get(index));
            let is_current = branch.is_some_and(|found| found.is_current);
            let ahead = branch.is_some_and(|found| found.ahead > 0);
            let marked = crate::branch_marks::deletable_count(state);
            let delete_label = if marked > 0 {
                fill_template(
                    lang.text(Msg::GitViewMenuDeleteMarked),
                    &[("{count}", &marked.to_string())],
                )
            } else {
                text(Msg::GitViewMenuDelete)
            };
            let mut rows = vec![
                entry(
                    text(Msg::GitViewMenuCheckout),
                    MenuAction::Checkout,
                    !is_current,
                ),
                MenuRow::Separator,
            ];
            if ahead {
                rows.push(entry(text(Msg::GitViewMenuPush), MenuAction::Push, true));
            }
            rows.extend([
                entry(
                    text(Msg::GitViewMenuNewBranchFrom),
                    MenuAction::NewBranchFrom,
                    true,
                ),
                entry(text(Msg::GitViewMenuRename), MenuAction::Rename, true),
                MenuRow::Separator,
                entry(
                    with_current(Msg::GitViewMenuMergeInto),
                    MenuAction::MergeInto,
                    !is_current,
                ),
                entry(
                    with_current(Msg::GitViewMenuRebaseOnto),
                    MenuAction::RebaseOnto,
                    !is_current,
                ),
                MenuRow::Separator,
                danger(entry(
                    delete_label,
                    MenuAction::Delete,
                    !is_current || marked > 0,
                )),
            ]);
            rows
        }
        MenuTarget::RemoteBranch(_) => vec![
            entry(
                text(Msg::GitViewMenuCheckoutAsLocal),
                MenuAction::CheckoutAsLocal,
                true,
            ),
            MenuRow::Separator,
            entry(
                text(Msg::GitViewMenuNewBranchFrom),
                MenuAction::NewBranchFrom,
                true,
            ),
            entry(
                with_current(Msg::GitViewMenuMergeInto),
                MenuAction::MergeInto,
                true,
            ),
            MenuRow::Separator,
            danger(entry(
                text(Msg::GitViewMenuDeleteOnRemote),
                MenuAction::DeleteOnRemote,
                true,
            )),
        ],
        MenuTarget::Stash(_) => vec![
            entry(
                text(Msg::GitViewMenuStashApply),
                MenuAction::StashApply,
                true,
            ),
            entry(
                text(Msg::GitViewMenuStashApplyDrop),
                MenuAction::StashApplyAndDrop,
                true,
            ),
            MenuRow::Separator,
            danger(entry(
                text(Msg::GitViewMenuDelete),
                MenuAction::StashDrop,
                true,
            )),
        ],
        MenuTarget::Worktree(index) => {
            let removable = state
                .overview
                .as_ref()
                .and_then(|overview| overview.worktrees.get(*index))
                .is_some_and(|found| !found.is_main && !found.is_current);
            vec![danger(entry(
                text(Msg::GitViewMenuRemoveWorktree),
                MenuAction::RemoveWorktree,
                removable,
            ))]
        }
        MenuTarget::File { path, .. } => file_views::menu_entries(state, path)
            .into_iter()
            .enumerate()
            .flat_map(|(index, file_entry)| {
                let starts_group =
                    matches!(file_entry.0, FileAction::OpenEditor | FileAction::Ignore);
                starts_group
                    .then_some(MenuRow::Separator)
                    .into_iter()
                    .chain([file_menu::row(menu, index, file_entry, ctx)])
            })
            .collect(),
        MenuTarget::Conflict(path) => {
            let conflict = state
                .actions
                .merge
                .as_ref()
                .and_then(|merge| merge.conflicts.iter().find(|it| it.path == *path));
            let resolved = conflict.is_some_and(|found| found.resolved);
            let edited = conflict.is_some_and(|found| found.edited);
            let choice = |msg, action: ConflictAction, enabled: bool| {
                row(
                    ctx.keys,
                    text(msg),
                    Shortcut::of_conflict(action),
                    Message::ConflictPressed(path.clone(), action),
                    enabled && (writable || action == ConflictAction::OpenEditor),
                )
            };
            vec![
                choice(
                    Msg::GitViewConflictTakeMine,
                    ConflictAction::Take(Side::Mine),
                    !resolved,
                ),
                choice(
                    Msg::GitViewConflictTakeTheirs,
                    ConflictAction::Take(Side::Theirs),
                    !resolved,
                ),
                choice(
                    Msg::GitViewConflictTakeBoth,
                    ConflictAction::Take(Side::Both),
                    !resolved,
                ),
                MenuRow::Separator,
                choice(
                    Msg::GitViewConflictOpenEditor,
                    ConflictAction::OpenEditor,
                    true,
                ),
                choice(
                    Msg::GitViewConflictMarkResolved,
                    ConflictAction::MarkResolved,
                    edited && !resolved,
                ),
                choice(Msg::GitViewConflictReset, ConflictAction::Reset, resolved),
            ]
        }
    }
}

/// Where the menu of `target` hangs: under its row, in the left list or in the
/// pane at the right.
fn anchor(state: &State, target: MenuTarget, ctx: ViewCtx<'_>) -> Point {
    let top = super::body_top(state);
    match &target {
        MenuTarget::Commit(sha) => {
            super::commit_menu::anchor(state, state.row_of_commit(sha).unwrap_or_default(), ctx)
        }
        MenuTarget::Conflict(path) => {
            let conflicts = state
                .actions
                .merge
                .iter()
                .flat_map(|merge| &merge.conflicts);
            let row = conflicts.into_iter().position(|it| it.path == *path);
            Point::new(
                ctx.window.width - super::detail_width(state, ctx)
                    + super::ROWS_INSET
                    + ROW_OVERHEAD,
                top + (row.unwrap_or_default() + 1) as f32 * size::ROW_TALL,
            )
        }
        MenuTarget::File { path, .. } => file_menu::anchor(state, path, ctx),
        _ => {
            let row = state
                .sidebar_items()
                .iter()
                .position(|item| menu_target_of(state, *item).as_ref() == Some(&target))
                .unwrap_or_default();
            Point::new(
                LIST_INSET + ROW_OVERHEAD + 2.0 * TREE_INDENT,
                top + LIST_INSET + (row + 1) as f32 * size::ROW,
            )
        }
    }
}

fn menu<'a>(state: &State, open: OpenMenu, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let rows = rows_of(state, &open, ctx);
    let height = menu_rows_height(&rows);
    let mut origin = open.row.map_or_else(
        || anchor(state, open.target.clone(), ctx),
        |row| Point::new(row.x + ROW_OVERHEAD, row.y + row.height),
    );
    origin.y = origin.y.min(ctx.window.height - height).max(0.0);
    popup_layer(
        popup_menu_rows_in(rows, MENU_WIDTH, origin, ctx.window, ctx.palette),
        Some(Message::CloseMenu),
        RightPress::Dismiss,
    )
}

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
    .buttons(vec![
        button(
            lang.text(Msg::GitViewDialogCancel),
            Some(Message::CloseDialog),
            Tone::Secondary,
            palette,
        ),
        enter_button(
            lang.text(Msg::GitViewNewBranchCreate),
            draft.problem.is_none().then_some(Message::CreateBranch),
            Tone::Primary,
            palette,
        ),
    ])
    .on_close(Message::CloseDialog)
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
    .buttons(vec![
        button(
            lang.text(Msg::GitViewDialogCancel),
            Some(Message::CloseDialog),
            Tone::Secondary,
            palette,
        ),
        enter_button(
            lang.text(Msg::GitViewRenameButton),
            changed.then_some(Message::ConfirmDialog),
            Tone::Primary,
            palette,
        ),
    ])
    .on_close(Message::CloseDialog)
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
    page: Element<'a, Message>,
    state: &'a State,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    if let Some(draft) = &state.actions.new_branch {
        return stack![page, scrim(new_branch_dialog(draft, ctx))].into();
    }
    match &state.actions.dialog {
        Some(Dialog::Ask(question, buttons)) => {
            return stack![page, scrim(question_dialog(question, *buttons, ctx))].into();
        }
        Some(Dialog::Rename(rename)) => {
            return stack![page, scrim(rename_dialog(rename, ctx))].into();
        }
        Some(Dialog::Tag(draft)) => {
            return stack![page, scrim(super::commit_menu::tag_dialog(draft, ctx))].into();
        }
        Some(Dialog::Cleanup(dialog)) => {
            let mut layers = stack![
                page,
                scrim(super::cleanup::cleanup_dialog(dialog, &state.name, ctx))
            ];
            if let Phase::Asking(buttons) = &dialog.phase {
                layers = layers.push(scrim(super::cleanup::question(
                    dialog,
                    buttons.focus(),
                    ctx,
                )));
            }
            return layers.into();
        }
        Some(Dialog::Credential(ask)) => {
            return stack![page, scrim(super::credentials::credential_dialog(ask, ctx))].into();
        }
        None => {}
    }
    if let Some(open) = state.actions.menu.clone() {
        return stack![page, menu(state, open, ctx)].into();
    }
    if state.actions.sync_menu.is_some() {
        // The header stays live: its buttons close the menu themselves.
        let below_header = size::PICKER_HEADER + spacing::HEAD_GAP;
        let catcher = popup_layer(
            Space::new().into(),
            Some(Message::CloseMenu),
            RightPress::Dismiss,
        );
        return stack![page, column![Space::new().height(below_header), catcher]].into();
    }
    page
}

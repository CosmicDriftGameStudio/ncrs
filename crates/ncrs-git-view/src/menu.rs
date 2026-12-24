//! The menu of a row, whichever list the row is in: its entries and how it opens.

use iced::Task;
use ncrs_git::ResetMode;
use ncrs_i18n::{fill_template, Msg};
use ncrs_ui_kit::page::list_page::{MenuItem, MenuLabel, PageMessage};
use ncrs_ui_kit::row_scroll::{row_in_page, row_into_view, FOCUSED_ROW_ID};

use crate::actions::{ConflictAction, MenuAction, MenuTarget, Side};
use crate::branch_marks;
use crate::commit_menu::{self, CommitAction};
use crate::ctx::Ctx;
use crate::file_views::{self, FileAction};
use crate::handlers::current_branch;
use crate::message::Message;
use crate::shortcuts::Shortcut;
use crate::state::{SideRow, State};
use crate::view::COMMITS_ID;

type Item = MenuItem<Message>;
type Groups = Vec<Vec<Item>>;

/// Opens the menu of the row that has the cursor of the scrollable `list_id`.
pub fn show_menu(
    state: &mut State,
    list_id: &'static str,
    target: MenuTarget,
    ctx: &Ctx,
) -> Task<Message> {
    let groups = groups(state, &target, ctx);
    let measured = state.commits.show_menu(groups);
    if state.commits.menu().is_none() {
        return Task::none();
    }
    state.actions.menu = Some(target);
    if list_id == COMMITS_ID {
        return measured.map(Message::Commits);
    }
    // The page measures the row of its own list; this row is in another one.
    row_into_view(list_id, FOCUSED_ROW_ID).chain(
        row_in_page(list_id, FOCUSED_ROW_ID)
            .map(|row| Message::Commits(PageMessage::MenuMeasured(row))),
    )
}

/// The entries of the menu, in groups with a line between them; empty when the row is gone.
pub fn groups(state: &State, target: &MenuTarget, ctx: &Ctx) -> Groups {
    match target {
        MenuTarget::Commit(sha) => state
            .row_of_commit(sha)
            .map_or_else(Vec::new, |row| of_commit(state, row, ctx)),
        MenuTarget::LocalBranch(name) => of_local_branch(state, name, ctx),
        MenuTarget::RemoteBranch(_) => {
            let entry = |label, action| entry(state, ctx, label, action, true);
            vec![
                vec![entry(
                    Msg::GitViewMenuCheckoutAsLocal.into(),
                    MenuAction::CheckoutAsLocal,
                )],
                vec![
                    entry(
                        Msg::GitViewMenuNewBranchFrom.into(),
                        MenuAction::NewBranchFrom,
                    ),
                    entry(
                        with_current(state, ctx, Msg::GitViewMenuMergeInto),
                        MenuAction::MergeInto,
                    ),
                ],
                vec![danger(entry(
                    Msg::GitViewMenuDeleteOnRemote.into(),
                    MenuAction::DeleteOnRemote,
                ))],
            ]
        }
        MenuTarget::Stash(_) => {
            let entry = |label: Msg, action| entry(state, ctx, label.into(), action, true);
            vec![
                vec![
                    entry(Msg::GitViewMenuStashApply, MenuAction::StashApply),
                    entry(
                        Msg::GitViewMenuStashApplyDrop,
                        MenuAction::StashApplyAndDrop,
                    ),
                ],
                vec![danger(entry(Msg::GitViewMenuDelete, MenuAction::StashDrop))],
            ]
        }
        MenuTarget::Worktree(path) => {
            let known = state.overview.iter().flat_map(|found| &found.worktrees);
            let removable = known
                .filter(|found| found.path == *path)
                .any(|found| !found.is_main && !found.is_current);
            vec![vec![danger(entry(
                state,
                ctx,
                Msg::GitViewMenuRemoveWorktree.into(),
                MenuAction::RemoveWorktree,
                removable,
            ))]]
        }
        MenuTarget::File { path, .. } => file_views::menu_entries(state, path)
            .into_iter()
            .map(|(action, enabled)| {
                let (label, shortcut) = match action {
                    FileAction::History => (Msg::GitViewHistory, Shortcut::FileHistory),
                    FileAction::Blame => (Msg::GitViewBlame, Shortcut::Blame),
                    FileAction::OpenEditor => (Msg::GitViewOpenEditor, Shortcut::OpenEditor),
                    FileAction::Ignore => (Msg::GitViewIgnore, Shortcut::Ignore),
                };
                let message = Message::FileMenu(action);
                (
                    action,
                    item(ctx, label.into(), Some(shortcut), message, enabled),
                )
            })
            .fold(Vec::new(), |mut groups: Groups, (action, item)| {
                match groups.last_mut() {
                    Some(group) if action == FileAction::Blame => group.push(item),
                    _ => groups.push(vec![item]),
                }
                groups
            }),
        MenuTarget::Conflict(path) => of_conflict(state, path, ctx),
    }
}

fn item(
    ctx: &Ctx,
    label: MenuLabel,
    shortcut: Option<Shortcut>,
    message: Message,
    enabled: bool,
) -> Item {
    MenuItem {
        label,
        key: shortcut.map(|it| it.label(&ctx.keys)).unwrap_or_default(),
        message: enabled.then_some(message),
        is_danger: false,
    }
}

/// An entry of a row of the left list; each of them writes.
fn entry(state: &State, ctx: &Ctx, label: MenuLabel, action: MenuAction, enabled: bool) -> Item {
    let writable = state.actions.unavailable.is_none();
    let shortcut = Some(Shortcut::of_menu(action));
    let message = Message::MenuPressed(action);
    item(ctx, label, shortcut, message, enabled && writable)
}

fn danger(entry: Item) -> Item {
    MenuItem {
        is_danger: true,
        ..entry
    }
}

fn with_current(state: &State, ctx: &Ctx, label: Msg) -> MenuLabel {
    fill_template(
        ctx.lang.text(label),
        &[("{branch}", &current_branch(state))],
    )
    .into()
}

fn of_commit(state: &State, row: usize, ctx: &Ctx) -> Groups {
    let entry = |label: MenuLabel, action: CommitAction| {
        let shortcut = match action {
            CommitAction::CopySha => Some(Shortcut::CopySha),
            CommitAction::Checkout => Some(Shortcut::Checkout),
            CommitAction::NewBranch => Some(Shortcut::NewBranch),
            CommitAction::CherryPick => Some(Shortcut::CherryPick),
            CommitAction::Tag
            | CommitAction::Revert
            | CommitAction::Reset(_)
            | CommitAction::CompareWorking
            | CommitAction::CompareMarked => None,
        };
        let enabled = commit_menu::enabled(state, row, action);
        item(ctx, label, shortcut, Message::CommitAction(action), enabled)
    };
    let branch = commit_menu::branch_label(state, ctx.lang);
    let on_branch = |label| {
        MenuLabel::from(fill_template(
            ctx.lang.text(label),
            &[("{branch}", &branch)],
        ))
    };
    vec![
        vec![
            entry(Msg::GitViewCommitMenuCopySha.into(), CommitAction::CopySha),
            entry(
                Msg::GitViewCommitMenuCheckout.into(),
                CommitAction::Checkout,
            ),
            entry(
                Msg::GitViewCommitMenuNewBranch.into(),
                CommitAction::NewBranch,
            ),
            entry(Msg::GitViewCommitMenuTag.into(), CommitAction::Tag),
        ],
        vec![
            entry(
                on_branch(Msg::GitViewCommitMenuCherryPick),
                CommitAction::CherryPick,
            ),
            entry(Msg::GitViewCommitMenuRevert.into(), CommitAction::Revert),
        ],
        vec![
            MenuItem {
                label: on_branch(Msg::GitViewCommitMenuResetHead),
                key: String::new(),
                message: None,
                is_danger: false,
            },
            entry(
                Msg::GitViewCommitMenuResetSoft.into(),
                CommitAction::Reset(ResetMode::Soft),
            ),
            entry(
                Msg::GitViewCommitMenuResetMixed.into(),
                CommitAction::Reset(ResetMode::Mixed),
            ),
            danger(entry(
                Msg::GitViewCommitMenuResetHard.into(),
                CommitAction::Reset(ResetMode::Hard),
            )),
        ],
        vec![
            entry(
                Msg::GitViewCommitMenuCompareWorking.into(),
                CommitAction::CompareWorking,
            ),
            entry(
                Msg::GitViewCommitMenuCompareMarked.into(),
                CommitAction::CompareMarked,
            ),
        ],
    ]
}

fn of_local_branch(state: &State, name: &str, ctx: &Ctx) -> Groups {
    let mut known = state.overview.iter().flat_map(|found| &found.local);
    let Some(branch) = known.find(|branch| branch.name == name) else {
        return Vec::new();
    };
    let is_other = !branch.is_current;
    let entry = |label, action, enabled| entry(state, ctx, label, action, enabled);
    let mut on_branch = vec![
        entry(
            Msg::GitViewMenuNewBranchFrom.into(),
            MenuAction::NewBranchFrom,
            true,
        ),
        entry(Msg::GitViewMenuRename.into(), MenuAction::Rename, true),
    ];
    if branch.ahead > 0 {
        on_branch.insert(
            0,
            entry(Msg::GitViewMenuPush.into(), MenuAction::Push, true),
        );
    }
    let marked = branch_marks::deletable_count(state);
    let delete = if marked > 0 {
        let count = marked.to_string();
        fill_template(
            ctx.lang.text(Msg::GitViewMenuDeleteMarked),
            &[("{count}", &count)],
        )
        .into()
    } else {
        Msg::GitViewMenuDelete.into()
    };
    vec![
        vec![entry(
            Msg::GitViewMenuCheckout.into(),
            MenuAction::Checkout,
            is_other,
        )],
        on_branch,
        vec![
            entry(
                with_current(state, ctx, Msg::GitViewMenuMergeInto),
                MenuAction::MergeInto,
                is_other,
            ),
            entry(
                with_current(state, ctx, Msg::GitViewMenuRebaseOnto),
                MenuAction::RebaseOnto,
                is_other,
            ),
        ],
        vec![danger(entry(
            delete,
            MenuAction::Delete,
            is_other || marked > 0,
        ))],
    ]
}

fn of_conflict(state: &State, path: &str, ctx: &Ctx) -> Groups {
    let mut known = state.actions.merge.iter().flat_map(|it| &it.conflicts);
    let Some(conflict) = known.find(|it| it.path == path) else {
        return Vec::new();
    };
    let writable = state.actions.unavailable.is_none();
    let entry = |label: Msg, action: ConflictAction, enabled: bool| {
        item(
            ctx,
            label.into(),
            Some(Shortcut::of_conflict(action)),
            Message::ConflictPressed(path.to_owned(), action),
            enabled && (writable || action == ConflictAction::OpenEditor),
        )
    };
    let open = !conflict.resolved;
    vec![
        vec![
            entry(
                Msg::GitViewConflictTakeMine,
                ConflictAction::Take(Side::Mine),
                open,
            ),
            entry(
                Msg::GitViewConflictTakeTheirs,
                ConflictAction::Take(Side::Theirs),
                open,
            ),
            entry(
                Msg::GitViewConflictTakeBoth,
                ConflictAction::Take(Side::Both),
                open,
            ),
        ],
        vec![
            entry(
                Msg::GitViewConflictOpenEditor,
                ConflictAction::OpenEditor,
                true,
            ),
            entry(
                Msg::GitViewConflictMarkResolved,
                ConflictAction::MarkResolved,
                conflict.edited && open,
            ),
            entry(
                Msg::GitViewConflictReset,
                ConflictAction::Reset,
                conflict.resolved,
            ),
        ],
    ]
}

/// What the menu of a row of the left list is about; `None` for a row without one.
pub fn target_of(row: &SideRow) -> Option<MenuTarget> {
    Some(match row {
        SideRow::Local(name) => MenuTarget::LocalBranch(name.clone()),
        SideRow::RemoteBranch(name) => MenuTarget::RemoteBranch(name.clone()),
        SideRow::Worktree(path) => MenuTarget::Worktree(path.clone()),
        SideRow::Stash(id) => MenuTarget::Stash(id.clone()),
        SideRow::Section(_) | SideRow::Remote(_) | SideRow::Tag(_) => return None,
    })
}

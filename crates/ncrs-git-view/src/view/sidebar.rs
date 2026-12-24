//! The left side: local and remote branches, tags, stashes and worktrees,
//! each group under a section head.

use iced::widget::{column, container};
use iced::{Element, Padding};
use ncrs_git::{BranchInfo, WorktreeInfo};
use ncrs_i18n::{Language, Msg};
use ncrs_ui_kit::action_rows::context_area;
use ncrs_ui_kit::format::{estimated_text_width, estimated_width, fit_end, fit_middle};
use ncrs_ui_kit::git_lines::{worktree_line, WorktreeLine, WorktreeState};
use ncrs_ui_kit::kit::dim;
use ncrs_ui_kit::page::list_page::PageMessage;
use ncrs_ui_kit::page::view::{list_row, with_room};
use ncrs_ui_kit::page_scroll::page_scroll_padded;
use ncrs_ui_kit::section_head::{section_head, SectionHead};
use ncrs_ui_kit::theme::{font_size, git, spacing};
use ncrs_ui_kit::tree_list::{
    tree_row, tree_row_strong, tree_row_tagged, TreeRow, ROW_OVERHEAD, TREE_INDENT,
};

use super::{line_for_a_list, sidebar_width, why_empty, SIDEBAR_ID};
use crate::ctx::ViewCtx;
use crate::menu::target_of;
use crate::message::Message;
use crate::state::{remote_groups, Area, Section, SideRow, SidebarItem, State};

/// The margin at the left and right of the tree: the edge of a pane, plus what its rows keep from it.
/// The rows pad their text by `CELL_PADDING_X`: the text starts on the page edge, and
/// ends a pane inset before the handle.
const TREE_LEFT: f32 = spacing::PAGE_INSET - spacing::CELL_PADDING_X;
const TREE_RIGHT: f32 = spacing::PANE_INSET - spacing::CELL_PADDING_X;
/// Room the scroll bar of the list takes from a label.
const SCROLL_BAR_ROOM: f32 = 12.0;

/// Tick, branch symbol and the gaps of a worktree row.
const WORKTREE_FIXED_ROOM: f32 = 46.0;
/// The square before the folder of a worktree row and its gap.
const WORKTREE_FOLDER_MARK_ROOM: f32 = 24.0;
/// "detached at " and the short id of a detached worktree, in characters.
const DETACHED_TITLE_CHARS: usize = 20;
/// The "merged" label at the right of a merged worktree, in characters.
const MERGED_LABEL_CHARS: usize = 8;
/// The fewest characters of a folder name worth showing.
const FOLDER_MIN_CHARS: usize = 6;

/// How much of a label of a row `depth` levels down and `trail` wide shows
/// before it is cut with an ellipsis.
fn label_budget(width: f32, depth: usize, trail: &str) -> f32 {
    let trail_room = if trail.is_empty() {
        0.0
    } else {
        estimated_width(trail, font_size::SMALL) + spacing::XS
    };
    width
        - TREE_LEFT
        - TREE_RIGHT
        - ROW_OVERHEAD
        - spacing::CELL_PADDING_X
        - TREE_INDENT * depth as f32
        - SCROLL_BAR_ROOM
        - trail_room
}

pub fn view<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    if state.overview.is_none() {
        let why = why_empty(state, false, Msg::GitViewLoading, ctx.lang);
        return line_for_a_list(&why, ctx);
    }
    let width = sidebar_width(ctx, state);
    let has_keys = state.has_keys(Area::Sidebar);
    let stops = state.sidebar_stops();
    let list = state.sidebar.list();
    let cursor = list.cursor(&stops).filter(|_| has_keys);
    let items = state.sidebar_items().into_iter();
    let rows = items
        .filter_map(|item| Some((item, state.side_row(item)?)))
        .map(|(item, side)| {
            let chosen = cursor.is_some_and(|stop| stop.key == side);
            let target =
                target_of(&side).map(|_| Message::Sidebar(PageMessage::MenuAt(side.clone())));
            let row = side_line(state, (item, side), chosen, width, ctx);
            let with_menu = match target {
                Some(open_menu) => context_area(row, open_menu),
                None => row,
            };
            list_row(with_menu, chosen)
        });
    let mut tree = column(rows);
    if !state.actions.cleanable.is_empty() {
        tree = tree.push(
            container(dim(ctx.lang.text(Msg::GitViewLegendMerged), ctx.palette))
                .padding([spacing::M, spacing::L]),
        );
    }
    let scrolling = page_scroll_padded(
        SIDEBAR_ID,
        tree.into(),
        Padding {
            left: TREE_LEFT,
            right: TREE_RIGHT,
            ..Padding::from(spacing::XS)
        },
    );
    with_room(scrolling, Message::Sidebar)
}

/// A head, a worktree or a line of the tree, as wide as the pane allows.
fn side_line<'a>(
    state: &State,
    (item, side): (SidebarItem, SideRow),
    chosen: bool,
    width: f32,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    if let SidebarItem::Header(section) = item {
        return section_head(
            SectionHead {
                title: ctx.lang.text(section_title(section)),
                count: state.section_count(section),
                open: state.is_head_open(&side),
                has_focus: chosen,
                on_toggle: Message::Sidebar(PageMessage::Folded(side)),
            },
            ctx.palette,
        );
    }
    if let (SidebarItem::Worktree(which), Some(overview)) = (item, &state.overview) {
        if let Some(worktree) = overview.worktrees.get(which) {
            return worktree_row_of(worktree, chosen, side, width, ctx);
        }
    }
    let (depth, open, label, trail) = match item {
        SidebarItem::RemoteHeader(position) => {
            let (name, count) = remote_label(state, position);
            let open = state.is_head_open(&side);
            (1, Some(open), format!("{name} ({count})"), String::new())
        }
        other => {
            let (label, trail) = child_label(state, other, ctx.lang);
            (
                if matches!(other, SidebarItem::Remote(_)) {
                    2
                } else {
                    1
                },
                None,
                label,
                trail,
            )
        }
    };
    let current = is_current_branch(state, item);
    let fitted = fit_end(&label, label_budget(width, depth, &trail), font_size::BODY);
    let is_marked = state.sidebar.list().is_on(&state.side_stop(side.clone())) == Some(true);
    let tree = TreeRow {
        depth,
        open,
        label: fitted,
        chosen,
        dim: false,
        lead: if is_marked {
            Some(("*".to_owned(), ctx.palette.text))
        } else {
            current.then(|| ("\u{2713}".to_owned(), git::purple(ctx.palette)))
        },
        trail: if trail.is_empty() {
            Vec::new()
        } else {
            vec![(trail, ctx.palette.dim_text)]
        },
        on_press: Message::Sidebar(match item {
            SidebarItem::RemoteHeader(_) => PageMessage::Folded(side),
            // One click on a stash shows what is in it.
            SidebarItem::Stash(_) => PageMessage::Opened(side),
            _ => PageMessage::Pressed(side),
        }),
    };
    if is_marked {
        tree_row_tagged(tree, ctx.palette)
    } else if current {
        tree_row_strong(tree, ctx.palette)
    } else {
        tree_row(tree, ctx.palette)
    }
}

fn is_current_branch(state: &State, item: SidebarItem) -> bool {
    let SidebarItem::Local(index) = item else {
        return false;
    };
    state
        .overview
        .as_ref()
        .and_then(|overview| overview.local.get(index))
        .is_some_and(|branch| branch.is_current)
}

fn remote_label(state: &State, position: usize) -> (String, usize) {
    let Some(overview) = &state.overview else {
        return (String::new(), 0);
    };
    remote_groups(overview)
        .get(position)
        .map(|group| (group.name.to_owned(), group.branches.len()))
        .unwrap_or_default()
}

fn section_title(section: Section) -> Msg {
    match section {
        Section::Local => Msg::GitViewSectionLocal,
        Section::Remotes => Msg::GitViewSectionRemotes,
        Section::Tags => Msg::GitViewSectionTags,
        Section::Stashes => Msg::GitViewSectionStashes,
        Section::Worktrees => Msg::GitViewSectionWorktrees,
    }
}

/// How far a branch is from its upstream, "↑0 ↓2"; none for a branch without one.
fn distance(branch: &BranchInfo) -> String {
    if !branch.has_upstream {
        return String::new();
    }
    format!("\u{2191}{} \u{2193}{}", branch.ahead, branch.behind)
}

/// The label of a leaf and what stands at the right of it.
fn child_label(state: &State, item: SidebarItem, lang: Language) -> (String, String) {
    let Some(overview) = &state.overview else {
        return (String::new(), String::new());
    };
    match item {
        SidebarItem::Local(index) => overview
            .local
            .get(index)
            .map(|branch| {
                let mark = state.actions.cleanable.contains(&branch.name);
                let merged = if mark {
                    lang.text(Msg::GitViewBranchMerged).to_owned()
                } else {
                    String::new()
                };
                let trail = [distance(branch), merged]
                    .into_iter()
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ");
                (branch.name.clone(), trail)
            })
            .unwrap_or_default(),
        SidebarItem::Remote(index) => {
            let label = remote_groups(overview)
                .iter()
                .flat_map(|group| group.branches.iter())
                .find(|(at, _)| *at == index)
                .map(|(_, branch)| (*branch).to_owned())
                .unwrap_or_default();
            (label, String::new())
        }
        SidebarItem::Tag(index) => (
            overview.tags.get(index).cloned().unwrap_or_default(),
            String::new(),
        ),
        SidebarItem::Stash(index) => state
            .actions
            .stashes
            .get(index)
            .map(|stash| (stash.message.clone(), stash.origin.clone()))
            .unwrap_or_default(),
        SidebarItem::Worktree(_) | SidebarItem::Header(_) | SidebarItem::RemoteHeader(_) => {
            (String::new(), String::new())
        }
    }
}

/// The characters of `↑3`.
fn arrow_chars(count: u32) -> usize {
    if count == 0 {
        0
    } else {
        1 + count.to_string().len()
    }
}

/// The characters of `● 12`.
fn count_chars(count: u32) -> usize {
    if count == 0 {
        0
    } else {
        2 + count.to_string().len()
    }
}

/// What the notes at the right of a worktree row take, each with the gap before it.
fn worktree_trail_room(notes: [usize; 4]) -> f32 {
    notes
        .into_iter()
        .filter(|chars| *chars > 0)
        .map(|chars| estimated_text_width(chars, font_size::SMALL) + spacing::M)
        .sum()
}

fn worktree_row_of<'a>(
    worktree: &WorktreeInfo,
    chosen: bool,
    side: SideRow,
    width: f32,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    let folder = worktree
        .path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let branch_name = worktree
        .branch
        .clone()
        .or_else(|| worktree.head_short.clone())
        .unwrap_or_default();
    let state = if worktree.is_current {
        WorktreeState::Current
    } else if worktree.branch.is_none() {
        WorktreeState::Detached
    } else if !worktree.is_main && worktree.merged {
        WorktreeState::Merged
    } else {
        WorktreeState::Other
    };
    // What stands in the row besides the folder: tick, symbol, name, the distance and the changes.
    let name_room = match state {
        WorktreeState::Detached => estimated_text_width(DETACHED_TITLE_CHARS, font_size::BODY),
        _ => estimated_text_width(branch_name.chars().count(), font_size::BODY),
    };
    let changes = u32::try_from(worktree.wip).unwrap_or(u32::MAX);
    let merged_chars = if state == WorktreeState::Merged {
        MERGED_LABEL_CHARS
    } else {
        0
    };
    let trail_room = worktree_trail_room([
        arrow_chars(worktree.upstream_behind),
        arrow_chars(worktree.upstream_ahead),
        count_chars(changes),
        merged_chars,
    ]);
    let name_budget = label_budget(width, 0, "") - WORKTREE_FIXED_ROOM - trail_room;
    let shown_name = fit_end(&branch_name, name_budget.max(0.0), font_size::BODY);
    let room = name_budget - name_room - WORKTREE_FOLDER_MARK_ROOM;
    // A folder that would shrink to a few letters says nothing: leave it out.
    let shown_folder = if room < estimated_text_width(FOLDER_MIN_CHARS, font_size::BODY) {
        String::new()
    } else {
        fit_middle(&folder, room, font_size::BODY)
    };
    worktree_line(
        WorktreeLine {
            state,
            branch: shown_name,
            folder: shown_folder,
            ahead: worktree.upstream_ahead,
            behind: worktree.upstream_behind,
            changes,
            chosen,
            on_press: Message::Sidebar(PageMessage::Pressed(side.clone())),
            on_double_press: Message::Sidebar(PageMessage::Opened(side)),
        },
        ctx.lang,
        ctx.palette,
    )
}

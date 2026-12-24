use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use ncrs_git::{
    ChangeKind, ChangedFile, CommitDetail, FileDiff, GraphRow, Log, LogCommit, RefsOverview,
    WorktreeInfo,
};
use ncrs_i18n::Language;

use ncrs_ui_kit::splitter::{Direction, SplitMessage, Step};

use crate::actions::{Dialog, Question, WipFocus};
use crate::keys::KeyContext;
use crate::panes::Split;
use crate::state::{remote_groups, Area, Section, SideRow, SidebarItem, Subject};
use crate::{
    git_view_key, open, tab_stops, tab_title, update, Action, Ctx, GitKeys, Message, State,
};
use ncrs_ui_kit::page::keys::{KeyMode, PageKey, Step as Rows};
use ncrs_ui_kit::page::list_page::PageMessage;
use ncrs_ui_kit::page::tab_stops::BarKey;
use ncrs_ui_kit::page::test_support::Rig;

mod bars;
mod columns;
mod keyboard;

static CTX: LazyLock<Ctx> = LazyLock::new(|| Ctx::new(Language::English));

fn commit(id: &str) -> LogCommit {
    LogCommit {
        id: id.to_owned(),
        short: id.chars().take(7).collect(),
        parents: Vec::new(),
        author: "Test".to_owned(),
        time: 1_700_000_000,
        summary: format!("commit {id}"),
        refs: Vec::new(),
        is_merge: false,
        graph: GraphRow::default(),
    }
}

pub fn changed(path: &str) -> ChangedFile {
    ChangedFile {
        path: path.to_owned(),
        old_path: None,
        kind: ChangeKind::Modified,
        added: 1,
        removed: 0,
        binary: false,
        untracked: false,
    }
}

fn worktree(path: &str, wip: usize, is_current: bool) -> WorktreeInfo {
    WorktreeInfo {
        path: PathBuf::from(path),
        branch: Some("main".to_owned()),
        head_short: None,
        wip,
        ahead: 0,
        behind: 0,
        merged: false,
        is_main: is_current,
        is_current,
        ..WorktreeInfo::default()
    }
}

pub fn opened(commits: &[&str], wip: usize) -> State {
    let mut state = State {
        root: Some(PathBuf::from("/repo")),
        name: "repo".to_owned(),
        ..State::default()
    };
    let (generation, _) = state.loads.log.begin();
    let log = Log {
        commits: commits.iter().map(|id| commit(id)).collect(),
        has_more: false,
        lane_count: 1,
        head: None,
    };
    let _ = update(
        &mut state,
        Message::LogLoaded(generation, Box::new(Ok(log))),
        &CTX,
    );
    let (refs_generation, _) = state.loads.refs.begin();
    let overview = RefsOverview {
        worktrees: vec![
            worktree("/repo", wip, true),
            worktree("/repo-feature", 0, false),
        ],
        ..RefsOverview::default()
    };
    let _ = update(
        &mut state,
        Message::RefsLoaded(refs_generation, Box::new(Ok(overview))),
        &CTX,
    );
    state
}

pub fn show_detail(state: &mut State, sha: &str, files: &[&str]) {
    let (generation, _) = state.loads.detail.begin();
    let info = CommitDetail {
        id: sha.to_owned(),
        short: sha.chars().take(7).collect(),
        parents: Vec::new(),
        author: "Test".to_owned(),
        time: 0,
        author_time: 0,
        committer: String::new(),
        committer_time: 0,
        message: "title\n\nbody".to_owned(),
        files: files.iter().map(|path| changed(path)).collect(),
    };
    let _ = update(
        state,
        Message::DetailLoaded(generation, Box::new(Ok(info))),
        &CTX,
    );
}

pub fn send(state: &mut State, message: Message) -> Option<Action> {
    update(state, message, &CTX).1
}

/// Presses the keys of `chords`, as the app does; what the tab asks for.
#[track_caller]
pub fn press(state: &mut State, chords: &str) -> Vec<Action> {
    let mut rig = Rig {
        state: std::mem::take(state),
        ctx: CTX.clone(),
        key: |tab, _, key, held| {
            let menu_pressed = *key == Key::Named(Named::ContextMenu);
            git_view_key(
                &GitKeys::default(),
                key,
                held,
                tab.key_context(),
                menu_pressed,
            )
        },
        update: |tab, message, ctx| update(tab, message, ctx).1.into_iter().collect(),
        answers: |_| None,
    };
    let asked = rig.press(chords);
    *state = rig.state;
    asked
}

/// The area that has the keys, or that gets them back from a bar.
pub fn area(state: &State) -> Area {
    state.focus.area(&tab_stops(state))
}

pub fn bar(state: &State) -> Option<Split> {
    state.focus.bar(&tab_stops(state)).map(|(split, ..)| split)
}

/// Puts the keys into the commit list, onto the row at `place`.
pub fn on_commit(state: &mut State, place: usize) {
    state.focus.go_to(Area::Commits);
    let row = state.row_at(place).expect("a row at this place");
    state.commits.list_mut().move_to(row);
}

/// Puts the keys into the left list, onto `item`.
pub fn on_side(state: &mut State, item: SidebarItem) {
    state.focus.go_to(Area::Sidebar);
    let row = state.side_row(item).expect("the item is listed");
    state.sidebar.list_mut().move_to(row);
}

/// Opens a file of the commit, as a double click does.
pub fn open_file(state: &mut State, path: &str) {
    send(state, Message::Files(PageMessage::Opened(path.to_owned())));
}

pub fn filter(state: &mut State, text: &str) {
    send(state, Message::Commits(PageMessage::Typed(text.to_owned())));
}

pub fn log_read(state: &mut State, commits: &[&str]) {
    let (generation, _) = state.loads.log.begin();
    let log = Log {
        commits: commits.iter().map(|id| commit(id)).collect(),
        lane_count: 1,
        ..Log::default()
    };
    send(state, Message::LogLoaded(generation, Box::new(Ok(log))));
}

#[test]
fn a_dirty_worktree_adds_a_working_copy_row_before_the_commits() {
    let state = opened(&["aaaaaaa", "bbbbbbb"], 2);
    assert!(state.has_working_row());
    assert_eq!(state.row_count(), 3);
    assert_eq!(state.subject_at(0), Some(Subject::Working));
    assert_eq!(
        state.subject_at(1),
        Some(Subject::Commit("aaaaaaa".to_owned()))
    );
}

#[test]
fn a_clean_worktree_has_no_working_copy_row() {
    let state = opened(&["aaaaaaa"], 0);
    assert_eq!(state.row_count(), 1);
    assert_eq!(
        state.subject_at(0),
        Some(Subject::Commit("aaaaaaa".to_owned()))
    );
}

#[test]
fn the_arrows_move_the_cursor_in_the_shown_area_and_stop_at_the_ends() {
    let mut state = opened(&["aaaaaaa", "bbbbbbb"], 0);
    press(&mut state, "down down");
    assert_eq!(state.commit_place(), 1);
    press(&mut state, "up up");
    assert_eq!(state.commit_place(), 0);
}

#[test]
fn tab_walks_through_the_areas_and_back() {
    let mut state = opened(&["aaaaaaa"], 0);
    let at = |shown: &State| (area(shown), bar(shown));
    assert_eq!(at(&state), (Area::Commits, None));
    press(&mut state, "tab");
    assert_eq!(bar(&state), Some(Split::Detail));
    press(&mut state, "tab");
    assert_eq!(at(&state), (Area::Files, None));
    press(&mut state, "tab");
    assert_eq!(at(&state), (Area::Sidebar, None));
    press(&mut state, "tab");
    assert_eq!(bar(&state), Some(Split::Sidebar));
    press(&mut state, "shift+tab");
    assert_eq!(at(&state), (Area::Sidebar, None));
}

#[test]
fn left_and_right_move_between_the_areas_without_wrapping() {
    let mut state = opened(&["aaaaaaa"], 0);
    press(&mut state, "right");
    assert_eq!(area(&state), Area::Files);
    press(&mut state, "right");
    assert_eq!(area(&state), Area::Files);
    press(&mut state, "left");
    assert_eq!(area(&state), Area::Commits);
    press(&mut state, "left");
    assert_eq!(area(&state), Area::Sidebar);
}

#[test]
fn an_answer_of_an_older_read_is_dropped() {
    let mut state = opened(&["aaaaaaa"], 0);
    let (stale, _) = state.loads.detail.begin();
    let _ = state.loads.detail.begin();
    let info = CommitDetail {
        id: "aaaaaaa".to_owned(),
        short: String::new(),
        parents: Vec::new(),
        author: String::new(),
        time: 0,
        author_time: 0,
        committer: String::new(),
        committer_time: 0,
        message: String::new(),
        files: vec![changed("a.txt")],
    };
    send(&mut state, Message::DetailLoaded(stale, Box::new(Ok(info))));
    assert!(state.detail.is_none());
}

#[test]
fn enter_on_a_file_opens_the_diff_and_escape_leaves_it_before_the_tab() {
    let mut state = opened(&["aaaaaaa"], 0);
    show_detail(&mut state, "aaaaaaa", &["a.txt", "b.txt"]);
    press(&mut state, "enter");
    assert_eq!(area(&state), Area::Files);
    press(&mut state, "down enter");
    let shown = state.diff.as_ref().expect("diff opened");
    assert_eq!(shown.file, 1);
    assert_eq!(shown.files.len(), 2);

    assert_eq!(press(&mut state, "esc"), []);
    assert!(state.diff.is_none());
    assert_eq!(press(&mut state, "esc"), []);
    assert_eq!(area(&state), Area::Commits);
    assert_eq!(press(&mut state, "esc"), [Action::Close]);
    assert!(!state.is_open());
}

#[test]
fn the_other_file_keys_stay_inside_the_commit() {
    let mut state = opened(&["aaaaaaa"], 0);
    show_detail(&mut state, "aaaaaaa", &["a.txt", "b.txt"]);
    open_file(&mut state, "a.txt");
    send(&mut state, Message::PreviousFile);
    assert_eq!(state.diff.as_ref().map(|shown| shown.file), Some(0));
    send(&mut state, Message::NextFile);
    send(&mut state, Message::NextFile);
    assert_eq!(state.diff.as_ref().map(|shown| shown.file), Some(1));
}

#[test]
fn f3_asks_for_the_file_of_the_diff_in_the_repository() {
    let mut state = opened(&["aaaaaaa"], 0);
    show_detail(&mut state, "aaaaaaa", &["src/a.txt"]);
    open_file(&mut state, "src/a.txt");
    assert_eq!(
        send(&mut state, Message::ViewFile),
        Some(Action::ViewFile(Path::new("/repo").join("src/a.txt")))
    );
}

#[test]
fn the_diff_options_toggle_without_leaving_the_diff() {
    let mut state = opened(&["aaaaaaa"], 0);
    show_detail(&mut state, "aaaaaaa", &["a.txt"]);
    open_file(&mut state, "a.txt");
    send(&mut state, Message::SetUnified(true));
    send(&mut state, Message::ToggleIgnoreWhitespace);
    let shown = state.diff.as_ref().expect("diff");
    assert!(shown.unified);
    assert!(shown.ignore_whitespace);
}

#[test]
fn hunks_step_within_the_diff() {
    let mut state = opened(&["aaaaaaa"], 0);
    show_detail(&mut state, "aaaaaaa", &["a.txt"]);
    open_file(&mut state, "a.txt");
    let (generation, _) = state.loads.diff.begin();
    let hunk = |start| ncrs_git::DiffHunk {
        old_start: start,
        new_start: start,
        rows: Vec::new(),
        context: String::new(),
    };
    let diff = FileDiff {
        path: "a.txt".to_owned(),
        hunks: vec![hunk(1), hunk(20)],
        ..FileDiff::default()
    };
    send(
        &mut state,
        Message::DiffLoaded(
            generation,
            Box::new(Ok(crate::image_preview::with_preview(diff))),
        ),
    );
    send(&mut state, Message::NextHunk);
    send(&mut state, Message::NextHunk);
    assert_eq!(state.diff.as_ref().map(|shown| shown.hunk), Some(1));
    send(&mut state, Message::PreviousHunk);
    assert_eq!(state.diff.as_ref().map(|shown| shown.hunk), Some(0));
}

#[test]
fn enter_on_a_worktree_asks_to_open_it_as_a_git_tab() {
    let mut state = opened(&["aaaaaaa"], 0);
    on_side(&mut state, SidebarItem::Worktree(1));
    assert_eq!(
        press(&mut state, "enter"),
        [Action::OpenWorktreeTab(PathBuf::from("/repo-feature"))]
    );
}

#[test]
fn a_section_header_folds_its_entries() {
    let mut state = opened(&["aaaaaaa"], 0);
    let before = state.sidebar_items().len();
    on_side(&mut state, SidebarItem::Header(Section::Worktrees));
    press(&mut state, "enter");
    assert_eq!(state.sidebar_items().len(), before - 2);
    press(&mut state, "enter");
    assert_eq!(state.sidebar_items().len(), before);
}

#[test]
fn a_new_filter_keeps_the_commit_under_the_cursor_or_its_place() {
    let mut state = opened(&["aaaaaaa", "bbbbbbb"], 0);
    press(&mut state, "down");
    filter(&mut state, "fix");
    assert_eq!(state.commits.filter(), "fix");
    log_read(&mut state, &["ccccccc", "ddddddd", "bbbbbbb"]);
    assert_eq!(state.commit_place(), 2, "its commit is still there");
    log_read(&mut state, &["ccccccc"]);
    assert_eq!(state.commit_place(), 0, "its commit is gone");
    assert!(state.detail.is_none());
    show_detail(&mut state, "ccccccc", &["a.txt"]);
    assert!(state.detail.is_some());
    log_read(&mut state, &[]);
    assert!(state.detail.is_none(), "no commit is left to show");
}

#[test]
fn the_tree_mode_lists_folders_before_their_files() {
    let mut state = opened(&["aaaaaaa"], 0);
    show_detail(&mut state, "aaaaaaa", &["src/a.rs", "src/b.rs", "z.txt"]);
    state.tree_mode = true;
    let rows = state.detail_rows();
    assert_eq!(rows.len(), 4);
    assert!(
        matches!(&rows[0], crate::state::DetailRow::Folder { depth: 0, name } if name == "src")
    );
    assert!(matches!(
        &rows[3],
        crate::state::DetailRow::File {
            depth: 0,
            index: 2,
            ..
        }
    ));
}

#[test]
fn the_tab_is_titled_with_the_repository_and_has_none_while_closed() {
    let mut state = opened(&["aaaaaaa"], 0);
    assert_eq!(
        tab_title(&state, Language::English),
        Some("Git \u{b7} repo".to_owned())
    );
    send(&mut state, Message::Close);
    assert_eq!(tab_title(&state, Language::English), None);
}

pub fn pressed(key: Key, held: Modifiers, context: KeyContext) -> Option<Message> {
    git_view_key(&GitKeys::default(), &key, held, context, false)
}

/// The commit list has the keys and nothing lies over it.
pub const PLAIN: KeyContext = KeyContext {
    mode: KeyMode::List,
    area: Some(Area::Commits),
    in_diff: false,
    list_hidden: false,
    picker_open: false,
    sync_menu_open: false,
    cleanup_open: false,
    commit_field: false,
};

#[test]
fn behind_the_open_pull_menu_no_shortcut_of_the_tab_acts() {
    let open = KeyContext {
        sync_menu_open: true,
        ..PLAIN
    };
    let enter = Key::Named(iced::keyboard::key::Named::Enter);
    let push = character("u");
    for (key, held) in [
        (enter.clone(), Modifiers::COMMAND),
        (push, Modifiers::COMMAND | Modifiers::SHIFT),
    ] {
        assert!(pressed(key.clone(), held, PLAIN).is_some());
        assert_eq!(pressed(key, held, open), None);
    }
    let run = Message::Key(ncrs_ui_kit::page::keys::PageKey::Enter);
    assert_eq!(pressed(enter, Modifiers::empty(), open), Some(run));
}

pub fn character(letter: &str) -> Key {
    Key::Character(letter.into())
}

#[test]
fn keys_map_to_messages_and_the_filter_keeps_the_letters() {
    let none = Modifiers::empty();
    let plain = PLAIN;
    let in_diff = KeyContext {
        in_diff: true,
        ..plain
    };
    let typing = KeyContext {
        mode: KeyMode::Field,
        ..plain
    };
    let dialog = KeyContext {
        mode: KeyMode::Text,
        ..plain
    };
    assert_eq!(
        pressed(Key::Named(Named::ArrowDown), none, plain),
        Some(Message::Key(PageKey::Move(Rows::Down)))
    );
    assert_eq!(
        pressed(character("/"), none, plain),
        Some(Message::Key(PageKey::Find))
    );
    assert_eq!(pressed(character("n"), none, plain), None);
    assert_eq!(
        pressed(character("n"), none, in_diff),
        Some(Message::NextHunk)
    );
    assert_eq!(
        pressed(Key::Named(Named::ArrowDown), Modifiers::COMMAND, in_diff),
        Some(Message::NextFile)
    );
    let title = KeyContext {
        area: Some(Area::Wip(WipFocus::Title)),
        commit_field: true,
        ..plain
    };
    assert_eq!(
        pressed(Key::Named(Named::ArrowDown), Modifiers::COMMAND, title),
        None,
        "the field keeps the keyboard"
    );
    // The arrows move the list also while the filter is typed.
    assert_eq!(
        pressed(Key::Named(Named::ArrowDown), none, typing),
        Some(Message::Key(PageKey::Move(Rows::Down)))
    );
    assert_eq!(pressed(character("n"), none, typing), None);
    // A dialog over the tab takes every key but Enter.
    assert_eq!(
        pressed(Key::Named(Named::Enter), none, dialog),
        Some(Message::Key(PageKey::Enter))
    );
    assert_eq!(pressed(Key::Named(Named::ArrowDown), none, dialog), None);
    assert_eq!(pressed(Key::Named(Named::Tab), none, dialog), None);
    let question = KeyContext {
        mode: KeyMode::Question,
        ..plain
    };
    let side = |right| PageKey::Side {
        right,
        coarse: false,
    };
    for (named, held, meant) in [
        (Named::ArrowLeft, none, side(false)),
        (Named::ArrowRight, none, side(true)),
        (Named::Tab, none, PageKey::NextStop { back: false }),
        (
            Named::Tab,
            Modifiers::SHIFT,
            PageKey::NextStop { back: true },
        ),
        (Named::Enter, none, PageKey::Enter),
        (Named::Escape, none, PageKey::Escape),
    ] {
        assert_eq!(
            pressed(Key::Named(named), held, question),
            Some(Message::Key(meant))
        );
    }
}

#[test]
fn the_jump_keys_do_not_fire_while_typing_and_work_otherwise() {
    let none = Modifiers::empty();
    let plain = PLAIN;
    let typing = KeyContext {
        mode: KeyMode::Field,
        ..plain
    };
    assert_eq!(
        pressed(character("h"), none, plain),
        Some(Message::JumpToHead)
    );
    assert_eq!(
        pressed(character("w"), none, plain),
        Some(Message::JumpToWip)
    );
    assert_eq!(
        pressed(character("t"), none, plain),
        Some(Message::ToggleTreeKey)
    );
    assert_eq!(
        pressed(Key::Named(Named::Backspace), none, plain),
        Some(Message::GoToParent)
    );
    for letter in ["h", "w", "t"] {
        assert_eq!(pressed(character(letter), none, typing), None);
    }
}

#[test]
fn an_open_picker_keeps_the_arrows_enter_and_its_two_keys() {
    let none = Modifiers::empty();
    let open = KeyContext {
        picker_open: true,
        ..PLAIN
    };
    assert_eq!(
        pressed(Key::Named(Named::ArrowDown), none, open),
        Some(Message::Key(PageKey::Move(Rows::Down)))
    );
    assert_eq!(
        pressed(Key::Named(Named::Enter), none, open),
        Some(Message::PickerSubmit)
    );
    // Cmd+Enter commits elsewhere and means "stash and switch" here.
    assert_eq!(
        pressed(Key::Named(Named::Enter), Modifiers::COMMAND, open),
        Some(Message::PickerEnterWithStash)
    );
    // The letters go to the search field.
    assert_eq!(pressed(character("h"), none, open), None);
}

#[test]
fn a_focused_splitter_moves_by_16_and_with_shift_by_64() {
    for (steps, split, right_means) in [
        ("shift+tab", Split::Sidebar, Direction::Wider),
        ("tab", Split::Detail, Direction::Narrower),
    ] {
        let mut state = opened(&["aaaaaaa"], 0);
        press(&mut state, steps);
        let mut meant = |named, held| {
            let on_bar = state.key_context();
            let Some(Message::Key(key)) = pressed(Key::Named(named), held, on_bar) else {
                panic!("a bar takes the keys every page knows");
            };
            state.focus.key(key, &tab_stops(&state))
        };
        assert_eq!(
            meant(Named::ArrowRight, Modifiers::empty()),
            BarKey::Split(SplitMessage::Nudge(split, Step::Fine, right_means))
        );
        assert_eq!(
            meant(Named::ArrowRight, Modifiers::SHIFT),
            BarKey::Split(SplitMessage::Nudge(split, Step::Coarse, right_means))
        );
        assert_eq!(
            meant(Named::Home, Modifiers::empty()),
            BarKey::Split(SplitMessage::Reset(split))
        );
    }
}

#[test]
fn a_click_on_a_worktree_only_selects_it_and_a_double_click_opens_it() {
    let mut state = opened(&["aaaaaaa"], 0);
    let row = SideRow::Worktree(PathBuf::from("/repo-feature"));
    let pointed = |sent| Message::Sidebar(sent);
    assert_eq!(
        send(&mut state, pointed(PageMessage::Pressed(row.clone()))),
        None
    );
    assert_eq!(state.sidebar.list().key(), Some(&row));
    press(&mut state, "cmd+backspace");
    assert!(matches!(
        &state.actions.dialog,
        Some(Dialog::Ask(Question::RemoveWorktree { path, .. }, _))
            if path == Path::new("/repo-feature")
    ));
    assert_eq!(
        send(&mut state, pointed(PageMessage::Opened(row))),
        Some(Action::OpenWorktreeTab(PathBuf::from("/repo-feature")))
    );
}

fn with_remotes(state: &mut State, remotes: &[&str]) {
    let mut overview = state.overview.clone().expect("refs are loaded");
    overview.remote = remotes.iter().map(|name| (*name).to_owned()).collect();
    let (generation, _) = state.loads.refs.begin();
    let _ = update(
        state,
        Message::RefsLoaded(generation, Box::new(Ok(overview))),
        &CTX,
    );
}

fn with_open_remotes(state: &mut State, remotes: &[&str]) {
    with_remotes(state, remotes);
    fold_row(state, SidebarItem::Header(Section::Remotes));
}

fn fold_row(state: &mut State, wanted: SidebarItem) -> Option<Action> {
    let row = state.side_row(wanted)?;
    send(state, Message::Sidebar(PageMessage::Folded(row)))
}

#[test]
fn remote_branches_are_listed_under_their_remote_without_its_prefix() {
    let mut state = opened(&["aaaaaaa"], 0);
    with_open_remotes(&mut state, &["origin/main", "origin/dev", "upstream/main"]);
    let remotes_at = |shown: &State| {
        shown
            .sidebar_items()
            .into_iter()
            .skip_while(|item| *item != SidebarItem::Header(Section::Remotes))
            .take_while(|item| *item != SidebarItem::Header(Section::Tags))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        remotes_at(&state),
        [
            SidebarItem::Header(Section::Remotes),
            SidebarItem::RemoteHeader(0),
            SidebarItem::Remote(0),
            SidebarItem::Remote(1),
            SidebarItem::RemoteHeader(1),
            SidebarItem::Remote(2),
        ]
    );
    let overview = state.overview.as_ref().expect("refs");
    let groups = remote_groups(overview);
    assert_eq!(groups[0].name, "origin");
    assert_eq!(groups[0].branches, [(0, "main"), (1, "dev")]);
    assert_eq!(groups[1].name, "upstream");

    fold_row(&mut state, SidebarItem::RemoteHeader(0));
    assert_eq!(
        remotes_at(&state),
        [
            SidebarItem::Header(Section::Remotes),
            SidebarItem::RemoteHeader(0),
            SidebarItem::RemoteHeader(1),
            SidebarItem::Remote(2),
        ]
    );
}

#[test]
fn the_arrow_keys_walk_every_visible_sidebar_row_once() {
    let mut state = opened(&["aaaaaaa"], 0);
    with_open_remotes(&mut state, &["origin/main", "origin/dev", "upstream/main"]);
    fold_row(&mut state, SidebarItem::RemoteHeader(1));
    let items = state.sidebar_items();
    on_side(&mut state, items[0]);
    let place = |shown: &State| shown.sidebar.list().index(&shown.sidebar_stops());
    let mut walked = vec![items[place(&state)]];
    for _ in 1..items.len() {
        press(&mut state, "down");
        walked.push(state.sidebar_items()[place(&state)]);
    }
    assert_eq!(walked, items);
    press(&mut state, "down");
    assert_eq!(place(&state), items.len() - 1, "stops at the end");
}

#[test]
fn left_and_right_fold_a_remote_and_ask_the_app_to_remember_it() {
    let mut state = opened(&["aaaaaaa"], 0);
    with_open_remotes(&mut state, &["origin/main", "upstream/main"]);
    on_side(&mut state, SidebarItem::Remote(0));
    assert_eq!(press(&mut state, "left"), [], "to the remote of the branch");
    assert_eq!(
        press(&mut state, "left"),
        [Action::FoldsChanged {
            root: PathBuf::from("/repo"),
            folded: vec!["remote:origin".to_owned(), "seen:remotes".to_owned()],
        }]
    );
    assert!(!state.sidebar_items().contains(&SidebarItem::Remote(0)));
    assert!(matches!(
        press(&mut state, "right").as_slice(),
        [Action::FoldsChanged { folded: now, .. }] if *now == ["seen:remotes"]
    ));
    assert!(state.sidebar_items().contains(&SidebarItem::Remote(0)));
}

#[test]
fn folded_groups_come_back_when_the_repository_is_opened_again() {
    let mut state = opened(&["aaaaaaa"], 0);
    with_open_remotes(&mut state, &["origin/main"]);
    fold_row(&mut state, SidebarItem::Header(Section::Tags));
    fold_row(&mut state, SidebarItem::RemoteHeader(0));
    let Some(Action::FoldsChanged { root, folded }) =
        fold_row(&mut state, SidebarItem::Header(Section::Remotes))
    else {
        panic!("folding asks the app to remember");
    };
    assert_eq!(folded, ["remote:origin", "remotes", "seen:remotes", "tags"]);

    let remembered = Ctx {
        folded,
        ..Ctx::new(Language::English)
    };
    let mut reopened = State::default();
    drop(open(&mut reopened, root, "repo".to_owned(), &remembered));
    let shut = |shown: &State, head: SideRow| !shown.is_head_open(&head);
    let origin = SideRow::Remote("origin".to_owned());
    assert!(shut(&reopened, origin.clone()));
    assert!(shut(&reopened, SideRow::Section(Section::Tags)));
    assert!(shut(&reopened, SideRow::Section(Section::Remotes)));
    assert!(!shut(&reopened, SideRow::Section(Section::Local)));

    let mut other = State::default();
    drop(open(
        &mut other,
        PathBuf::from("/elsewhere"),
        "elsewhere".to_owned(),
        &Ctx::new(Language::English),
    ));
    assert!(shut(&other, SideRow::Section(Section::Remotes)));
    assert!(!shut(&other, origin));
    assert!(!shut(&other, SideRow::Section(Section::Tags)));
}

#[test]
fn remotes_start_shut_until_the_user_has_chosen() {
    let mut fresh = State::default();
    drop(open(&mut fresh, PathBuf::from("/a"), "a".to_owned(), &CTX));
    let (generation, _) = fresh.loads.refs.begin();
    drop(update(
        &mut fresh,
        Message::RefsLoaded(generation, Box::new(Ok(RefsOverview::default()))),
        &CTX,
    ));
    assert!(!fresh.is_head_open(&SideRow::Section(Section::Remotes)));

    let chosen = Ctx {
        folded: vec!["seen:remotes".to_owned()],
        ..Ctx::new(Language::English)
    };
    let mut kept_open = State::default();
    drop(open(
        &mut kept_open,
        PathBuf::from("/a"),
        "a".to_owned(),
        &chosen,
    ));
    assert_eq!(kept_open.folded_keys(), ["seen:remotes"], "nothing is shut");

    with_remotes(&mut fresh, &["origin/main"]);
    let Some(Action::FoldsChanged { folded, .. }) =
        fold_row(&mut fresh, SidebarItem::Header(Section::Remotes))
    else {
        panic!("opening a group asks the app to remember");
    };
    assert!(folded.contains(&"seen:remotes".to_owned()));
}

fn with_branches(state: &mut State, names: &[&str]) {
    let mut overview = state.overview.clone().expect("refs are loaded");
    overview.local = names
        .iter()
        .enumerate()
        .map(|(at, name)| ncrs_git::BranchInfo {
            name: (*name).to_owned(),
            is_current: at == 0,
            ..ncrs_git::BranchInfo::default()
        })
        .collect();
    let (generation, _) = state.loads.refs.begin();
    drop(update(
        state,
        Message::RefsLoaded(generation, Box::new(Ok(overview))),
        &CTX,
    ));
}

#[test]
fn the_branch_picker_filters_and_enter_switches() {
    let mut state = opened(&["aaaaaaa"], 0);
    with_branches(&mut state, &["main", "fix/rundung", "release/1.4"]);
    drop(send(
        &mut state,
        Message::OpenPicker(crate::picker::PickerKind::Branch),
    ));
    send(&mut state, Message::PickerQuery("rund".to_owned()));
    let rows = crate::picker::visible(&state);
    assert_eq!(rows.len(), 2, "the match and the row for a new branch");
    send(&mut state, Message::PickerSubmit);
    assert!(state.picker.is_none());
    assert!(state.actions.busy.is_some());
}

#[test]
fn a_locked_picker_keeps_its_list_open_and_starts_nothing() {
    let mut state = opened(&["aaaaaaa"], 0);
    with_branches(&mut state, &["main", "fix/rundung"]);
    state.actions.unavailable = Some(crate::actions::Unavailable::Sandbox);
    drop(send(
        &mut state,
        Message::OpenPicker(crate::picker::PickerKind::Branch),
    ));
    send(&mut state, Message::PickerQuery("fix".to_owned()));
    send(&mut state, Message::PickerSubmit);
    assert!(state.picker.is_some());
    assert!(state.actions.busy.is_none());
}

#[test]
fn the_repository_picker_opens_another_repository_but_not_the_same() {
    let mut state = opened(&["aaaaaaa"], 0);
    let ctx = Ctx {
        repositories: vec![crate::picker::RepoEntry {
            name: "other".to_owned(),
            path: PathBuf::from("/other"),
        }],
        ..Ctx::new(Language::English)
    };
    drop(update(
        &mut state,
        Message::OpenPicker(crate::picker::PickerKind::Repository),
        &ctx,
    ));
    let rows = crate::picker::visible(&state);
    let other = rows
        .iter()
        .find(|row| row.label == "other")
        .expect("the known repository is listed");
    let (_, action) = update(&mut state, Message::PickerPressed(other.id), &ctx);
    assert_eq!(
        action,
        Some(Action::OpenRepository(PathBuf::from("/other")))
    );

    drop(update(
        &mut state,
        Message::OpenPicker(crate::picker::PickerKind::Repository),
        &ctx,
    ));
    let current = crate::picker::visible(&state)
        .into_iter()
        .find(|row| row.current)
        .expect("the open repository is listed");
    let (_, picked) = update(&mut state, Message::PickerPressed(current.id), &ctx);
    assert_eq!(picked, None);
}

#[test]
fn the_jump_keys_find_the_head_and_the_parent() {
    let mut state = opened(&["aaaaaaa", "bbbbbbb", "ccccccc"], 0);
    if let Some(log) = state.log.as_mut() {
        log.head = Some("ccccccc".to_owned());
    }
    send(&mut state, Message::JumpToHead);
    assert_eq!(state.commit_place(), 2);
    send(&mut state, Message::JumpToCommit("aaaaaaa".to_owned()));
    assert_eq!(state.commit_place(), 0);
    send(&mut state, Message::JumpToCommit("zzzzzzz".to_owned()));
    assert_eq!(state.commit_place(), 0, "an unknown commit changes nothing");
    assert_eq!(state.pending_jump, None);
}

#[test]
fn a_commit_not_loaded_yet_is_waited_for() {
    let mut state = opened(&["aaaaaaa"], 0);
    if let Some(log) = state.log.as_mut() {
        log.has_more = true;
    }
    send(&mut state, Message::JumpToCommit("ddddddd".to_owned()));
    assert_eq!(state.pending_jump.as_deref(), Some("ddddddd"));
}

#[test]
fn the_sidebar_lists_the_worktrees_after_the_branches() {
    let state = opened(&["aaaaaaa"], 0);
    let items = state.sidebar_items();
    assert_eq!(items.first(), Some(&SidebarItem::Header(Section::Local)));
    assert!(items.contains(&SidebarItem::Header(Section::Worktrees)));
}

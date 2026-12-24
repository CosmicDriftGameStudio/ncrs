//! The states of the Git tab for the key table.

use ncrs_git::{
    BranchInfo, ChangeKind, ChangedFile, CleanupBranch, CleanupList, CleanupReason, CommitDetail,
    GraphRow, Log, LogCommit, RefsOverview, WorktreeInfo,
};
use ncrs_git_view::actions::{Dialog, LocalChanges, Question, TagDraft, WipFocus};
use ncrs_git_view::cleanup::{CleanupDialog, Phase};
use ncrs_git_view::panes::Split;
use ncrs_git_view::state::{Area, DiffState, Subject};
use ncrs_git_view::sync_menu::SyncKind;
use ncrs_git_view::{Message as GitMessage, PickerKind};
use ncrs_ui_kit::page::keys::{KeyMode, PageKey};
use ncrs_ui_kit::page::list_page::PageMessage;

use super::send;
use crate::app::*;

const COMMIT: &str = "aaaaaaaaaaaa";

fn changed_file(path: &str) -> ChangedFile {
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

/// A repository with one commit, the cursor on it, and one local change on each side.
pub(in crate::app::tests::page_keys_tests) fn git_state() -> ncrs_git_view::State {
    let ctx = ncrs_git_view::Ctx::new(Language::English);
    let mut state = ncrs_git_view::State {
        root: Some(PathBuf::from("/repo")),
        name: "repo".to_owned(),
        ..Default::default()
    };
    let log = Log {
        commits: vec![LogCommit {
            id: COMMIT.to_owned(),
            short: "aaaaaaa".to_owned(),
            parents: Vec::new(),
            author: "Test".to_owned(),
            time: 0,
            summary: "first".to_owned(),
            refs: Vec::new(),
            is_merge: false,
            graph: GraphRow::default(),
        }],
        has_more: false,
        lane_count: 1,
        head: None,
    };
    let refs = RefsOverview {
        local: vec![BranchInfo {
            name: "main".to_owned(),
            is_current: true,
            ..Default::default()
        }],
        worktrees: vec![WorktreeInfo {
            path: PathBuf::from("/repo"),
            branch: Some("main".to_owned()),
            wip: 2,
            is_main: true,
            is_current: true,
            ..Default::default()
        }],
        ..Default::default()
    };
    let detail = CommitDetail {
        id: COMMIT.to_owned(),
        short: "aaaaaaa".to_owned(),
        parents: Vec::new(),
        author: "Test".to_owned(),
        time: 0,
        author_time: 0,
        committer: String::new(),
        committer_time: 0,
        message: "first".to_owned(),
        files: vec![changed_file("a.rs")],
    };
    let (log_generation, _) = state.loads.log.begin();
    let logged = GitMessage::LogLoaded(log_generation, Box::new(Ok(log)));
    drop(ncrs_git_view::update(&mut state, logged, &ctx));
    let (refs_generation, _) = state.loads.refs.begin();
    let referenced = GitMessage::RefsLoaded(refs_generation, Box::new(Ok(refs)));
    drop(ncrs_git_view::update(&mut state, referenced, &ctx));
    git_cursor(&mut state, 1);
    let (detail_generation, _) = state.loads.detail.begin();
    let detailed = GitMessage::DetailLoaded(detail_generation, Box::new(Ok(detail)));
    drop(ncrs_git_view::update(&mut state, detailed, &ctx));
    state.actions.local = Some(LocalChanges {
        unstaged: vec![changed_file("a.rs")],
        staged: vec![changed_file("b.rs")],
        ..Default::default()
    });
    state
}

pub(in crate::app::tests::page_keys_tests) fn git_cursor(
    state: &mut ncrs_git_view::State,
    place: usize,
) {
    state.refresh_commit_stops();
    let row = state.row_at(place).unwrap();
    let ctx = ncrs_git_view::Ctx::new(Language::English);
    let pressed = GitMessage::Commits(PageMessage::Pressed(row));
    drop(ncrs_git_view::update(state, pressed, &ctx));
}

pub(in crate::app::tests::page_keys_tests) fn git_with(
    change: impl FnOnce(&mut ncrs_git_view::State),
) -> App {
    let mut state = git_state();
    change(&mut state);
    let app = App::with_fixed_panels().showing_git_for_test(state);
    assert!(app.shown_git_tab().is_some());
    app
}

pub(in crate::app::tests::page_keys_tests) fn git_area(area: Area) -> App {
    let app = git_with(|state| state.focus.go_to(area));
    let state = shown_git(&app);
    let stops = ncrs_git_view::tab_stops(state);
    assert!(state.focus.has_keys(area, &stops));
    app
}

/// Tab goes on until the bar has the keys.
pub(in crate::app::tests::page_keys_tests) fn git_bar(split: Split) -> App {
    git_with(|state| {
        if matches!(split, Split::Unstaged | Split::CommitBox) {
            git_cursor(state, 0);
        }
        let ctx = ncrs_git_view::Ctx::new(Language::English);
        let reached = (0..12).any(|_| {
            let tab = GitMessage::Key(PageKey::NextStop { back: false });
            drop(ncrs_git_view::update(state, tab, &ctx));
            let bar = state.focus.bar(&ncrs_git_view::tab_stops(state));
            bar.is_some_and(|(shown, _, _)| shown == split)
        });
        assert!(reached, "Tab never came to {split:?}");
    })
}

fn shown_git(app: &App) -> &ncrs_git_view::State {
    app.git_tabs.get(app.shown_git_tab().unwrap()).unwrap()
}

pub(in crate::app::tests::page_keys_tests) fn git_after(message: GitMessage) -> App {
    let mut app = git_area(Area::Commits);
    let id = app.shown_git_tab().unwrap();
    send(&mut app, Message::GitView(id, message));
    app
}

pub(in crate::app::tests::page_keys_tests) fn git_commit_title() -> App {
    let app = git_with(|state| {
        git_cursor(state, 0);
        state.focus.go_to(Area::Wip(WipFocus::Title));
    });
    assert!(shown_git(&app).key_context().commit_field);
    app
}

pub(in crate::app::tests::page_keys_tests) fn git_diff() -> App {
    let app = git_with(|state| {
        let subject = Subject::Commit(COMMIT.to_owned());
        state.diff = Some(DiffState::new(subject, vec![changed_file("a.rs")], 0));
    });
    assert!(shown_git(&app).key_context().in_diff);
    app
}

pub(in crate::app::tests::page_keys_tests) fn git_filter() -> App {
    let app = git_after(GitMessage::Key(PageKey::Find));
    assert_eq!(shown_git(&app).key_context().mode, KeyMode::Field);
    app
}

pub(in crate::app::tests::page_keys_tests) fn git_picker() -> App {
    let app = git_after(GitMessage::OpenPicker(PickerKind::Branch));
    assert!(shown_git(&app).picker.is_some());
    app
}

pub(in crate::app::tests::page_keys_tests) fn git_dialog() -> App {
    git_with(|state| {
        state.actions.dialog = Some(Dialog::Tag(TagDraft {
            name: String::new(),
            sha: COMMIT.to_owned(),
            problem: None,
        }));
    })
}

pub(in crate::app::tests::page_keys_tests) fn git_question() -> App {
    git_with(|state| {
        state.actions.dialog = Some(Dialog::ask(Question::DropStash {
            sha: COMMIT.to_owned(),
            message: "half done".to_owned(),
        }));
    })
}

pub(in crate::app::tests::page_keys_tests) fn one_merged_branch() -> CleanupList {
    CleanupList {
        branches: vec![CleanupBranch {
            name: "fix".to_owned(),
            sha: COMMIT.to_owned(),
            reason: CleanupReason::InDefault,
            upstream: None,
            tip_time: 0,
            remote_tip: None,
        }],
        ..Default::default()
    }
}

pub(in crate::app::tests::page_keys_tests) fn git_cleanup() -> App {
    git_with(|state| {
        let dialog = CleanupDialog {
            phase: Phase::Ready,
            list: one_merged_branch(),
            rows: Default::default(),
            fetch_error: None,
            report: None,
            main: "main".to_owned(),
        };
        state.actions.dialog = Some(Dialog::Cleanup(Box::new(dialog)));
    })
}

pub(in crate::app::tests::page_keys_tests) fn git_pull_menu() -> App {
    let app = git_after(GitMessage::OpenSyncMenu(SyncKind::Pull));
    assert!(shown_git(&app).actions.sync_menu.is_some());
    app
}

pub(in crate::app::tests::page_keys_tests) fn git_commit_menu() -> App {
    let app = git_after(GitMessage::Key(PageKey::Menu));
    assert!(shown_git(&app).commits.menu().is_some());
    app
}

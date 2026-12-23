//! A tab with repositories that need no folder on disk: the list is written to
//! a `repos.toml`, and the states are injected as reads.

#![allow(
    dead_code,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test support: each test file uses some of it; a failing unwrap is the signal"
)]

use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use ncrs_git::{RepoSummary, WorktreeSummary};
use ncrs_i18n::Language;
use ncrs_repos::{
    open, repos_key, tab_stops, update, Action, AppKey, Ctx, Done, Executed, GroupKey, Message,
    Origin, Reading, RepoStop, Split, State, Store, Ui,
};
use ncrs_ui_kit::page::list_page::PageMessage;
use ncrs_ui_kit::page::test_support::Rig;

pub const ROOT: &str = "/Users/marc/code";
pub const HOME: &str = "/Users/marc";
/// The clock of every test: a fixed moment, so "fetched 3 hours ago" does not move.
pub fn now() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_790_000_000)
}

pub fn repo(name: &str) -> PathBuf {
    Path::new(ROOT).join(name)
}

pub fn summary(behind: u32, ahead: u32, changed: usize) -> RepoSummary {
    RepoSummary {
        branch: Some("main".to_owned()),
        default_branch: Some("main".to_owned()),
        behind,
        ahead,
        changed,
        fetched_at: Some(now() - Duration::from_secs(3 * 3_600)),
        ..RepoSummary::default()
    }
}

pub fn with_worktree(mut base: RepoSummary, at: &str, branch: &str) -> RepoSummary {
    base.worktrees.push(WorktreeSummary {
        path: repo(at),
        branch: Some(branch.to_owned()),
    });
    base
}

pub fn read(summary: RepoSummary) -> Reading {
    Reading::Read(Box::new(summary))
}

type Tab = Rig<State, Ctx, Message, Action>;

pub struct Fixture {
    pub dir: tempfile::TempDir,
    pub rig: Tab,
}

impl Fixture {
    /// A repository of the run of this tab ended.
    pub fn step_done(&mut self, path: PathBuf, executed: Executed) {
        let job = self.state.job;
        self.send(done(Done::StepDone(job, path, Box::new(executed))));
    }
}

impl Deref for Fixture {
    type Target = Tab;

    fn deref(&self) -> &Tab {
        &self.rig
    }
}

impl DerefMut for Fixture {
    fn deref_mut(&mut self) -> &mut Tab {
        &mut self.rig
    }
}

fn pressed(state: &State, ctx: &Ctx, key: &Key, held: Modifiers) -> Option<Message> {
    let app_key = (*key == Key::Named(Named::ContextMenu)).then_some(AppKey::ContextMenu);
    repos_key(&ctx.keys, state.key_mode(), key, held, app_key)
}

pub fn ui(message: Ui) -> Message {
    Message::Ui(message)
}

pub fn done(message: Done) -> Message {
    Message::Done(message)
}

pub fn row(name: &str) -> RepoStop {
    RepoStop::Row(repo(name))
}

pub fn found_here() -> RepoStop {
    RepoStop::Group(GroupKey::FoundIn(PathBuf::from(ROOT)))
}

/// The rows of the list as it is shown.
pub fn shown(state: &State) -> Vec<PathBuf> {
    let paths = state.stops().into_iter().filter_map(|stop| match stop.key {
        RepoStop::Row(path) => Some(path),
        RepoStop::Group(_) => None,
    });
    paths.collect()
}

/// The bar that has the keys.
pub fn bar(state: &State) -> Option<Split> {
    state.focus.bar(&tab_stops(state)).map(|(bar, ..)| bar)
}

/// `names` as found repos under [`ROOT`]; the first `favourites` are favourites.
pub fn fixture(names: &[&str], favourites: usize) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("repos.toml");
    let mut store = Store::default();
    for (index, name) in names.iter().enumerate() {
        store.add(repo(name), Origin::Found, Some(PathBuf::from(ROOT)));
        if index < favourites {
            store.toggle_favourite(&repo(name));
        }
    }
    store.write(&file).unwrap();
    let mut ctx = Ctx::new(Language::English);
    ctx.file = Some(file);
    ctx.now = now();
    ctx.home = Some(PathBuf::from(HOME));
    ctx.settings.learn_from_panel = true;
    ctx.settings.concurrency = 2;
    let (mut state, _task) = open(&ctx);
    for name in names {
        let _ = update(
            &mut state,
            done(Done::SummaryRead(
                repo(name),
                Box::new(read(summary(0, 0, 0))),
            )),
            &ctx,
        );
    }
    let rig = Rig {
        state,
        ctx,
        key: pressed,
        update: |tab, message, around| update(tab, message, around).1,
        answers: |_| None,
    };
    Fixture { dir, rig }
}

impl Fixture {
    pub fn page(&mut self, message: PageMessage<RepoStop>) -> Vec<Action> {
        self.send(Message::Page(message))
    }

    pub fn click(&mut self, name: &str) {
        self.page(PageMessage::Pressed(row(name)));
    }

    pub fn tick(&mut self, name: &str) {
        self.page(PageMessage::Ticked(row(name)));
    }

    /// Picks the entry at `place` of the menu of a row.
    pub fn pick(&mut self, name: &str, place: usize) -> Vec<Action> {
        self.page(PageMessage::MenuAt(row(name)));
        self.page(PageMessage::MenuPressed(place))
    }

    /// Whether the tab leaves `key` to the text field that has it.
    pub fn leaves_to_the_field(&self, key: Named) -> bool {
        pressed(&self.state, &self.ctx, &Key::Named(key), Modifiers::empty()).is_none()
    }

    pub fn reading(&mut self, name: &str, reading: Reading) {
        self.send(done(Done::SummaryRead(repo(name), Box::new(reading))));
    }
}

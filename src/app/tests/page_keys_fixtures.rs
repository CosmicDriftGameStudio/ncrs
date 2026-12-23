//! One app per page state of the key table. Every builder checks that it got there.

use std::time::{Duration, SystemTime};

use ncrs_git::{
    BranchInfo, ChangeKind, ChangedFile, CleanupBranch, CleanupList, CleanupReason, CommitDetail,
    GraphRow, Log, LogCommit, RefsOverview, WorktreeInfo,
};
use ncrs_git_view::actions::{Dialog, LocalChanges, Question, TagDraft, WipFocus};
use ncrs_git_view::cleanup::{CleanupDialog, Phase};
use ncrs_git_view::state::{Area, DiffState, Subject};
use ncrs_git_view::sync_menu::SyncKind;
use ncrs_git_view::{Message as GitMessage, PickerKind};
use ncrs_hermes_ui::activity_page::ActivityPage;
use ncrs_mail_view::{ComposeField, ComposeMessage, Job, Message as MailMessage, Mode, Scope};
use ncrs_monitor::MonitorMessage;
use ncrs_notes::store::{Kind, Note, Scan};
use ncrs_notes::tree::RowKey;
use ncrs_notes::{KeyMode, Message as NotesMessage};
use ncrs_repos::{CleanupMessage, Done, Message as ReposMessage, Origin, Reading, Ui};
use ncrs_space_view::Message as SpaceMessage;
use ncrs_ui_kit::page::keys::{PageKey, Step};
use ncrs_ui_kit::page::list_page::PageMessage;

use crate::app::tests::support::acceptance_b::trouble_source;
use crate::app::tests::support::acceptance_d::{confirm_app, decide_app, monitor_app, platz_app};
use crate::app::tests::support::shots::feed;
use crate::app::*;
use crate::messages::{MenuMessage, SavedQueriesMessage, SettingsFeature};

type NamedPage = (&'static str, fn() -> App);

pub(in crate::app::tests::page_keys_tests) const PAGES: &[NamedPage] = &[
    ("panels", App::with_fixed_panels),
    ("panels, path field", path_field),
    ("panels, command line", command_line),
    ("search", search),
    ("trash", trash),
    ("settings, look", || settings(SettingsFeature::Look)),
    ("settings, index", || settings(SettingsFeature::Index)),
    ("settings, tags", tags),
    ("settings, tags, row menu", tags_menu),
    ("settings, activity", activity),
    ("settings, read errors", read_errors),
    ("settings, reports", reports),
    ("settings, reports, a report is edited", report_edit),
    ("monitor, list", monitor),
    ("monitor, filter", monitor_filter),
    ("monitor, row menu", monitor_menu),
    ("monitor, end-task question", monitor_kill),
    ("monitor, drives", monitor_drives),
    ("monitor, bar", monitor_bar),
    ("viewer, plain", || viewer(false)),
    ("viewer, Markdown", || viewer(true)),
    ("notes, tree", notes),
    ("notes, editor", || {
        notes_in(
            NotesMessage::SetMode(ncrs_notes::Mode::Edit),
            KeyMode::Editing,
        )
    }),
    ("notes, delete question", || {
        notes_in(NotesMessage::Delete, KeyMode::Question)
    }),
    ("notes, renaming", || {
        notes_in(NotesMessage::Rename, KeyMode::Typing)
    }),
    ("notes, row menu", || {
        notes_in(NotesMessage::OpenMenuKey, KeyMode::Menu)
    }),
    ("notes, search", notes_search),
    ("notes, bar", || {
        notes_in(
            NotesMessage::NextStop,
            KeyMode::Bar(ncrs_notes::Split::Sidebar),
        )
    }),
    ("Git, commits", || git_area(Area::Commits)),
    ("Git, sidebar", || git_area(Area::Sidebar)),
    ("Git, sidebar bar", || git_area(Area::SidebarSplit)),
    ("Git, detail bar", || git_area(Area::DetailSplit)),
    ("Git, detail", || git_area(Area::Detail)),
    ("Git, bar between unstaged and staged", || {
        git_area(Area::UnstagedSplit)
    }),
    ("Git, bar above the commit box", || {
        git_area(Area::CommitBoxSplit)
    }),
    ("Git, commit title field", git_commit_title),
    ("Git, diff", git_diff),
    ("Git, filter", git_filter),
    ("Git, branch picker", git_picker),
    ("Git, tag dialog", git_dialog),
    ("Git, delete question", git_question),
    ("Git, clean-up", git_cleanup),
    ("Git, Pull menu", git_pull_menu),
    ("Git, commit menu", git_commit_menu),
    ("Repos, list", repos),
    ("Repos, filter", repos_filter),
    ("Repos, row menu", repos_menu),
    ("Repos, clone dialog", repos_clone),
    ("Repos, login dialog", repos_login),
    ("Repos, clean-up pane", repos_cleanup),
    ("Repos, clean-up question", repos_cleanup_question),
    ("Repos, bar", repos_bar),
    ("Space, list", platz_app),
    ("Space, filter", space_filter),
    ("Space, row menu", space_menu),
    ("Space, delete question", space_confirm),
    ("Space, decide pane", space_decide),
    ("mail, list", mail),
    ("mail, delete question", mail_delete),
    ("mail, folder choice", mail_folder),
    ("mail, row menu", mail_menu),
    ("mail, compose", mail_compose),
    ("mail, compose, draft question", mail_draft_question),
    ("mail, compose, address proposals", mail_proposals),
    ("mail, reading page", mail_reading),
    ("filing, list", filing),
    ("filing, open question", filing_question),
    ("filing, renaming", filing_renaming),
    ("filing, bar", filing_bar),
    ("filing, mails", filing_mails),
    ("command palette over the panels", || {
        palette_over(App::with_fixed_panels())
    }),
    ("command palette over Repos", || palette_over(repos())),
    ("command palette over the monitor", || {
        palette_over(monitor())
    }),
    ("command palette over Git", || {
        palette_over(git_area(Area::Commits))
    }),
    ("command palette over the settings", || {
        palette_over(settings(SettingsFeature::Look))
    }),
    ("quick open", || {
        over_panels(Message::QuickOpen(QuickOpenMessage::Open))
    }),
    ("delete question", || {
        over_panels(Message::Delete { permanent: false })
    }),
    ("delete for good question", || {
        over_panels(Message::Delete { permanent: true })
    }),
    ("context menu of a file", || {
        let app = over_panels(Message::Files(MenuMessage::ContextMenuKey));
        assert!(app.panels.context_menu.is_some());
        app
    }),
    ("key bindings", || {
        over_panels(Message::KeyBindings(KeyBindingsMessage::Open))
    }),
    ("about card over the panels", || {
        about_over(App::with_fixed_panels())
    }),
    ("about card over Repos", || about_over(repos())),
];

fn over(mut app: App, message: Message) -> App {
    send(&mut app, message);
    assert!(app.overlay_is_open());
    app
}

fn over_panels(message: Message) -> App {
    let mut app = App::with_fixed_panels();
    send(&mut app, KeyAction::CursorDown.message());
    over(app, message)
}

fn palette_over(app: App) -> App {
    over(app, Message::CommandPalette(CommandPaletteMessage::Toggle))
}

fn about_over(app: App) -> App {
    over(app, KeyAction::About.message())
}

fn send(app: &mut App, message: Message) {
    drop(app.update(message));
}

fn path_field() -> App {
    let mut app = App::with_fixed_panels();
    send(
        &mut app,
        Message::Panel(PanelMessage::PathFieldInput("/typed".into())),
    );
    assert!(app.panels.path_field.is_some());
    app
}

fn command_line() -> App {
    let mut app = App::with_fixed_panels();
    send(&mut app, Message::CommandLine(CommandLineMessage::Focus));
    assert!(app.command_line.is_focused());
    app
}

fn search() -> App {
    let app = App::with_fixed_search();
    assert!(app.search_has_keys());
    app
}

fn trash() -> App {
    let app = App::with_fixed_trash();
    assert!(app.trash_has_keys());
    app
}

fn settings(feature: SettingsFeature) -> App {
    App::with_settings_open(feature, crate::config::Filing::default())
}

fn tags() -> App {
    App::with_tags(crate::tags_page::fixtures::loaded_page())
}

fn tags_menu() -> App {
    let mut app = tags();
    let page = app.hermes.tags.as_mut().unwrap();
    page.open_row_menu("steuer");
    assert!(page.row_menu().is_some());
    app
}

fn activity() -> App {
    let page = ActivityPage::new().in_utc();
    App::with_activity(page, ncrs_pipeline::Snapshot::off(), SystemTime::UNIX_EPOCH)
}

fn read_errors() -> App {
    App::with_filing_status_page(ncrs_pipeline::Snapshot::off(), SystemTime::UNIX_EPOCH)
}

fn reports() -> App {
    App::with_saved_queries(crate::saved_queries::fixtures::loaded_list())
}

fn report_edit() -> App {
    let mut app = reports();
    send(
        &mut app,
        Message::SavedQueries(SavedQueriesMessage::Edit(0)),
    );
    assert!(app.hermes.saved_queries.as_ref().unwrap().edit_is_open());
    app
}

fn monitor_after(message: MonitorMessage) -> App {
    let mut app = monitor();
    send(&mut app, Message::Monitor(message));
    app
}

/// Tab goes on until `reached`.
fn monitor_stop(reached: fn(&ncrs_monitor::State) -> bool) -> App {
    let mut app = monitor_app();
    for _ in 0..6 {
        if reached(&app.monitor) {
            return app;
        }
        let tab = PageKey::NextStop { back: false };
        send(&mut app, Message::Monitor(MonitorMessage::Page(tab)));
    }
    panic!("no stop of the monitor is the wanted one");
}

fn monitor() -> App {
    monitor_stop(|state| !state.drive_list_has_focus() && !state.bar_has_focus())
}

fn monitor_drives() -> App {
    monitor_stop(ncrs_monitor::State::drive_list_has_focus)
}

fn monitor_bar() -> App {
    monitor_stop(ncrs_monitor::State::bar_has_focus)
}

fn monitor_filter() -> App {
    let app = monitor_after(MonitorMessage::FocusFilter);
    assert!(app.monitor.filter_has_focus());
    app
}

fn monitor_menu() -> App {
    let app = monitor_after(MonitorMessage::OpenMenuAtCursor);
    assert!(app.monitor.menu_is_open());
    app
}

fn monitor_kill() -> App {
    let app = monitor_after(MonitorMessage::AskEnd);
    assert!(app.monitor.dialog_is_open());
    app
}

fn viewer(markdown: bool) -> App {
    let mut app = App::with_fixed_panels();
    let name = if markdown { "readme.md" } else { "readme.txt" };
    app.viewer.doc = Some(ncrs_viewer::load::Doc {
        path: Path::new("/home/test").join(name),
        name: name.to_owned(),
        size: 5,
        modified: None,
        text: "hello".to_owned(),
        items: Vec::new(),
        markdown,
    });
    app.shown_tab = ShownTab::Viewer;
    assert!(app.viewer_shown());
    app
}

fn notes() -> App {
    let root = PathBuf::from("/notes");
    let path = root.join("Travel.md");
    let mut app = App::with_fixed_panels();
    app.notes = ncrs_notes::State::new(root.clone());
    drop(app.open_notes());
    let scan = Scan {
        root,
        notes: vec![Note {
            path: path.clone(),
            title: "Travel".to_owned(),
            folder: PathBuf::new(),
            kind: Kind::Topic,
            text: "Italy in May".to_owned(),
            modified: None,
            base: Some(1),
            unread: false,
        }],
        folders: Vec::new(),
        epoch: 0,
    };
    drop(app.update_notes(NotesMessage::Loaded(Box::new(Ok(scan)))));
    drop(app.update_notes(NotesMessage::Pressed(RowKey::Note(path))));
    assert!(app.notes_shown());
    assert_eq!(app.notes.key_mode(), KeyMode::Tree);
    app
}

fn notes_in(message: NotesMessage, mode: KeyMode) -> App {
    let mut app = notes();
    drop(app.update_notes(message));
    assert_eq!(app.notes.key_mode(), mode);
    app
}

fn notes_search() -> App {
    let mut app = notes();
    drop(app.update_notes(NotesMessage::SearchChanged("italy".to_owned())));
    assert!(app.notes.searching());
    app
}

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
fn git_state() -> ncrs_git_view::State {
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
    state.commit_cursor = 1;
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

fn git_with(change: impl FnOnce(&mut ncrs_git_view::State)) -> App {
    let mut state = git_state();
    change(&mut state);
    let app = App::with_fixed_panels().showing_git_for_test(state);
    assert!(app.shown_git_tab().is_some());
    app
}

fn git_area(area: Area) -> App {
    let app = git_with(|state| {
        state.area = area;
        if matches!(area, Area::UnstagedSplit | Area::CommitBoxSplit) {
            state.commit_cursor = 0;
        }
    });
    assert_eq!(shown_git(&app).area, area);
    app
}

fn shown_git(app: &App) -> &ncrs_git_view::State {
    app.git_tabs.get(app.shown_git_tab().unwrap()).unwrap()
}

fn git_after(message: GitMessage) -> App {
    let mut app = git_area(Area::Commits);
    let id = app.shown_git_tab().unwrap();
    send(&mut app, Message::GitView(id, message));
    app
}

fn git_commit_title() -> App {
    let app = git_with(|state| {
        state.commit_cursor = 0;
        state.area = Area::Detail;
        state.actions.local.as_mut().unwrap().focus = WipFocus::Title;
    });
    assert!(shown_git(&app).changes_shown());
    app
}

fn git_diff() -> App {
    let app = git_with(|state| {
        state.diff = Some(DiffState {
            subject: Subject::Commit(COMMIT.to_owned()),
            files: vec![changed_file("a.rs")],
            file: 0,
            diff: None,
            unified: false,
            ignore_whitespace: false,
            hunk: 0,
            preview: None,
        });
    });
    assert!(shown_git(&app).key_context().in_diff);
    app
}

fn git_filter() -> App {
    let app = git_after(GitMessage::FocusFilter);
    assert!(shown_git(&app).filter_focused);
    app
}

fn git_picker() -> App {
    let app = git_after(GitMessage::OpenPicker(PickerKind::Branch));
    assert!(shown_git(&app).picker.is_some());
    app
}

fn git_dialog() -> App {
    git_with(|state| {
        state.actions.dialog = Some(Dialog::Tag(TagDraft {
            name: String::new(),
            sha: COMMIT.to_owned(),
            problem: None,
        }));
    })
}

fn git_question() -> App {
    git_with(|state| {
        state.actions.dialog = Some(Dialog::ask(Question::DropStash {
            sha: COMMIT.to_owned(),
            message: "half done".to_owned(),
        }));
    })
}

fn one_merged_branch() -> CleanupList {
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

fn git_cleanup() -> App {
    git_with(|state| {
        let mut dialog = CleanupDialog {
            phase: Phase::Ready,
            list: one_merged_branch(),
            ticked: std::collections::HashSet::new(),
            cursor: 0,
            delete_remote: false,
            keep_open: false,
            fetch_error: None,
            report: None,
            main: "main".to_owned(),
        };
        dialog.ticked = dialog.picks().into_iter().collect();
        state.actions.dialog = Some(Dialog::Cleanup(Box::new(dialog)));
    })
}

fn git_pull_menu() -> App {
    let app = git_after(GitMessage::OpenSyncMenu(SyncKind::Pull));
    assert!(shown_git(&app).actions.sync_menu.is_some());
    app
}

fn git_commit_menu() -> App {
    let app = git_after(GitMessage::OpenMenuKey);
    assert!(shown_git(&app).actions.menu.is_some());
    app
}

/// Two repositories; the context has no file, so nothing is written.
fn repos_after(messages: Vec<ReposMessage>) -> App {
    let mut store = ncrs_repos::Store::default();
    let mut ctx = ncrs_repos::Ctx::new(Language::English);
    ctx.now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_790_000_000);
    let root = PathBuf::from("/code");
    let names = ["one", "two"].map(|name| root.join(name));
    for path in &names {
        store.add(path.clone(), Origin::Found, Some(root.clone()));
    }
    let mut state = ncrs_repos::State::new(store, None);
    let reads = names.map(|path| {
        let summary = ncrs_git::RepoSummary {
            branch: Some("main".to_owned()),
            default_branch: Some("main".to_owned()),
            ..Default::default()
        };
        ReposMessage::Done(Done::SummaryRead(
            path,
            Box::new(Reading::Read(Box::new(summary))),
        ))
    });
    for message in reads
        .into_iter()
        .chain([repos_key(PageKey::Move(Step::Down))])
        .chain(messages)
    {
        drop(ncrs_repos::update(&mut state, message, &ctx));
    }
    let mut app = App::with_fixed_panels();
    app.repos = Some(state);
    app.shown_tab = ShownTab::Repos;
    assert!(app.repos_shown());
    app
}

const fn repos_key(key: PageKey) -> ReposMessage {
    ReposMessage::Page(PageMessage::Key(key))
}

fn repos_state(app: &App) -> &ncrs_repos::State {
    app.repos.as_ref().unwrap()
}

fn repos() -> App {
    repos_after(Vec::new())
}

fn repos_filter() -> App {
    let app = repos_after(vec![repos_key(PageKey::Find)]);
    assert!(repos_state(&app).filter_focused());
    app
}

fn repos_menu() -> App {
    let app = repos_after(vec![repos_key(PageKey::Menu)]);
    assert!(repos_state(&app).menu_open());
    app
}

fn repos_clone() -> App {
    let app = repos_after(vec![ReposMessage::Ui(Ui::CloneOpen)]);
    assert!(repos_state(&app).clone.is_some());
    app
}

fn repos_login() -> App {
    let mut app = repos();
    let job = repos_state(&app).job;
    drop(app.update_repos(ReposMessage::Done(Done::CredentialAsked(
        ncrs_git::askpass::AskRequest {
            id: 1,
            job,
            prompt: "Username for 'https://example.invalid': ".to_owned(),
            kind: ncrs_git::askpass::PromptKind::Text,
        },
    ))));
    assert!(repos_state(&app).credential.is_some());
    app
}

fn repos_cleanup() -> App {
    let app = repos_after(vec![ReposMessage::Ui(Ui::Cleanup(CleanupMessage::Open))]);
    assert!(repos_state(&app).cleanup.is_some());
    app
}

fn repos_cleanup_question() -> App {
    let scanned = ["one", "two"].map(|name| {
        let scan = ncrs_repos::Scan {
            list: one_merged_branch(),
            default_branch: Some("main".to_owned()),
            fetch_error: None,
        };
        let path = Path::new("/code").join(name);
        ReposMessage::Done(Done::Cleanup(ncrs_repos::CleanupDone::Scanned(
            1,
            path,
            Box::new(Ok(scan)),
        )))
    });
    let mut messages = vec![ReposMessage::Ui(Ui::Cleanup(CleanupMessage::Open))];
    messages.extend(scanned);
    messages.push(ReposMessage::Ui(Ui::Cleanup(CleanupMessage::Ask)));
    let app = repos_after(messages);
    assert_eq!(
        repos_state(&app).key_mode(),
        ncrs_ui_kit::page::keys::KeyMode::Question
    );
    app
}

fn repos_bar() -> App {
    let app = repos_after(vec![
        ReposMessage::Ui(Ui::Cleanup(CleanupMessage::Open)),
        repos_key(PageKey::NextStop { back: false }),
        repos_key(PageKey::NextStop { back: false }),
    ]);
    let state = repos_state(&app);
    assert!(state.focus.bar(&ncrs_repos::tab_stops(state)).is_some());
    app
}

fn space_state(app: &App) -> &ncrs_space_view::State {
    app.space.as_ref().unwrap()
}

fn space_filter() -> App {
    let mut app = platz_app();
    drop(app.update_space(SpaceMessage::FocusFilter));
    assert!(space_state(&app).filter_focused());
    app
}

fn space_menu() -> App {
    let mut app = platz_app();
    drop(app.update_space(SpaceMessage::Down));
    drop(app.update_space(SpaceMessage::OpenMenuKey));
    assert!(space_state(&app).menu_open());
    app
}

fn space_confirm() -> App {
    let app = confirm_app();
    assert!(space_state(&app).confirm().is_some());
    app
}

fn space_decide() -> App {
    let app = decide_app();
    assert!(space_state(&app).decide().is_some());
    app
}

fn mail_state(app: &App) -> &ncrs_mail_view::State {
    app.mail.as_ref().unwrap()
}

fn mail() -> App {
    let mut app = App::with_fixed_panels();
    let mut source = trouble_source();
    let mut archive = source.boxes[2].clone();
    archive.folder = "Archive".to_owned();
    archive.is_inbox = false;
    source.boxes.push(archive);
    for mailbox in &mut source.boxes {
        mailbox.state = ncrs_mail_view::AccountState::Ready;
    }
    app.mail_source = Some(Arc::new(source));
    app.mail = Some(ncrs_mail_view::State::new(Scope::AllInboxes, Mode::List));
    app.shown_tab = ShownTab::Panels;
    app.mail_side = PanelSide::Left;
    app.panels.active = PanelSide::Left;
    feed(&mut app, Job::Boxes);
    let list = ncrs_mail_view::list_job(mail_state(&app));
    feed(&mut app, list);
    drop(app.update_mail(MailMessage::Down));
    assert!(app.mail_shown());
    app
}

fn mail_after(message: MailMessage) -> App {
    let mut app = mail();
    drop(app.update_mail(message));
    app
}

fn mail_delete() -> App {
    let app = mail_after(MailMessage::Delete);
    assert!(mail_state(&app).confirm().is_some());
    app
}

fn mail_folder() -> App {
    let app = mail_after(MailMessage::Move);
    assert!(mail_state(&app).move_picker().is_some());
    app
}

fn mail_menu() -> App {
    let app = mail_after(MailMessage::OpenMenuKey);
    assert!(mail_state(&app).row_menu().is_some());
    app
}

fn mail_compose() -> App {
    let mut app = mail();
    drop(app.send_files_by_mail(Vec::new()));
    assert!(mail_state(&app).compose().is_some());
    app
}

fn compose_typed(text: &str) -> App {
    let mut app = mail_compose();
    drop(app.update_mail(MailMessage::Compose(ComposeMessage::Input(
        ComposeField::To,
        text.to_owned(),
    ))));
    app
}

fn mail_draft_question() -> App {
    let mut app = compose_typed("someone@example.test");
    drop(app.update_mail(MailMessage::Escape));
    assert!(mail_state(&app).compose().unwrap().ask.is_some());
    app
}

fn mail_proposals() -> App {
    let mut app = compose_typed("Steu");
    feed(&mut app, Job::Suggest("Steu".to_owned()));
    assert!(!mail_state(&app).compose().unwrap().suggestions.is_empty());
    app
}

fn mail_reading() -> App {
    let mut app = mail();
    app.mail = Some(ncrs_mail_view::State::new(Scope::AllInboxes, Mode::Reading));
    app.sync_mail_panels();
    assert!(app.mail_page_shown());
    app
}

fn filing_with(change: impl FnOnce(&mut ncrs_filing_view::Session)) -> App {
    let mut session = ncrs_filing_view::Session::new(
        ncrs_intake::SortSource {
            path: PathBuf::from("/inbox"),
            include: String::new(),
            exclude: String::new(),
            targets: vec![ncrs_index::TargetId::main()],
            watch: false,
            transfer: Default::default(),
            no_text: Default::default(),
            several: Default::default(),
            own_volume: None,
        },
        false,
    );
    change(&mut session);
    let mut app = App::with_fixed_panels();
    app.filing_view.session = Some(session);
    app.shown_tab = ShownTab::Filing;
    assert!(app.filing_shown());
    app
}

fn filing() -> App {
    filing_with(|_| {})
}

fn filing_question() -> App {
    filing_with(|session| {
        session.question = Some(ncrs_filing_view::question::Question {
            relative: PathBuf::from("scan.pdf"),
            places: Vec::new(),
            marked: 0,
        });
    })
}

fn filing_renaming() -> App {
    filing_with(|session| session.renaming = Some("scan.pdf".to_owned()))
}

fn filing_bar() -> App {
    let mut app = filing();
    app.filing_view.bar_has_focus = true;
    app
}

fn filing_mails() -> App {
    let mut app = App::with_fixed_panels();
    app.filing_view.mail = Some(ncrs_filing_view::MailSession::new(
        ncrs_intake::MailSortSource {
            account: "privat".to_owned(),
            folder: "INBOX".to_owned(),
            include: String::new(),
            exclude: String::new(),
            targets: vec![ncrs_index::TargetId::main()],
            watch: false,
        },
        vec![("privat".to_owned(), "Privat".to_owned())],
    ));
    app.shown_tab = ShownTab::Filing;
    assert!(app.filing_shown());
    app
}

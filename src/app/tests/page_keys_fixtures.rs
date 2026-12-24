//! One app per page state of the key table. Every builder checks that it got there.

use std::time::{Duration, SystemTime};

use ncrs_hermes_ui::activity_page::ActivityPage;
use ncrs_hermes_ui::{Line, ListMessage};
use ncrs_mail_view::{ComposeField, ComposeMessage, Job, Message as MailMessage, Mode, Scope};
use ncrs_monitor::MonitorMessage;
use ncrs_notes::store::{Kind, Note, Scan};
use ncrs_notes::tree::RowKey;
use ncrs_notes::Message as NotesMessage;
use ncrs_repos::{CleanupMessage, Done, Message as ReposMessage, Origin, Reading, Ui};
use ncrs_space_view::Message as SpaceMessage;
use ncrs_ui_kit::page::keys::{KeyMode, PageKey, Step};
use ncrs_ui_kit::page::list_page::PageMessage;

use crate::app::tests::support::acceptance_b::trouble_source;
use crate::app::tests::support::acceptance_d::{confirm_app, decide_app, monitor_app, platz_app};
use crate::app::tests::support::shots::feed;
use crate::app::tests::support::{acceptance_c_after, acceptance_watch};
use crate::app::*;
use crate::file_list_tags::TagGroup;
use crate::messages::{MenuMessage, SavedQueriesMessage, SettingsFeature};

#[path = "page_keys_git_fixtures.rs"]
mod git_fixtures;

use git_fixtures::*;
use ncrs_git_view::panes::Split;
use ncrs_git_view::state::Area;

type NamedPage = (&'static str, fn() -> App);

pub(in crate::app::tests::page_keys_tests) const PAGES: &[NamedPage] = &[
    ("panels", App::with_fixed_panels),
    ("panels, path field", path_field),
    ("panels, command line", command_line),
    ("search", search),
    ("search, hits", search_hits),
    ("trash", trash),
    ("settings, look", || settings(SettingsFeature::Look)),
    ("settings, search has the keys", settings_search),
    ("settings, question", settings_question),
    ("settings, mailbox dialog", settings_mailbox),
    ("settings, sorting", settings_sorting),
    ("settings, index", || settings(SettingsFeature::Index)),
    ("settings, tags", tags),
    ("settings, tags, row menu", tags_menu),
    ("settings, tags, keys in the rows", || in_the_rows(tags())),
    ("settings, tags, filter", tags_filter),
    ("settings, activity", activity),
    ("settings, activity, keys in the rows", || {
        in_the_rows(activity())
    }),
    ("settings, read errors", read_errors),
    ("settings, read errors, keys in the rows", || {
        in_the_rows(read_errors())
    }),
    ("settings, reports", reports),
    ("settings, reports, keys in the rows", || {
        in_the_rows(reports())
    }),
    ("settings, reports, delete question", report_delete),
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
        notes_in(NotesMessage::SetMode(ncrs_notes::Mode::Edit), KeyMode::Text)
    }),
    ("notes, delete question", || {
        notes_in(NotesMessage::Delete, KeyMode::Question)
    }),
    ("notes, renaming", || {
        notes_in(NotesMessage::Rename, KeyMode::Text)
    }),
    ("notes, row menu", || {
        notes_in(notes_key(PageKey::Menu), KeyMode::Menu)
    }),
    ("notes, search", notes_search),
    ("notes, folder choice", || {
        notes_in(NotesMessage::MoveTo, KeyMode::Menu)
    }),
    ("notes, note", notes_note),
    ("notes, bar", notes_bar),
    ("Git, commits", || git_area(Area::Commits)),
    ("Git, sidebar", || git_area(Area::Sidebar)),
    ("Git, sidebar bar", || git_bar(Split::Sidebar)),
    ("Git, detail bar", || git_bar(Split::Detail)),
    ("Git, detail", || git_area(Area::Files)),
    ("Git, bar between unstaged and staged", || {
        git_bar(Split::Unstaged)
    }),
    ("Git, bar above the commit box", || {
        git_bar(Split::CommitBox)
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
    ("mail, filter", mail_filter),
    ("mail, delete question", mail_delete),
    ("mail, folder choice", mail_folder),
    ("mail, row menu", mail_menu),
    ("mail, compose", mail_compose),
    ("mail, compose, draft question", mail_draft_question),
    ("mail, compose, address proposals", mail_proposals),
    ("mail, reading page", mail_reading),
    ("mail, filing plan", mail_plan),
    ("mail, target choice", mail_target),
    ("filing, list", filing),
    ("filing, plan with rows", filing_plan),
    ("filing, row menu", filing_menu),
    ("filing, automatic question", filing_automatic),
    ("filing, open question", filing_question),
    ("filing, renaming", filing_renaming),
    ("filing, bar", filing_bar),
    ("filing, mails", filing_mails),
    ("panels, comparison", comparison),
    ("compare, start dialog", compare_start),
    ("compare, sync dialog", || compare_sync(false)),
    ("compare, sync dialog with deletions", || compare_sync(true)),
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

fn search_hits() -> App {
    let mut app = App::with_fixed_search_hits();
    let to_the_hits = SearchMessage::Key(PageKey::Enter);
    drop(app.update(Message::Search(to_the_hits)));
    assert_eq!(app.prompt_key_state().search, Some(KeyMode::List));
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

/// The keys in the first row of the page, not in the list of pages.
fn in_the_rows(mut app: App) -> App {
    let page = app.settings.page.as_mut().unwrap();
    page.focus = ncrs_settings::focus::Focus::in_rows(0);
    app
}

fn settings_search() -> App {
    let mut app = settings(SettingsFeature::Look);
    app.settings.page.as_mut().unwrap().focus = ncrs_settings::focus::Focus::SEARCH;
    assert!(app.text_field_has_keys());
    app
}

fn settings_question() -> App {
    let mut app = settings(SettingsFeature::Look);
    let page = app.settings.page.as_mut().unwrap();
    page.ask(ncrs_settings::question::Asking::ResetColors);
    assert!(app.page_dialog_is_open());
    app
}

fn settings_mailbox() -> App {
    let mut app = settings(SettingsFeature::Servers);
    let imap = ncrs_settings::accounts::AccountsMessage::Add(ncrs_config::config::MailKind::Imap);
    send(&mut app, Message::Settings(SettingsMessage::Accounts(imap)));
    assert!(app.page_dialog_is_open());
    app
}

fn settings_sorting() -> App {
    let mut app = settings(SettingsFeature::Hermes);
    app.hermes.sorting = Some(crate::app::tests::support::acceptance_learn::sorting_page(
        1,
        &[],
    ));
    in_the_rows(app)
}

fn tags() -> App {
    App::with_tags(crate::tags_page::fixtures::loaded_page())
}

fn tags_menu() -> App {
    let steuer = Line::Tag(TagGroup::Own, "steuer".to_owned());
    let mut app = in_the_rows(tags());
    send(&mut app, hermes_list(PageMessage::MenuAt(steuer)));
    assert!(app.tags_menu_is_open_for_test());
    app
}

const fn hermes_list(message: PageMessage<Line>) -> Message {
    Message::HermesList(ListMessage::Page(message))
}

fn tags_filter() -> App {
    let mut app = in_the_rows(tags());
    send(&mut app, hermes_list(PageMessage::Key(PageKey::Find)));
    assert!(app.text_field_has_keys());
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

fn report_delete() -> App {
    let mut app = in_the_rows(reports());
    send(
        &mut app,
        Message::SavedQueries(SavedQueriesMessage::AskDelete(0)),
    );
    assert!(app.page_dialog_is_open());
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
        let tab = PageMessage::Key(PageKey::NextStop { back: false });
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
    let app = monitor_after(MonitorMessage::Page(PageMessage::Key(PageKey::Find)));
    assert!(app.monitor.filter_has_focus());
    app
}

fn monitor_menu() -> App {
    let app = monitor_after(MonitorMessage::Page(PageMessage::Key(PageKey::Menu)));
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
        folders: vec![PathBuf::from("Plans")],
        epoch: 0,
    };
    drop(app.update_notes(NotesMessage::Loaded(Box::new(Ok(scan)))));
    drop(app.update_notes(NotesMessage::Pressed(RowKey::Note(path))));
    assert!(app.notes_shown());
    assert_eq!(app.notes.key_mode(), KeyMode::List);
    app
}

fn notes_in(message: NotesMessage, mode: KeyMode) -> App {
    let mut app = notes();
    drop(app.update_notes(message));
    assert_eq!(app.notes.key_mode(), mode);
    app
}

const fn notes_key(key: PageKey) -> NotesMessage {
    NotesMessage::Page(PageMessage::Key(key))
}

fn notes_bar() -> App {
    let app = notes_in(notes_key(PageKey::NextStop { back: false }), KeyMode::List);
    let stops = ncrs_notes::panes::tab_stops(&app.notes, true);
    assert!(app.notes.nav.focus.bar(&stops).is_some());
    app
}

fn notes_note() -> App {
    let mut app = notes();
    let tab = || notes_key(PageKey::NextStop { back: false });
    drop(app.update_notes(tab()));
    drop(app.update_notes(tab()));
    assert!(app.notes.has_keys(ncrs_notes::panes::Area::Note));
    app
}

fn notes_search() -> App {
    let mut app = notes();
    drop(app.update_notes(notes_key(PageKey::Find)));
    let italy = PageMessage::Typed("italy".to_owned());
    drop(app.update_notes(NotesMessage::Page(italy)));
    assert!(app.notes.searching());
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
    assert_eq!(repos_state(&app).key_mode(), KeyMode::Question);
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

const fn space_key(key: PageKey) -> SpaceMessage {
    SpaceMessage::Page(PageMessage::Key(key))
}

fn space_filter() -> App {
    let mut app = platz_app();
    drop(app.update_space(space_key(PageKey::Find)));
    assert_eq!(space_state(&app).key_mode(), KeyMode::Field);
    app
}

fn space_menu() -> App {
    let mut app = platz_app();
    drop(app.update_space(space_key(PageKey::Move(Step::Down))));
    drop(app.update_space(space_key(PageKey::Menu)));
    assert_eq!(space_state(&app).key_mode(), KeyMode::Menu);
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
    drop(app.update_mail(MailMessage::key(PageKey::Move(Step::Down))));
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

fn mail_filter() -> App {
    let app = mail_after(MailMessage::key(PageKey::Find));
    assert_eq!(mail_state(&app).key_mode().page, KeyMode::Field);
    app
}

/// The plan of "Einsortieren…" for a mail no rule fits.
fn mail_plan() -> App {
    let mut app = acceptance_c_after::inboxes_app(Vec::new());
    acceptance_c_after::go_to(&mut app, 3);
    acceptance_c_after::ask_for_the_plan(&mut app);
    assert!(mail_state(&app).key_mode().plan);
    app
}

fn mail_target() -> App {
    let mut app = mail_plan();
    app.hermes.filing_config.targets = vec![acceptance_c_after::target_in(
        Path::new("/filed"),
        "Invoices",
    )];
    drop(app.update_mail(MailMessage::MenuCursor(0)));
    drop(app.update_mail(MailMessage::key(PageKey::Enter)));
    assert!(mail_state(&app).target_pick().is_some());
    app
}

fn mail_folder() -> App {
    let app = mail_after(MailMessage::Move);
    assert!(mail_state(&app).move_picker().is_some());
    app
}

fn mail_menu() -> App {
    let app = mail_after(MailMessage::key(PageKey::Menu));
    assert_eq!(mail_state(&app).key_mode().page, KeyMode::Menu);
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
    drop(app.update_mail(MailMessage::key(PageKey::Escape)));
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
            focus: 0,
        });
    })
}

fn filing_renaming() -> App {
    filing_with(|session| session.renaming = Some("scan.pdf".to_owned()))
}

fn filing_bar() -> App {
    let mut app = filing();
    let tab = PageMessage::Key(PageKey::NextStop { back: false });
    send(
        &mut app,
        Message::FilingView(ncrs_filing_view::Message::Page(tab)),
    );
    assert!(filing_facts(&app).bar);
    app
}

fn filing_facts(app: &App) -> ncrs_filing_view::KeyFacts {
    ncrs_filing_view::key_facts(&app.filing_view)
}

fn filing_plan() -> App {
    let mut app = filing_with(|session| {
        session.rows = ["one.pdf", "two.pdf"]
            .map(|name| ncrs_filing_view::Row {
                path: Path::new("/inbox").join(name),
                relative: PathBuf::from(name),
                hash: None,
                document: None,
                state: ncrs_filing::sorting::RowState::NotRead(
                    ncrs_filing::sorting::ReadProblem::Unknown,
                ),
            })
            .into();
        session.planned = true;
    });
    let down = PageMessage::Key(PageKey::Move(Step::Down));
    send(
        &mut app,
        Message::FilingView(ncrs_filing_view::Message::Page(down)),
    );
    app
}

fn filing_menu() -> App {
    let mut app = filing_plan();
    let menu = PageMessage::Key(PageKey::Menu);
    send(
        &mut app,
        Message::FilingView(ncrs_filing_view::Message::Page(menu)),
    );
    assert_eq!(filing_facts(&app).mode, KeyMode::Menu);
    app
}

/// The board of the plan with the question whether a source files on its own.
fn filing_automatic() -> App {
    let mut app = acceptance_watch::watch_app();
    acceptance_watch::after_the_run(&mut app);
    app
}

fn comparison() -> App {
    use ncrs_core::{CompareMark, CompareMarks};
    let row = |name: &str| {
        let mut row = fs::FileEntry::parent(Path::new("/"));
        row.name = name.into();
        row.is_parent = false;
        row.is_dir = false;
        row
    };
    let marks = |name: &str| CompareMarks::from([(name.into(), CompareMark::OnlyHere)]);
    let compared = ncrs_compare::Compared {
        left: marks("new.pdf"),
        right: marks("old.pdf"),
        left_rows: vec![row("new.pdf")],
        right_rows: vec![row("old.pdf")],
        ..Default::default()
    };
    let app = App::with_fixed_panels().with_comparison_for_test(compared);
    assert!(!app.compare.dialog_is_open());
    app
}

fn compare_start() -> App {
    let mut app = App::with_fixed_panels();
    drop(app.update_compare(CompareMessage::Open));
    assert!(app.compare.start.is_some());
    app
}

fn compare_sync(delete: bool) -> App {
    let mut app = comparison();
    drop(app.update_compare(CompareMessage::OpenSync(ncrs_compare::Direction::ToRight)));
    if delete {
        drop(app.update_compare(CompareMessage::ToggleDelete));
    }
    assert_eq!(app.compare.sync.unwrap().delete, delete);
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

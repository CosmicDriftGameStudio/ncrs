//! The Platz tab: opened by its key, the commands of the other tabs that open it,
//! and the keys that must not be taken for a tap of Option.

use crate::app::space::undo_trash_runs;
use crate::app::*;
use crate::messages::{SpaceTrashRun, SpaceUndo};
use iced::keyboard::key::Named;
use iced::{event, keyboard, Event};
use ncrs_space_view::{Done, Message as Space, SpaceStop, Ui};
use ncrs_ui_kit::page::keys::PageKey;
use ncrs_ui_kit::page::list_page::PageMessage;

const fn on_page(key: PageKey) -> Space {
    Space::Page(PageMessage::Key(key))
}

fn modifiers(held: Modifiers) -> Event {
    Event::Keyboard(keyboard::Event::ModifiersChanged(held))
}

fn key_pressed(app: &App, key: Key, held: Modifiers) -> Option<Message> {
    let event = Event::Keyboard(keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: keyboard::key::Physical::Unidentified(
            keyboard::key::NativeCode::Unidentified,
        ),
        location: keyboard::Location::Standard,
        modifiers: held,
        text: None,
        repeat: false,
    });
    app.input.lock().handle(&event, event::Status::Ignored)
}

fn command_alt() -> Modifiers {
    Modifiers::COMMAND | Modifiers::ALT
}

#[tokio::test]
async fn the_key_of_the_tab_opens_it_and_escape_closes_it() {
    let mut app = App::with_fixed_panels();
    let pressed = route_key(
        &app.prompt_key_state(),
        Key::Character("p".into()),
        command_alt(),
    );
    assert_eq!(pressed, Some(Message::OpenSpace));
    drop(app.update(Message::OpenSpace));
    assert!(app.space.is_some());
    assert_eq!(app.shown_tab, ShownTab::Space);

    app.publish_key_state();
    let escape = key_pressed(&app, Key::Named(Named::Escape), Modifiers::empty());
    assert_eq!(escape, Some(Message::Space(on_page(PageKey::Escape))));
    // The scan is still running in this test, so Escape stops it first and only then asks to close.
    drop(app.update(escape.unwrap()));
    assert!(app.space.is_some());
    drop(app.run_space_action(ncrs_space_view::Action::Closed));
    assert!(app.space.is_none());
    assert_eq!(app.shown_tab, ShownTab::Panels);
}

#[tokio::test]
async fn the_key_of_the_tab_works_while_another_tab_is_shown() {
    let mut app = App::with_fixed_panels();
    drop(app.update(Message::OpenRepos));
    let pressed = route_key(
        &app.prompt_key_state(),
        Key::Character("p".into()),
        command_alt(),
    );
    assert_eq!(pressed, Some(Message::OpenSpace));
    drop(app.update(Message::OpenSpace));
    assert_eq!(app.shown_tab, ShownTab::Space);
    drop(app.update(Message::OpenSpace));
    assert_eq!(app.shown_tab, ShownTab::Space);
}

#[tokio::test]
async fn the_system_page_opens_the_tab() {
    let mut app = App::with_fixed_panels();
    drop(app.run_monitor_action(ncrs_monitor::Action::OpenSpace));
    assert!(app.space.is_some());
    assert_eq!(app.shown_tab, ShownTab::Space);
}

#[tokio::test]
async fn holding_option_for_the_key_of_the_tab_is_no_tap() {
    let mut app = App::with_fixed_panels();
    drop(app.update(Message::OpenSpace));
    app.publish_key_state();
    // Option first, then Command, then the letter, then everything released.
    assert_eq!(
        app.input
            .lock()
            .handle(&modifiers(Modifiers::ALT), event::Status::Ignored),
        None
    );
    assert_eq!(
        app.input
            .lock()
            .handle(&modifiers(command_alt()), event::Status::Ignored),
        None
    );
    drop(key_pressed(&app, Key::Character("p".into()), command_alt()));
    for held in [command_alt(), Modifiers::ALT, Modifiers::empty()] {
        assert_eq!(
            app.input
                .lock()
                .handle(&modifiers(held), event::Status::Ignored),
            None,
            "released down to {held:?}"
        );
    }
}

#[tokio::test]
async fn a_tap_of_option_alone_opens_the_menu_of_the_row() {
    let mut app = App::with_fixed_panels();
    drop(app.update(Message::OpenSpace));
    app.publish_key_state();
    assert_eq!(
        app.input
            .lock()
            .handle(&modifiers(Modifiers::ALT), event::Status::Ignored),
        None
    );
    let tapped = app
        .input
        .lock()
        .handle(&modifiers(Modifiers::empty()), event::Status::Ignored);
    assert_eq!(tapped, Some(Message::Space(on_page(PageKey::Menu))));
}

/// A trash that is a folder, remembering where each entry came from.
struct FolderTrash {
    folder: PathBuf,
    entries: std::sync::Mutex<Vec<fs::TrashedItem>>,
}

impl fs::Trash for FolderTrash {
    fn trash(&self, path: &Path) -> Result<(), String> {
        let name = path.file_name().ok_or("no file name")?;
        std::fs::rename(path, self.folder.join(name)).map_err(|err| err.to_string())?;
        let mut entries = self
            .entries
            .lock()
            .map_err(|poisoned| poisoned.to_string())?;
        entries.push(fs::TrashedItem {
            original: path.to_path_buf(),
            deleted_at: 0,
            key: name.to_owned(),
        });
        Ok(())
    }

    fn reach(&self) -> fs::TrashReach {
        fs::TrashReach::Everything
    }

    fn list(&self) -> Result<Vec<fs::TrashedItem>, String> {
        let entries = self
            .entries
            .lock()
            .map_err(|poisoned| poisoned.to_string())?;
        Ok(entries.clone())
    }

    fn restore(&self, item: &fs::TrashedItem) -> Result<(), fs::RestoreError> {
        std::fs::rename(self.folder.join(&item.key), &item.original)
            .map_err(|err| fs::RestoreError::Failed(err.to_string()))
    }
}

fn own_item(path: &Path) -> ncrs_filing::execute::OwnTrashItem {
    let meta = std::fs::metadata(path).unwrap();
    ncrs_filing::execute::OwnTrashItem {
        path: path.to_path_buf(),
        size: meta.len(),
        modified: meta.modified().ok(),
    }
}

#[tokio::test]
async fn own_files_go_to_the_trash_and_come_back_without_hermes() {
    let work = tempfile::tempdir().unwrap();
    let bin = tempfile::tempdir().unwrap();
    let paths: Vec<PathBuf> = ["a.txt", "b.txt"]
        .iter()
        .map(|name| work.path().join(name))
        .collect();
    for path in &paths {
        std::fs::write(path, "x").unwrap();
    }
    let items: Vec<_> = paths.iter().map(|path| own_item(path)).collect();
    let trash = FolderTrash {
        folder: bin.path().to_path_buf(),
        entries: std::sync::Mutex::default(),
    };
    let run =
        ncrs_filing::execute::trash_own_items(None, "Cleared", work.path(), &items, &trash, false);
    assert_eq!(run.gone, paths);
    assert!(run.refused.is_empty());
    assert!(paths.iter().all(|path| !path.exists()));

    let mut app = App::with_fixed_panels();
    drop(app.update(Message::OpenSpace));
    drop(app.space_trashed(app.last_own_delete, run.gone, None, None, None, false));
    assert_eq!(open_paths(&app), paths);

    assert_eq!(
        ncrs_filing::execute::restore_own_items(&trash, &open_paths(&app)),
        Ok(Vec::new())
    );
    assert!(paths.iter().all(|path| path.exists()));
}

/// Trashes one file in each of two folders, as the two trash runs of one delete do.
fn open_paths(app: &App) -> Vec<PathBuf> {
    let runs = app.last_own_runs.iter();
    runs.flat_map(|run| run.paths.clone()).collect()
}

fn came_back(undone: usize, left: usize) -> SpaceUndo {
    SpaceUndo {
        undone,
        left,
        ..SpaceUndo::default()
    }
}

fn two_trash_runs(work: &Path, trash: &FolderTrash) -> [Vec<PathBuf>; 2] {
    ["Downloads/a.txt", "code/b.txt"].map(|name| {
        let path = work.join(name);
        let folder = path.parent().unwrap().to_path_buf();
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(&path, "x").unwrap();
        let items = [own_item(&path)];
        ncrs_filing::execute::trash_own_items(None, "Cleared", &folder, &items, trash, false).gone
    })
}

async fn run_undo(app: &mut App) {
    use iced_test::futures::futures::StreamExt as _;
    let mut stream = iced_test::runtime::task::into_stream(app.undo_own_trash()).unwrap();
    while stream.next().await.is_some() {}
}

#[tokio::test]
async fn one_undo_brings_back_both_folders_of_a_delete() {
    let work = tempfile::tempdir().unwrap();
    let bin = tempfile::tempdir().unwrap();
    let trash = Arc::new(FolderTrash {
        folder: bin.path().to_path_buf(),
        entries: std::sync::Mutex::default(),
    });
    let [first, second] = two_trash_runs(work.path(), &trash);
    let both = [first.clone(), second.clone()].concat();
    assert!(both.iter().all(|path| !path.exists()));
    let mut app = App::with_fixed_panels();
    app.trash = trash;

    drop(app.space_trashed(app.last_own_delete, first, None, None, None, false));
    drop(app.space_trashed(app.last_own_delete, second, None, None, None, false));
    run_undo(&mut app).await;

    assert!(both.iter().all(|path| path.exists()));
}

#[tokio::test]
async fn an_empty_second_answer_keeps_the_first_run_undoable() {
    let work = tempfile::tempdir().unwrap();
    let bin = tempfile::tempdir().unwrap();
    let trash = Arc::new(FolderTrash {
        folder: bin.path().to_path_buf(),
        entries: std::sync::Mutex::default(),
    });
    let [first, _] = two_trash_runs(work.path(), &trash);
    let mut app = App::with_fixed_panels();
    app.trash = trash;

    drop(app.space_trashed(app.last_own_delete, first.clone(), None, None, None, false));
    drop(app.space_trashed(app.last_own_delete, Vec::new(), None, None, None, false));
    run_undo(&mut app).await;

    assert!(first.iter().all(|path| path.exists()));
}

#[tokio::test]
async fn a_folder_that_changed_inside_is_not_trashed_by_the_pane() {
    let work = tempfile::tempdir().unwrap();
    let bin = tempfile::tempdir().unwrap();
    let inner = work.path().join("app/main.rs");
    std::fs::create_dir_all(inner.parent().unwrap()).unwrap();
    std::fs::write(&inner, "fn main() {}").unwrap();
    let item = own_item(inner.parent().unwrap());
    std::fs::write(&inner, "fn main() { changed() }").unwrap();
    let trash = FolderTrash {
        folder: bin.path().to_path_buf(),
        entries: std::sync::Mutex::default(),
    };
    let run =
        ncrs_filing::execute::trash_own_items(None, "Cleared", work.path(), &[item], &trash, true);
    assert!(run.gone.is_empty());
    assert!(inner.exists());
}

#[tokio::test]
async fn the_undo_stays_offered_until_it_is_used_and_an_emptied_run_offers_none() {
    let mut app = App::with_fixed_panels();
    drop(app.update(Message::OpenSpace));
    assert!(!app.space_ctx().can_undo_trash);
    let paths = vec![PathBuf::from("/tmp/a.txt")];
    drop(app.space_trashed(app.last_own_delete, paths.clone(), None, None, None, true));
    assert!(
        !app.space_ctx().can_undo_trash,
        "an emptied run has no undo"
    );
    drop(app.space_trashed(app.last_own_delete, paths, None, None, None, false));
    assert!(app.space_ctx().can_undo_trash);
    drop(app.undo_own_trash());
    assert!(!app.space_ctx().can_undo_trash);
}

#[tokio::test]
async fn the_undo_command_takes_back_the_space_tabs_run_with_and_without_a_decide_pane() {
    let mut app = App::with_fixed_panels();
    drop(app.update(Message::OpenSpace));
    assert!(!app.space_decide_open(), "nothing to take back");
    drop(app.space_trashed(
        app.last_own_delete,
        vec![PathBuf::from("/tmp/a.txt")],
        None,
        None,
        None,
        false,
    ));
    drop(app.run_command(KeyAction::RestoreLastDeletion));
    assert!(app.last_own_runs.is_empty(), "undone from the list");
    drop(app.space_trashed(
        app.last_own_delete,
        vec![PathBuf::from("/tmp/a.txt")],
        None,
        None,
        None,
        false,
    ));
    let run = app.space.as_ref().unwrap().scan_run();
    let download = ncrs_space::Entry {
        path: app.home.join("Downloads/Setup.dmg"),
        group: ncrs_space::Group::Decide,
        kind: ncrs_space::EntryKind::Decide(ncrs_space::decide::DecideKind::BigFolder),
        size: ncrs_core::FolderSize {
            bytes: 1,
            partial: false,
        },
        modified: None,
        device: None,
        held_by: Vec::new(),
        facts: Default::default(),
    };
    let scan = ncrs_space::Scan {
        volume: ncrs_space::VolumeSpace {
            total: 10,
            available: 5,
        },
        entries: vec![download],
        partial: false,
        processes_known: true,
        volume_name: "Disk".to_owned(),
        worktree_roots: Vec::new(),
        measured_at: std::time::SystemTime::UNIX_EPOCH,
        took: std::time::Duration::ZERO,
    };
    drop(app.update(Message::Space(Space::Done(Done::Scanned {
        run,
        scan: Some(Arc::new(scan)),
    }))));
    let decide = Space::Ui(Ui::OpenDecide(ncrs_space_view::DecideTarget::Downloads));
    drop(app.update(Message::Space(decide)));
    assert!(app.space_decide_open());
    drop(app.run_command(KeyAction::RestoreLastDeletion));
    assert!(app.last_own_runs.is_empty(), "the pane's run was undone");
}

#[tokio::test]
async fn files_that_did_not_come_back_show_in_the_status_bar() {
    let mut app = App::with_fixed_panels();
    drop(app.update(Message::OpenSpace));
    drop(app.space_undone(app.last_own_delete, came_back(2, 0)));
    assert_eq!(app.job_error, None);
    drop(app.space_undone(app.last_own_delete, came_back(1, 3)));
    assert!(app
        .job_error
        .as_deref()
        .is_some_and(|shown| shown.starts_with("3 files")));
    drop(app.space_undone(app.last_own_delete, came_back(1, 1)));
    assert!(app
        .job_error
        .as_deref()
        .is_some_and(|shown| shown.starts_with("1 file ")));
}

#[tokio::test]
async fn a_failed_history_and_failed_files_show_together() {
    let mut app = App::with_fixed_panels();
    drop(app.update(Message::OpenSpace));
    drop(app.space_trashed(
        app.last_own_delete,
        Vec::new(),
        None,
        None,
        Some("disk full".to_owned()),
        false,
    ));
    assert!(app
        .job_error
        .as_deref()
        .is_some_and(|shown| shown.contains("disk full")));
    drop(app.space_trashed(
        app.last_own_delete,
        Vec::new(),
        Some((2, "busy".to_owned())),
        None,
        Some("disk full".to_owned()),
        false,
    ));
    let shown = app.job_error.unwrap();
    assert!(
        shown.contains("busy") && shown.contains("disk full"),
        "{shown}"
    );
}

#[tokio::test]
async fn quit_stops_the_measure_of_the_space_tab() {
    let mut app = App::with_fixed_panels();
    drop(app.update(Message::OpenSpace));
    let stop = std::sync::Arc::clone(&app.space.as_ref().unwrap().measuring().unwrap().stop);
    assert!(!stop.load(std::sync::atomic::Ordering::Relaxed));

    drop(app.update(Message::Quit));

    assert!(stop.load(std::sync::atomic::Ordering::Relaxed));
}

#[tokio::test]
async fn a_delete_in_the_space_tab_shows_the_license_notice_when_the_trial_is_over() {
    let mut app = App::with_fixed_panels();
    app.store.set_entitlement(ncrs_store::Entitlement::Expired);
    drop(app.update(Message::OpenSpace));
    assert!(!app.space_ctx().changes_allowed);

    drop(app.run_space_action(ncrs_space_view::Action::RefusedLocked));

    assert!(app.store.locked_dialog().is_some());
}

/// A tab with a result up and a file of the user's own ticked in each of two folders, confirmed.
fn delete_own_files_in_two_folders(app: &mut App) {
    let entry = |path: PathBuf, group, kind| ncrs_space::Entry {
        path,
        group,
        kind,
        size: ncrs_core::FolderSize {
            bytes: 1_000_000_000,
            partial: false,
        },
        modified: None,
        device: None,
        held_by: Vec::new(),
        facts: Default::default(),
    };
    let big = ncrs_space::EntryKind::Decide(ncrs_space::decide::DecideKind::BigFolder);
    let movies = app.home.join("Movies");
    let projects = app.home.join("code/old");
    let scan = ncrs_space::Scan {
        volume: ncrs_space::VolumeSpace {
            total: 10,
            available: 5,
        },
        entries: vec![
            entry(
                app.home.join(".yarn/cache"),
                ncrs_space::Group::Safe,
                ncrs_space::EntryKind::Catalog(ncrs_space::CatalogId::Yarn),
            ),
            entry(movies.clone(), ncrs_space::Group::Decide, big.clone()),
            entry(projects.clone(), ncrs_space::Group::Decide, big),
        ],
        partial: false,
        processes_known: true,
        volume_name: "Disk".to_owned(),
        worktree_roots: Vec::new(),
        measured_at: std::time::SystemTime::UNIX_EPOCH,
        took: std::time::Duration::ZERO,
    };
    drop(app.update(Message::OpenSpace));
    let run = app.space.as_ref().unwrap().scan_run();
    let send = |shown: &mut App, message: Space| drop(shown.update(Message::Space(message)));
    send(
        app,
        Space::Done(Done::Scanned {
            run,
            scan: Some(Arc::new(scan)),
        }),
    );
    let tick = |path| Space::Page(PageMessage::Ticked(SpaceStop::Row(path)));
    send(app, Space::Ui(Ui::DeleteSafe));
    send(app, Space::Ui(Ui::Answered(true)));
    let finished = ncrs_space_view::Finished {
        run: app.space.as_ref().unwrap().run_id(),
        log: Arc::new(ncrs_space::RunLog {
            started: std::time::SystemTime::UNIX_EPOCH,
            finished: std::time::SystemTime::UNIX_EPOCH,
            rows: Vec::new(),
            branch_kept: Vec::new(),
        }),
        free_after: None,
        log_error: None,
    };
    send(app, Space::Done(Done::RunFinished(finished)));
    send(app, tick(movies));
    send(app, tick(projects));
    send(app, Space::Ui(Ui::DeleteSafe));
    // The skipped cache stays ticked; untick it so only the own files go.
    send(app, Space::Ui(Ui::Answered(false)));
    send(app, tick(app.home.join(".yarn/cache")));
    send(app, Space::Ui(Ui::DeleteSafe));
    send(app, Space::Ui(Ui::Answered(true)));
}

#[tokio::test]
async fn the_undo_waits_for_every_folder_of_a_delete() {
    let mut app = App::with_fixed_panels();
    delete_own_files_in_two_folders(&mut app);
    let delete = app.last_own_delete;
    let first = vec![app.home.join("Movies")];
    let second = vec![app.home.join("code/old")];

    drop(app.space_trashed(delete, first.clone(), None, None, None, false));
    assert!(!app.space_ctx().can_undo_trash, "a folder is still out");
    assert!(app.space_decide_open(), "the command stays the tab's");
    drop(app.undo_own_trash());
    assert_eq!(open_paths(&app), first, "nothing was taken back yet");

    drop(app.space_trashed(delete, second.clone(), None, None, None, false));
    assert!(app.space_ctx().can_undo_trash);
    assert_eq!(open_paths(&app), [first, second].concat());
}

#[tokio::test]
async fn a_late_answer_of_an_earlier_delete_stays_out_of_the_next_undo() {
    let mut app = App::with_fixed_panels();
    delete_own_files_in_two_folders(&mut app);
    let earlier = app.last_own_delete;
    app.begin_own_delete(1);
    let later = vec![PathBuf::from("/tmp/later.txt")];

    drop(app.space_trashed(app.last_own_delete, later.clone(), None, None, None, false));
    drop(app.space_trashed(
        earlier,
        vec![PathBuf::from("/tmp/earlier.txt")],
        None,
        None,
        None,
        false,
    ));

    assert_eq!(open_paths(&app), later);
}

async fn undo_and_answer(app: &mut App) {
    use iced_test::futures::futures::StreamExt as _;
    let mut stream = iced_test::runtime::task::into_stream(app.undo_own_trash()).unwrap();
    while let Some(action) = stream.next().await {
        if let iced_test::runtime::Action::Output(message) = action {
            drop(app.update(message));
        }
    }
}

#[tokio::test]
async fn an_undo_that_failed_can_be_tried_again() {
    let work = tempfile::tempdir().unwrap();
    let bin = tempfile::tempdir().unwrap();
    let trash = Arc::new(FolderTrash {
        folder: bin.path().to_path_buf(),
        entries: std::sync::Mutex::default(),
    });
    let [first, _] = two_trash_runs(work.path(), &trash);
    let mut app = App::with_fixed_panels();
    app.trash = Arc::new(UnlistableTrash);
    drop(app.update(Message::OpenSpace));
    drop(app.space_trashed(app.last_own_delete, first.clone(), None, None, None, false));

    undo_and_answer(&mut app).await;
    assert_eq!(app.job_error.as_deref(), Some("the trash is busy"));
    assert!(app.space_ctx().can_undo_trash);

    app.trash = trash;
    undo_and_answer(&mut app).await;
    assert!(first.iter().all(|path| path.exists()));
}

#[tokio::test]
async fn a_partly_failed_undo_says_what_is_back_and_measures_again() {
    let mut app = App::with_fixed_panels();
    drop(app.update(Message::OpenSpace));
    let before = app.space.as_ref().unwrap().scan_run();
    let stayed = PathBuf::from("/tmp/stayed.txt");
    let outcome = SpaceUndo {
        open: vec![SpaceTrashRun {
            paths: vec![stayed.clone()],
            batch: None,
        }],
        failure: Some("the drive is gone".to_owned()),
        ..came_back(2, 0)
    };

    drop(app.space_undone(app.last_own_delete, outcome));

    assert_eq!(
        app.job_error.as_deref(),
        Some("2 files put back. the drive is gone")
    );
    assert!(app.space.as_ref().unwrap().scan_run() > before);
    assert_eq!(open_paths(&app), [stayed]);
}

/// A ready index over `trash`, and one run of a file below `work` in its history.
fn journaled_run(
    work: &Path,
    trash: &Arc<BusyTrash>,
) -> (ncrs_filing::sorting::SortingAccess, SpaceTrashRun) {
    let index = ncrs_index::Index::create_plain(&work.join("index.db")).unwrap();
    let access = ncrs_filing::sorting::SortingAccess::for_tests(
        index,
        Vec::new(),
        Vec::new(),
        Arc::<BusyTrash>::clone(trash),
    );
    let path = work.join("history.txt");
    std::fs::write(&path, "x").unwrap();
    let run = access.trash_own("Cleared", work, &[own_item(&path)], false);
    assert_eq!(run.gone, [path]);
    assert!(run.batch.is_some());
    let undoable = SpaceTrashRun {
        paths: run.gone,
        batch: run.batch,
    };
    (access, undoable)
}

/// Locked while `busy` is set.
struct BusyTrash {
    files: FolderTrash,
    busy: std::sync::atomic::AtomicBool,
}

impl fs::Trash for BusyTrash {
    fn trash(&self, path: &Path) -> Result<(), String> {
        self.files.trash(path)
    }

    fn reach(&self) -> fs::TrashReach {
        self.files.reach()
    }

    fn list(&self) -> Result<Vec<fs::TrashedItem>, String> {
        if self.busy.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("the trash is busy".to_owned());
        }
        self.files.list()
    }

    fn restore(&self, item: &fs::TrashedItem) -> Result<(), fs::RestoreError> {
        self.files.restore(item)
    }
}

fn busy_trash(bin: &Path) -> Arc<BusyTrash> {
    Arc::new(BusyTrash {
        files: FolderTrash {
            folder: bin.to_path_buf(),
            entries: std::sync::Mutex::default(),
        },
        busy: std::sync::atomic::AtomicBool::new(false),
    })
}

#[test]
fn an_undo_through_the_history_can_be_tried_again_while_the_trash_is_busy() {
    let work = tempfile::tempdir().unwrap();
    let bin = tempfile::tempdir().unwrap();
    let trash = busy_trash(bin.path());
    let (access, run) = journaled_run(work.path(), &trash);

    trash.busy.store(true, std::sync::atomic::Ordering::SeqCst);
    let first = undo_trash_runs(vec![run.clone()], Some(&access), trash.as_ref());
    assert_eq!((first.undone, first.left), (0, 1));
    assert_eq!(first.open, std::slice::from_ref(&run));

    trash.busy.store(false, std::sync::atomic::Ordering::SeqCst);
    let second = undo_trash_runs(first.open, Some(&access), trash.as_ref());
    assert_eq!(second, came_back(1, 0));
    assert!(run.paths.iter().all(|path| path.exists()));
}

#[test]
fn a_run_without_a_history_comes_back_beside_one_that_has_it() {
    let work = tempfile::tempdir().unwrap();
    let bin = tempfile::tempdir().unwrap();
    let trash = busy_trash(bin.path());
    let (access, with_history) = journaled_run(work.path(), &trash);
    let [first, second] = two_trash_runs(work.path(), &trash.files);
    let without = [first, second].map(|paths| SpaceTrashRun { paths, batch: None });
    let runs: Vec<_> = [with_history].into_iter().chain(without).collect();
    let paths: Vec<_> = runs.iter().flat_map(|run| run.paths.clone()).collect();

    assert_eq!(
        undo_trash_runs(runs, Some(&access), trash.as_ref()),
        came_back(3, 0)
    );
    assert!(paths.iter().all(|path| path.exists()));
}

struct UnlistableTrash;

impl fs::Trash for UnlistableTrash {
    fn trash(&self, _: &Path) -> Result<(), String> {
        Err("the trash is busy".to_owned())
    }

    fn reach(&self) -> fs::TrashReach {
        fs::TrashReach::Everything
    }

    fn list(&self) -> Result<Vec<fs::TrashedItem>, String> {
        Err("the trash is busy".to_owned())
    }

    fn restore(&self, _: &fs::TrashedItem) -> Result<(), fs::RestoreError> {
        Err(fs::RestoreError::Failed("the trash is busy".to_owned()))
    }
}

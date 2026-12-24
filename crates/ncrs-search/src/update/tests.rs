use std::path::Path;
use std::sync::Arc;

use iced::Size;
use ncrs_ui_kit::page::keys::{PageKey, Step};

use super::*;
use crate::ctx::SearchIndex;

mod by_key;

fn ctx(side_is_remote: bool) -> Ctx {
    Ctx {
        window_size: Size::new(1200.0, 800.0),
        favourites_bar_height: 0.0,
        side_is_remote,
        has_keys: true,
        index: None,
        home: std::env::temp_dir(),
    }
}

fn send(search: &mut Search, message: SearchMessage, ctx: &Ctx) -> Option<Action> {
    let (task, action) = update(search, message, ctx);
    drop(task);
    action
}

fn open_search(root: &std::path::Path) -> Search {
    let mut search = Search::new(Size::new(1200.0, 800.0));
    search.view = Some(SearchView::new(root.to_path_buf()));
    search.open = true;
    search
}

fn view(search: &Search) -> &SearchView {
    search.view.as_ref().unwrap()
}

fn search_with_mails(origin: Origin) -> Search {
    let from = std::env::temp_dir();
    let mut search = open_search(&from);
    let shown = search.view.as_mut().unwrap();
    shown.origin = origin;
    shown.mail.ask("rent");
    shown.mail_ran(vec![ncrs_index::MailHit {
        id: ncrs_index::DocumentId::from_number(5),
        account: "work".to_owned(),
        folder: "INBOX".to_owned(),
        sender: "Ada".to_owned(),
        subject: "Rent".to_owned(),
        sent_at: None,
        gone_since: None,
        snippet: None,
        size: None,
        tags: Vec::new(),
        attachment_names: Vec::new(),
        filed_to: None,
        recognised: None,
    }]);
    search
}

#[test]
fn enter_and_a_double_click_on_a_mail_ask_for_the_mail_view() {
    let mut search = search_with_mails(Origin::Mails);

    let by_row = send(&mut search, SearchMessage::RowActivated(0), &ctx(false));
    let by_key = send(&mut search, SearchMessage::Key(PageKey::Enter), &ctx(false));

    let expected = Some(Action::ShowMail(ncrs_index::DocumentId::from_number(5)));
    assert_eq!(by_row, expected);
    assert_eq!(by_key, expected);
}

#[test]
fn a_file_row_is_still_shown_in_the_other_panel() {
    let mut search = search_with_mails(Origin::All);
    let shown = search.view.as_mut().unwrap();
    shown.begin(1);
    shown.apply_event(crate::engine::SearchEvent::File {
        path: std::path::PathBuf::from("/root/a.txt"),
        lines: Vec::new(),
        size: 0,
        modified: None,
    });

    let action = send(&mut search, SearchMessage::RowActivated(0), &ctx(false));

    assert_eq!(action, Some(Action::ActivateCursor));
}

#[test]
fn the_link_of_the_empty_mail_search_opens_the_accounts() {
    let mut search = search_with_mails(Origin::Mails);

    let action = send(&mut search, SearchMessage::OpenAccounts, &ctx(false));

    assert_eq!(action, Some(Action::OpenAccounts));
}

#[test]
fn the_link_of_a_search_without_an_index_opens_the_setup() {
    let mut search = search_with_mails(Origin::Mails);

    let action = send(&mut search, SearchMessage::SetUpIndex, &ctx(false));

    assert_eq!(action, Some(Action::SetUpIndex));
}

#[test]
fn an_account_that_is_still_reading_is_named_while_mails_are_searched() {
    let mut search = search_with_mails(Origin::Mails);
    search.set_mail_unfinished(vec!["Privat".to_owned()]);

    assert_eq!(view(&search).mail_unfinished, ["Privat".to_owned()]);
}

#[test]
fn a_mail_row_opens_no_file_menu() {
    let mut search = search_with_mails(Origin::Mails);

    let action = send(&mut search, SearchMessage::ContextAt(0), &ctx(false));

    assert_eq!(action, None);
    assert_eq!(view(&search).cursor, Some(0));
}

#[test]
fn the_origin_is_chosen_and_stepped_by_the_arrows_only_while_it_has_the_keys() {
    let mut search = open_search(&std::env::temp_dir());
    let side = |right| {
        SearchMessage::Key(PageKey::Side {
            right,
            coarse: false,
        })
    };

    send(&mut search, side(true), &ctx(false));
    assert_eq!(view(&search).origin, Origin::Files, "names have the keys");

    send(
        &mut search,
        SearchMessage::SetOrigin(Origin::Files),
        &ctx(false),
    );
    assert_eq!(view(&search).focused, SearchField::Origin);
    send(&mut search, side(true), &ctx(false));
    assert_eq!(view(&search).origin, Origin::Mails);
    send(&mut search, side(true), &ctx(false));
    assert_eq!(view(&search).origin, Origin::Mails, "stops at the end");
    send(&mut search, side(false), &ctx(false));
    send(&mut search, side(false), &ctx(false));
    assert_eq!(view(&search).origin, Origin::All);
    send(&mut search, side(false), &ctx(false));
    assert_eq!(view(&search).origin, Origin::All, "stops at the start");
}

#[test]
fn choosing_mails_only_stops_the_walk_and_empties_the_file_rows() {
    let mut search = search_with_mails(Origin::All);
    let shown = search.view.as_mut().unwrap();
    shown.begin(1);
    shown.apply_event(crate::engine::SearchEvent::File {
        path: std::path::PathBuf::from("/root/a.txt"),
        lines: Vec::new(),
        size: 0,
        modified: None,
    });

    send(
        &mut search,
        SearchMessage::SetOrigin(Origin::Mails),
        &ctx(false),
    );

    assert!(view(&search).results.is_empty());
    assert!(search.handle.is_none());
    assert_eq!(view(&search).files_counted(), Some(1));
}

#[test]
fn typing_an_existing_folder_searches_there() {
    let from = tempfile::tempdir().unwrap();
    let to = tempfile::tempdir().unwrap();
    let mut search = open_search(from.path());
    let before = search.generation;

    let text = to.path().display().to_string();
    let action = send(
        &mut search,
        SearchMessage::FolderChanged(text.clone()),
        &ctx(false),
    );

    assert_eq!(action, None);
    assert_eq!(view(&search).root, to.path());
    assert_eq!(view(&search).folder_text, text);
    assert!(!view(&search).folder_missing);
    assert_eq!(view(&search).focused, SearchField::Folder);
    assert_ne!(search.generation, before, "a new search is scheduled");
}

#[test]
fn typing_a_missing_folder_stops_the_search_and_keeps_the_root() {
    let from = tempfile::tempdir().unwrap();
    let mut search = open_search(from.path());
    let running = search.view.as_mut().unwrap();
    running.begin(1);
    running.apply_event(crate::engine::SearchEvent::File {
        path: from.path().join("a.txt"),
        lines: Vec::new(),
        size: 0,
        modified: None,
    });
    let missing = from.path().join("nowhere");

    send(
        &mut search,
        SearchMessage::FolderChanged(missing.display().to_string()),
        &ctx(false),
    );

    let shown = view(&search);
    assert!(shown.folder_missing);
    assert_eq!(shown.root, from.path());
    assert!(shown.results.is_empty());
    assert!(!shown.running);
    assert!(search.handle.is_none());
}

#[test]
fn a_file_is_not_a_folder() {
    let from = tempfile::tempdir().unwrap();
    let file = from.path().join("a.txt");
    std::fs::write(&file, "x").unwrap();
    let mut search = open_search(from.path());

    send(
        &mut search,
        SearchMessage::FolderChanged(file.display().to_string()),
        &ctx(false),
    );

    assert!(view(&search).folder_missing);
}

#[cfg(unix)]
#[test]
fn a_folder_that_may_not_be_read_counts_as_missing() {
    use std::os::unix::fs::PermissionsExt as _;
    let from = tempfile::tempdir().unwrap();
    let locked = from.path().join("locked");
    std::fs::create_dir(&locked).unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    let mut search = open_search(from.path());

    send(
        &mut search,
        SearchMessage::FolderChanged(locked.display().to_string()),
        &ctx(false),
    );

    let missing = view(&search).folder_missing;
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(missing);
}

#[test]
fn a_missing_folder_is_searched_again_once_it_exists() {
    let from = tempfile::tempdir().unwrap();
    let mut search = open_search(from.path());
    let later = from.path().join("later");
    send(
        &mut search,
        SearchMessage::FolderChanged(later.display().to_string()),
        &ctx(false),
    );
    assert!(view(&search).folder_missing);

    std::fs::create_dir(&later).unwrap();
    send(
        &mut search,
        SearchMessage::FolderChanged(later.display().to_string()),
        &ctx(false),
    );

    assert!(!view(&search).folder_missing);
    assert_eq!(view(&search).root, later);
}

#[test]
fn a_tilde_stands_for_the_home_folder() {
    let from = tempfile::tempdir().unwrap();
    let mut search = open_search(from.path());

    send(
        &mut search,
        SearchMessage::FolderChanged("~".to_owned()),
        &ctx(false),
    );

    assert_eq!(view(&search).root, ctx(false).home);
    assert_eq!(view(&search).folder_text, "~", "the typed text stays");
}

#[test]
fn a_tilde_in_front_of_a_path_is_the_home_folder_below() {
    let root = Path::new("/");
    let home = ctx(false).home;
    assert_eq!(resolve_folder("~/", root, &home), Some(home.clone()));
    assert_eq!(
        resolve_folder("  ~/nonexistent-folder-for-test  ", root, &home),
        None
    );
}

#[test]
fn a_relative_folder_is_taken_from_where_the_search_started() {
    let from = tempfile::tempdir().unwrap();
    std::fs::create_dir(from.path().join("sub")).unwrap();
    let mut search = open_search(from.path());

    send(
        &mut search,
        SearchMessage::FolderChanged("sub".to_owned()),
        &ctx(false),
    );
    assert_eq!(view(&search).root, from.path().join("sub"));

    std::fs::create_dir(from.path().join("sub").join("deeper")).unwrap();
    send(
        &mut search,
        SearchMessage::FolderChanged("sub/deeper".to_owned()),
        &ctx(false),
    );
    assert_eq!(view(&search).root, from.path().join("sub/deeper"));
    assert!(!view(&search).folder_missing);
}

#[test]
fn a_picked_folder_is_ignored_on_a_remote_side() {
    let from = tempfile::tempdir().unwrap();
    let to = tempfile::tempdir().unwrap();
    let mut search = open_search(from.path());

    send(
        &mut search,
        SearchMessage::FolderPicked(Some(to.path().to_path_buf())),
        &ctx(true),
    );

    assert_eq!(view(&search).root, from.path());
}

#[test]
fn a_picked_folder_becomes_the_root() {
    let from = tempfile::tempdir().unwrap();
    let to = tempfile::tempdir().unwrap();
    let mut search = open_search(from.path());
    search.view.as_mut().unwrap().folder_missing = true;
    let before = search.generation;

    send(
        &mut search,
        SearchMessage::FolderPicked(Some(to.path().to_path_buf())),
        &ctx(false),
    );

    assert_eq!(view(&search).root, to.path());
    assert_eq!(view(&search).folder_text, to.path().display().to_string());
    assert!(!view(&search).folder_missing);
    assert_ne!(search.generation, before);
}

#[test]
fn a_cancelled_dialog_changes_nothing() {
    let from = tempfile::tempdir().unwrap();
    let mut search = open_search(from.path());
    let before = search.generation;

    send(&mut search, SearchMessage::FolderPicked(None), &ctx(false));

    assert_eq!(view(&search).root, from.path());
    assert_eq!(search.generation, before);
}

#[test]
fn the_button_asks_for_a_dialog_starting_in_the_folder() {
    let from = tempfile::tempdir().unwrap();
    let mut search = open_search(from.path());

    let action = send(&mut search, SearchMessage::ChooseFolder, &ctx(false));

    assert_eq!(action, Some(Action::PickFolder(from.path().to_path_buf())));
}

#[test]
fn the_folder_of_a_server_panel_is_not_changed() {
    let from = tempfile::tempdir().unwrap();
    let to = tempfile::tempdir().unwrap();
    let mut search = open_search(from.path());

    let chosen = send(&mut search, SearchMessage::ChooseFolder, &ctx(true));
    send(
        &mut search,
        SearchMessage::FolderChanged(to.path().display().to_string()),
        &ctx(true),
    );

    assert_eq!(chosen, None);
    assert_eq!(view(&search).root, from.path());
}

/// An index that records the mails removed from it and says every file it
/// is asked about came by mail and was filed.
#[derive(Default)]
struct RecordingIndex {
    removed: std::sync::Mutex<Vec<ncrs_index::DocumentId>>,
    provenance_asks: std::sync::Mutex<Vec<Vec<std::path::PathBuf>>>,
}

impl SearchIndex for RecordingIndex {
    fn run_under(
        &self,
        _spec: &ncrs_index::QuerySpec,
        _under: &Path,
        _limit: usize,
    ) -> Result<Vec<ncrs_index::QueryHit>, String> {
        Ok(Vec::new())
    }

    fn snippets(
        &self,
        _paths: &[std::path::PathBuf],
        _words: &str,
    ) -> Result<Vec<(std::path::PathBuf, String)>, String> {
        Ok(Vec::new())
    }

    fn document_fields(
        &self,
        _paths: &[std::path::PathBuf],
    ) -> Result<Vec<(std::path::PathBuf, ncrs_index::DocumentFields)>, String> {
        Ok(Vec::new())
    }

    fn search_mails(
        &self,
        _query: &ncrs_index::MailQuery,
    ) -> Result<Vec<ncrs_index::MailHit>, String> {
        Ok(Vec::new())
    }

    fn remove_gone_mail(&self, mail: ncrs_index::DocumentId) -> Result<bool, String> {
        self.removed
            .lock()
            .map_err(|error| error.to_string())?
            .push(mail);
        Ok(true)
    }

    fn provenance(
        &self,
        paths: &[std::path::PathBuf],
    ) -> Result<Vec<ncrs_index::FileProvenance>, String> {
        self.provenance_asks
            .lock()
            .map_err(|error| error.to_string())?
            .push(paths.to_vec());
        Ok(paths
            .iter()
            .map(|path| ncrs_index::FileProvenance {
                path: path.clone(),
                from_mail: None,
                filed: true,
            })
            .collect())
    }

    fn replace_spec(
        &self,
        _id: ncrs_index::SavedQueryId,
        _spec: &ncrs_index::QuerySpec,
    ) -> Result<(), String> {
        Ok(())
    }
}

/// Runs the task and gives each message it answers with back to `update`.
async fn settle(search: &mut Search, task: Task<SearchMessage>, ctx: &Ctx) {
    use iced_test::futures::futures::StreamExt as _;
    use iced_test::runtime::{task, Action as RuntimeAction};

    let mut queue = vec![task];
    while let Some(next) = queue.pop() {
        let Some(mut stream) = task::into_stream(next) else {
            continue;
        };
        while let Some(action) = stream.next().await {
            if let RuntimeAction::Output(message) = action {
                let (follow_up, _) = update(search, message, ctx);
                queue.push(follow_up);
            }
        }
    }
}

fn ctx_with(index: &Arc<RecordingIndex>) -> Ctx {
    let shared: Arc<dyn SearchIndex> = Arc::clone(index) as Arc<dyn SearchIndex>;
    Ctx {
        index: Some(shared),
        ..ctx(false)
    }
}

#[tokio::test]
async fn removing_a_gone_mail_asks_the_index_and_then_searches_again() {
    let index = Arc::new(RecordingIndex::default());
    let ctx = ctx_with(&index);
    let mut search = search_with_mails(Origin::Mails);
    let before = search.generation;

    let (task, _) = update(&mut search, SearchMessage::RemoveMailFromIndex(0), &ctx);
    settle(&mut search, task, &ctx).await;

    assert_eq!(
        *index.removed.lock().unwrap(),
        [ncrs_index::DocumentId::from_number(5)]
    );
    assert!(search.generation > before, "the answer starts a new search");
    assert_eq!(view(&search).row_count(), 0, "the mail list is asked anew");
}

#[tokio::test]
async fn a_removed_mail_leaves_the_list_of_the_same_words() {
    let index = Arc::new(RecordingIndex::default());
    let ctx = ctx_with(&index);
    let mut search = search_with_mails(Origin::Mails);
    let shown = search.view.as_mut().unwrap();
    shown.names = "rent".to_owned();
    shown.filters = Some(SearchFilters::new(Arc::default()));
    assert!(shown.mail.has_answer_for("rent"));

    let (task, _) = update(&mut search, SearchMessage::RemoveMailFromIndex(0), &ctx);
    settle(&mut search, task, &ctx).await;

    assert_eq!(view(&search).row_count(), 0);
}

#[tokio::test]
async fn a_row_that_is_not_a_mail_is_not_removed_from_the_index() {
    let index = Arc::new(RecordingIndex::default());
    let ctx = ctx_with(&index);
    let mut search = search_with_mails(Origin::Mails);

    let (task, _) = update(&mut search, SearchMessage::RemoveMailFromIndex(3), &ctx);
    settle(&mut search, task, &ctx).await;

    assert!(index.removed.lock().unwrap().is_empty());
}

#[tokio::test]
async fn the_file_rows_in_view_are_looked_up_in_one_batch_and_marked_filed() {
    let index = Arc::new(RecordingIndex::default());
    let ctx = ctx_with(&index);
    let mut search = open_search(&std::env::temp_dir());
    let shown = search.view.as_mut().unwrap();
    shown.begin(1);
    shown.apply_events(vec![
        crate::engine::SearchEvent::File {
            path: std::path::PathBuf::from("/root/a.txt"),
            lines: Vec::new(),
            size: 0,
            modified: None,
        },
        crate::engine::SearchEvent::File {
            path: std::path::PathBuf::from("/root/b.txt"),
            lines: Vec::new(),
            size: 0,
            modified: None,
        },
    ]);

    let (task, _) = update(
        &mut search,
        SearchMessage::Key(PageKey::Move(Step::Up)),
        &ctx,
    );
    settle(&mut search, task, &ctx).await;
    let (second, _) = update(
        &mut search,
        SearchMessage::Key(PageKey::Move(Step::Down)),
        &ctx,
    );
    settle(&mut search, second, &ctx).await;

    let asks = index.provenance_asks.lock().unwrap();
    assert_eq!(asks.len(), 1, "one lookup, asked once for both rows");
    assert_eq!(asks[0].len(), 2);
    let first = view(&search)
        .provenance_of(Path::new("/root/a.txt"))
        .unwrap();
    assert!(first.filed);
}

#[test]
fn the_folded_filters_open_with_the_key_and_fold_again() {
    let mut search = open_search(&std::env::temp_dir());
    let ctx = ctx(false);
    send(&mut search, SearchMessage::ToggleMore, &ctx);
    assert!(!view(&search).more_is_open(), "no filters, nothing to fold");

    search.view.as_mut().unwrap().filters =
        Some(crate::filters::SearchFilters::new(Arc::default()));
    send(&mut search, SearchMessage::ToggleMore, &ctx);
    assert!(view(&search).more_is_open());
    assert_eq!(view(&search).focused, SearchField::Exclude);

    send(&mut search, SearchMessage::ToggleMore, &ctx);
    assert!(!view(&search).more_is_open());
}

#[test]
fn a_value_in_exclude_keeps_the_filters_open() {
    let mut search = open_search(&std::env::temp_dir());
    let view_mut = search.view.as_mut().unwrap();
    view_mut.filters = Some(crate::filters::SearchFilters::new(Arc::default()));
    view_mut.exclude = "*.tmp".to_owned();
    assert!(view(&search).more_is_open());
    assert_eq!(view(&search).more_set_count(), 1);
}

#[test]
fn the_tab_order_skips_folded_fields_and_ends_on_the_hits() {
    let mut search = open_search(&std::env::temp_dir());
    let shown = search.view.as_mut().unwrap();
    shown.filters = Some(crate::filters::SearchFilters::new(Arc::default()));
    shown.focused = SearchField::Origin;
    assert_eq!(shown.next_stop(false, false), Some(SearchField::List));

    shown.more_requested = true;
    assert_eq!(shown.next_stop(false, false), Some(SearchField::Exclude));

    shown.focused = SearchField::List;
    assert_eq!(shown.next_stop(false, false), None);
}

fn files_found_nothing(search: &mut Search) {
    let shown = search.view.as_mut().unwrap();
    shown.names = "rent".to_owned();
    let generation = shown.generation;
    let totals = ncrs_fs::search::SearchTotals {
        scanned: 40,
        files: 0,
        folders: 0,
        matches: 0,
        skipped: 0,
        truncated: false,
    };
    let finished = SearchMessage::Events {
        generation,
        events: vec![ncrs_fs::search::SearchEvent::Finished(totals)],
    };
    send(search, finished, &ctx(false));
}

#[test]
fn only_mails_matching_widen_an_untouched_origin_to_all() {
    let mut search = search_with_mails(Origin::Files);
    files_found_nothing(&mut search);
    assert_eq!(view(&search).origin, Origin::All, "the mail is listed");
}

#[test]
fn an_origin_picked_by_hand_stays_when_only_mails_match() {
    let mut search = search_with_mails(Origin::Files);
    search.view.as_mut().unwrap().origin_chosen = true;
    files_found_nothing(&mut search);
    assert_eq!(
        view(&search).origin,
        Origin::Files,
        "a choice by hand stays"
    );
}

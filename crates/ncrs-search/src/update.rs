use iced::widget::operation;
use iced::Task;
use ncrs_index::Origin;
use ncrs_ui_kit::focus::release_focus;

use crate::action::Action;
use crate::ctx::Ctx;
use crate::filters::SearchFilters;
use crate::message::SearchMessage;
use crate::state::Search;
use crate::view::{field_id, NAMES_ID, QUERY_ID};
use crate::view_state::{resolve_folder, SearchField, SearchView};

/// Tagging comes from the keys only, and the keys are the panel's when the
/// other one is active. The toggles are not guarded the same way: a click on
/// one has to work from the other panel and activates this one.
pub fn needs_keys(message: &SearchMessage) -> bool {
    matches!(
        message,
        SearchMessage::ToggleTag
            | SearchMessage::TagMove(_)
            | SearchMessage::TagAll
            | SearchMessage::ClearTags
    )
}

/// Using the view makes its panel the active one; what runs by itself does
/// not.
pub fn activates_panel(message: &SearchMessage) -> bool {
    !matches!(
        message,
        SearchMessage::Events { .. }
            | SearchMessage::IndexRan { .. }
            | SearchMessage::SnippetsLoaded { .. }
            | SearchMessage::MailsRan { .. }
            | SearchMessage::MailRemoved(_)
            | SearchMessage::ProvenanceLoaded(_)
            | SearchMessage::ReportUpdated(_)
            | SearchMessage::Debounced(_)
            | SearchMessage::Close
            | SearchMessage::Scrolled(_)
    )
}

/// Enter or a double click: a mail opens in the mail view, a file is shown.
fn cursor_activation(view: &SearchView) -> Action {
    view.cursor_mail()
        .map_or(Action::ActivateCursor, Action::ShowMail)
}

/// Handles `message`; whatever it moved into view is then looked up for its
/// mail and filing facts, in one batch.
pub fn update(
    search: &mut Search,
    message: SearchMessage,
    ctx: &Ctx,
) -> (Task<SearchMessage>, Option<Action>) {
    let (task, action) = update_view(search, message, ctx);
    if !search.open {
        return (task, action);
    }
    let provenance = search.request_provenance(ctx);
    (Task::batch([task, provenance]), action)
}

fn update_view(
    search: &mut Search,
    message: SearchMessage,
    ctx: &Ctx,
) -> (Task<SearchMessage>, Option<Action>) {
    if !search.open {
        return (Task::none(), None);
    }
    if needs_keys(&message) && !ctx.has_keys {
        return (Task::none(), None);
    }
    let rows = search.rows;
    let Some(view) = search.view.as_mut() else {
        return (Task::none(), None);
    };
    let only = |task| (task, None);
    match message {
        SearchMessage::QueryChanged(text) => {
            view.query = text;
            view.focused = SearchField::Query;
            only(search.schedule())
        }
        SearchMessage::NamesChanged(text) => {
            view.names = text;
            view.focused = SearchField::Names;
            only(search.schedule())
        }
        SearchMessage::ToggleInFiles => {
            view.in_files = !view.in_files;
            view.focused = if view.in_files {
                SearchField::Query
            } else {
                SearchField::Names
            };
            let focus = operation::focus(field_id(view.focused));
            search.refresh_rows(ctx);
            only(Task::batch([search.schedule(), focus]))
        }
        SearchMessage::ExcludeChanged(text) => {
            view.exclude = text;
            view.focused = SearchField::Exclude;
            only(search.schedule())
        }
        // A server's folder is not one this computer can walk or choose.
        SearchMessage::FolderChanged(_)
        | SearchMessage::ChooseFolder
        | SearchMessage::FolderPicked(_)
            if ctx.side_is_remote =>
        {
            only(Task::none())
        }
        SearchMessage::FolderChanged(text) => {
            view.focused = SearchField::Folder;
            match resolve_folder(&text, &view.relative_base, &ctx.home) {
                Some(folder) => {
                    view.root = folder;
                    view.folder_missing = false;
                    view.folder_text = text;
                    only(search.schedule())
                }
                None => {
                    view.folder_text = text;
                    view.folder_missing = true;
                    search.stop_and_clear();
                    only(Task::none())
                }
            }
        }
        SearchMessage::ChooseFolder => (Task::none(), Some(Action::PickFolder(view.root.clone()))),
        SearchMessage::FolderPicked(Some(folder)) => {
            view.set_root(folder);
            only(search.schedule())
        }
        SearchMessage::FolderPicked(None) => only(Task::none()),
        SearchMessage::AppendToQuery(typed) => {
            let id = if view.in_files && view.focused == SearchField::Query {
                view.query.push_str(&typed);
                QUERY_ID
            } else {
                view.names.push_str(&typed);
                view.focused = SearchField::Names;
                NAMES_ID
            };
            let scheduled = search.schedule();
            only(Task::batch([
                scheduled,
                operation::focus(id).chain(operation::move_cursor_to_end(id)),
            ]))
        }
        SearchMessage::ToggleCase | SearchMessage::ToggleWholeWord | SearchMessage::ToggleRegex
            if view.is_filtered() =>
        {
            only(Task::none())
        }
        SearchMessage::ToggleCase => {
            view.case_sensitive = !view.case_sensitive;
            only(search.schedule())
        }
        SearchMessage::ToggleWholeWord => {
            view.whole_word = !view.whole_word;
            only(search.schedule())
        }
        SearchMessage::ToggleRegex => {
            view.regex = !view.regex;
            only(search.schedule())
        }
        SearchMessage::ToggleTag => {
            view.tag_and_move(1, rows);
            only(Task::none())
        }
        SearchMessage::TagMove(delta) => {
            view.tag_and_move(delta, rows);
            only(Task::none())
        }
        SearchMessage::TagAll => {
            view.tag_all();
            only(Task::none())
        }
        SearchMessage::ClearTags => {
            view.tagged.clear();
            only(Task::none())
        }
        SearchMessage::Debounced(generation) => {
            if generation == view.generation {
                only(search.start(generation, ctx))
            } else {
                only(Task::none())
            }
        }
        SearchMessage::Events { generation, events } => {
            if generation == view.generation {
                view.apply_events(events);
                view.ensure_visible(rows);
                if !view.running {
                    search.handle = None;
                }
            }
            only(Task::none())
        }
        SearchMessage::Close => (Task::none(), Some(Action::Close)),
        // A list taken while the search runs would hold only the hits so far.
        SearchMessage::OpenHitList(_) if view.running => only(Task::none()),
        SearchMessage::OpenHitList(side) => (Task::none(), Some(Action::OpenHitList(side))),
        SearchMessage::OpenAccounts => (Task::none(), Some(Action::OpenAccounts)),
        SearchMessage::IndexRan { generation, result } => {
            let Some(filters) = view
                .filters
                .as_mut()
                .filter(|filters| filters.is_current(generation))
            else {
                return only(Task::none());
            };
            match result {
                Ok(hits) => filters.ran(hits),
                Err(detail) => filters.failed(detail),
            }
            if view.is_filtered() {
                let shown_rows = search.rows;
                if let Some(kept) = search.view.as_mut() {
                    kept.mirror_index(shown_rows);
                }
                search.refresh_rows(ctx);
                return only(search.request_snippets(ctx));
            }
            search.refresh_rows(ctx);
            only(Task::none())
        }
        SearchMessage::SnippetsLoaded { generation, result } => {
            if let (Some(filters), Ok(found)) = (
                view.filters
                    .as_mut()
                    .filter(|filters| filters.is_current(generation)),
                result,
            ) {
                filters.add_snippets(found);
                if view.is_filtered() {
                    view.mirror_index(rows);
                }
            }
            only(Task::none())
        }
        SearchMessage::RemoveMailFromIndex(index) => {
            let (Some(id), Some(access)) = (
                view.mail_at(index).map(|found| found.hit.id),
                ctx.index.clone(),
            ) else {
                return only(Task::none());
            };
            only(Task::perform(
                tokio::task::spawn_blocking(move || access.remove_gone_mail(id)),
                |joined| {
                    SearchMessage::MailRemoved(joined.unwrap_or_else(|join| Err(join.to_string())))
                },
            ))
        }
        // A mail that stays (an error, or the server has it again) shows up
        // again in the search that follows.
        SearchMessage::MailRemoved(_) => only(search.restart(ctx)),
        SearchMessage::ProvenanceLoaded(result) => {
            if let Ok(found) = result {
                view.add_provenance(found);
            }
            only(Task::none())
        }
        SearchMessage::MailsRan { generation, result } => {
            if view.mail.is_current(generation) {
                match result {
                    Ok(hits) => view.mail_ran(hits),
                    Err(detail) => view.mail_failed(detail),
                }
                view.ensure_visible(rows);
                search.refresh_rows(ctx);
            }
            only(Task::none())
        }
        SearchMessage::SetOrigin(origin) => {
            view.focused = SearchField::Origin;
            only(Task::batch([
                search.origin_changed(origin, ctx),
                release_focus(),
            ]))
        }
        SearchMessage::OriginStep(step) => {
            if view.focused != SearchField::Origin {
                return only(Task::none());
            }
            let at = Origin::CHOICES
                .iter()
                .position(|origin| *origin == view.origin)
                .unwrap_or_default();
            let next = Origin::CHOICES
                .get(at.saturating_add_signed(step))
                .copied()
                .unwrap_or(view.origin);
            only(search.origin_changed(next, ctx))
        }
        SearchMessage::FocusOrigin => {
            if view.filters.is_none() {
                return only(Task::none());
            }
            view.focused = SearchField::Origin;
            only(search.focus_field())
        }
        SearchMessage::ToggleMailFacet(value) => {
            view.toggle_mail_facet(value);
            view.ensure_visible(rows);
            only(Task::none())
        }
        SearchMessage::ClearMailFacet(facet) => {
            view.clear_mail_facet(facet);
            view.ensure_visible(rows);
            only(Task::none())
        }
        SearchMessage::ToggleFacet(value) => {
            if let Some(filters) = view.filters.as_mut() {
                filters.toggle(value);
            }
            only(search.filters_changed(ctx))
        }
        SearchMessage::ClearFacet(facet) => {
            if let Some(filters) = view.filters.as_mut() {
                filters.clear(facet);
            }
            only(search.filters_changed(ctx))
        }
        SearchMessage::SaveAsReport => {
            let unsaved = view
                .filters
                .as_ref()
                .filter(|filters| filters.can_save_as_report())
                .map(SearchFilters::spec);
            if unsaved.is_none() {
                return only(Task::none());
            }
            (
                Task::none(),
                Some(Action::HandToReports {
                    unsaved,
                    report: None,
                }),
            )
        }
        SearchMessage::UpdateReport => {
            let Some((id, spec)) = view
                .filters
                .as_ref()
                .and_then(|filters| Some((filters.report()?, filters.spec())))
            else {
                return only(Task::none());
            };
            let Some(access) = ctx.index.clone() else {
                return only(Task::none());
            };
            only(Task::perform(
                tokio::task::spawn_blocking(move || access.replace_spec(id, &spec)),
                |joined| {
                    let result = joined.unwrap_or_else(|join| Err(join.to_string()));
                    SearchMessage::ReportUpdated(result)
                },
            ))
        }
        SearchMessage::ReportUpdated(result) => match result {
            Ok(()) => {
                let report = view.filters.as_ref().and_then(SearchFilters::report);
                (
                    Task::none(),
                    Some(Action::HandToReports {
                        unsaved: None,
                        report,
                    }),
                )
            }
            Err(detail) => {
                if let Some(filters) = view.filters.as_mut() {
                    filters.failed(detail);
                }
                only(Task::none())
            }
        },
        SearchMessage::Move(delta) => {
            view.move_cursor(delta, rows);
            only(Task::none())
        }
        SearchMessage::Page(direction) => {
            view.page(direction, rows);
            only(Task::none())
        }
        SearchMessage::First => {
            view.first(rows);
            only(Task::none())
        }
        SearchMessage::Last => {
            view.last(rows);
            only(Task::none())
        }
        SearchMessage::Activate => (Task::none(), Some(cursor_activation(view))),
        SearchMessage::RowClicked(index) => {
            view.select_row(index, rows);
            only(release_focus())
        }
        SearchMessage::RowActivated(index) => {
            view.select_row(index, rows);
            (Task::none(), Some(cursor_activation(view)))
        }
        SearchMessage::ToggleTagAt(index) => {
            view.select_row(index, rows);
            view.tag_and_move(0, rows);
            only(release_focus())
        }
        // The menu is the files'; a mail has none yet.
        SearchMessage::ContextAt(index) if view.mail_at(index).is_some() => {
            view.select_row(index, rows);
            only(release_focus())
        }
        SearchMessage::ContextAt(index) => {
            // As in the panel: a click outside the tags drops them, so the
            // menu cannot act on files the user did not point at.
            if !view.is_tagged(index) {
                view.tagged.clear();
            }
            view.select_row(index, rows);
            (Task::none(), Some(Action::OpenContextMenu))
        }
        SearchMessage::Scrolled(delta) => {
            view.scroll(delta, rows);
            only(Task::none())
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use iced::Size;

    use super::*;
    use crate::ctx::SearchIndex;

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
        let by_key = send(&mut search, SearchMessage::Activate, &ctx(false));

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

        send(&mut search, SearchMessage::OriginStep(1), &ctx(false));
        assert_eq!(view(&search).origin, Origin::Files, "names have the keys");

        send(
            &mut search,
            SearchMessage::SetOrigin(Origin::Files),
            &ctx(false),
        );
        assert_eq!(view(&search).focused, SearchField::Origin);
        send(&mut search, SearchMessage::OriginStep(1), &ctx(false));
        assert_eq!(view(&search).origin, Origin::Mails);
        send(&mut search, SearchMessage::OriginStep(1), &ctx(false));
        assert_eq!(view(&search).origin, Origin::Mails, "stops at the end");
        send(&mut search, SearchMessage::OriginStep(-1), &ctx(false));
        send(&mut search, SearchMessage::OriginStep(-1), &ctx(false));
        assert_eq!(view(&search).origin, Origin::All);
        send(&mut search, SearchMessage::OriginStep(-1), &ctx(false));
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

        let (task, _) = update(&mut search, SearchMessage::Move(0), &ctx);
        settle(&mut search, task, &ctx).await;
        let (second, _) = update(&mut search, SearchMessage::Move(1), &ctx);
        settle(&mut search, second, &ctx).await;

        let asks = index.provenance_asks.lock().unwrap();
        assert_eq!(asks.len(), 1, "one lookup, asked once for both rows");
        assert_eq!(asks[0].len(), 2);
        let first = view(&search)
            .provenance_of(Path::new("/root/a.txt"))
            .unwrap();
        assert!(first.filed);
    }
}

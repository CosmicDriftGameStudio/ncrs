use super::*;

fn line(number: u64) -> LineMatch {
    LineMatch {
        number,
        text: format!("line {number}"),
        ranges: std::iter::once(0..4).collect(),
    }
}

fn found(path: &str, lines: &[u64]) -> SearchEvent {
    SearchEvent::File {
        path: PathBuf::from(path),
        lines: lines.iter().map(|&number| line(number)).collect(),
        size: 0,
        modified: None,
    }
}

fn view_with(events: Vec<SearchEvent>) -> SearchView {
    let mut view = SearchView::new(PathBuf::from("/root"));
    view.begin(1);
    for event in events {
        view.apply_event(event);
    }
    view
}

fn paths(view: &SearchView) -> Vec<&str> {
    view.results
        .iter()
        .map(|result| result.path.to_str().unwrap())
        .collect()
}

/// Every stop from the names on, or back from the hits.
fn stops(view: &mut SearchView, back: bool) -> Vec<SearchField> {
    view.focused = if back {
        SearchField::List
    } else {
        SearchField::Names
    };
    let mut walked = vec![view.focused];
    while let Some(next) = view.next_stop(back, false) {
        view.focused = next;
        walked.push(next);
    }
    walked
}

#[test]
fn the_stops_run_from_the_names_to_the_hits_and_back() {
    let mut view = SearchView::new(PathBuf::from("/root"));
    view.in_files = true;
    let mut order = [
        SearchField::Names,
        SearchField::Folder,
        SearchField::Query,
        SearchField::Exclude,
        SearchField::List,
    ];

    assert_eq!(stops(&mut view, false), order);
    order.reverse();
    assert_eq!(stops(&mut view, true), order);
}

#[test]
fn the_text_field_is_skipped_while_it_is_not_shown() {
    let mut view = SearchView::new(PathBuf::from("/root"));

    assert_eq!(
        stops(&mut view, false),
        [
            SearchField::Names,
            SearchField::Folder,
            SearchField::Exclude,
            SearchField::List
        ]
    );
}

#[test]
fn found_files_lists_every_file_in_display_order() {
    let view = view_with(vec![
        found("/root/b.txt", &[1]),
        found("/root/a.txt", &[2, 3]),
    ]);
    assert_eq!(
        view.found_files(),
        [PathBuf::from("/root/a.txt"), PathBuf::from("/root/b.txt")]
    );
}

fn three_files() -> SearchView {
    view_with(vec![
        found("/root/a.txt", &[1, 2]),
        found("/root/b.txt", &[3]),
        found("/root/c.txt", &[]),
    ])
}

#[test]
fn without_tags_the_actions_take_the_cursors_file() {
    let mut view = three_files();
    view.select_row(1, 10);
    assert_eq!(view.cursor, Some(1));
    assert_eq!(view.action_files(), [PathBuf::from("/root/b.txt")]);
}

#[test]
fn with_tags_the_actions_take_exactly_the_tagged_files_in_display_order() {
    let mut view = three_files();
    view.tagged.insert(PathBuf::from("/root/c.txt"));
    view.tagged.insert(PathBuf::from("/root/a.txt"));
    assert_eq!(
        view.action_files(),
        [PathBuf::from("/root/a.txt"), PathBuf::from("/root/c.txt")]
    );
}

#[test]
fn a_tagged_folder_hides_the_tagged_entries_inside_it() {
    let mut view = view_with(vec![
        found("/root/photos", &[]),
        found("/root/photos/2026/a.jpg", &[]),
        found("/root/photos2", &[]),
    ]);
    view.tag_all();
    assert_eq!(
        view.action_files(),
        [
            PathBuf::from("/root/photos"),
            PathBuf::from("/root/photos2")
        ]
    );
}

#[test]
fn without_a_cursor_and_tags_the_actions_take_nothing() {
    let mut view = three_files();
    view.cursor = None;
    assert!(view.action_files().is_empty());
}

#[test]
fn tagging_moves_to_the_next_file() {
    let mut view = three_files();
    view.tag_and_move(1, 10);
    assert_eq!(view.cursor, Some(1));
    view.tag_and_move(1, 10);
    assert_eq!(view.cursor, Some(2));
    assert!(view.is_tagged(0) && view.is_tagged(1) && !view.is_tagged(2));
    // At the last file the tag still toggles and the cursor stays.
    view.tag_and_move(1, 10);
    assert_eq!(view.cursor, Some(2));
    assert!(view.is_tagged(2));
}

#[test]
fn tagging_upwards_goes_to_the_previous_file() {
    let mut view = three_files();
    view.select_row(1, 10);
    view.tag_and_move(-1, 10);
    assert_eq!(view.cursor, Some(0));
    assert!(view.is_tagged(1));
}

#[test]
fn tagging_twice_removes_the_tag() {
    let mut view = three_files();
    view.tag_and_move(1, 10);
    view.first(10);
    view.tag_and_move(1, 10);
    assert!(!view.is_tagged(0));
}

#[test]
fn tag_all_and_a_new_search_clear_it() {
    let mut view = three_files();
    view.tag_all();
    assert_eq!(view.tagged.len(), 3);
    view.tagged.clear();
    assert_eq!(view.action_files().len(), 1);
    view.tag_all();
    view.begin(2);
    assert!(view.tagged.is_empty());
}

#[test]
fn files_are_kept_sorted_by_path_whatever_order_they_arrive_in() {
    let view = view_with(vec![
        found("/root/b.txt", &[1]),
        found("/root/a.txt", &[1]),
        found("/root/sub/c.txt", &[1]),
    ]);
    assert_eq!(
        paths(&view),
        ["/root/a.txt", "/root/b.txt", "/root/sub/c.txt"]
    );
}

#[test]
fn the_cursor_stays_on_the_first_row_until_the_user_moves_it() {
    let mut view = view_with(vec![found("/root/m.txt", &[1])]);
    assert_eq!(view.cursor, Some(0));
    view.apply_event(found("/root/a.txt", &[1]));
    assert_eq!(view.cursor, Some(0));
    assert_eq!(
        view.cursor_target().unwrap().0,
        PathBuf::from("/root/a.txt")
    );
}

#[test]
fn after_the_user_moved_the_cursor_it_stays_on_its_file_when_files_sort_in_front() {
    let mut view = view_with(vec![found("/root/m.txt", &[4, 9])]);
    view.move_cursor(0, 10);
    assert_eq!(view.cursor, Some(0));

    view.apply_event(found("/root/a.txt", &[1]));
    view.apply_event(found("/root/z.txt", &[1]));

    assert_eq!(view.cursor, Some(1));
    assert_eq!(
        view.cursor_target(),
        Some((PathBuf::from("/root/m.txt"), Some(4)))
    );
}

#[test]
fn the_cursor_is_clamped_and_scrolls_into_view() {
    let events = (0..20)
        .map(|i| found(&format!("/root/f{i:02}.txt"), &[]))
        .collect();
    let mut view = view_with(events);
    view.move_cursor(-5, 5);
    assert_eq!((view.cursor, view.scroll_offset), (Some(0), 0));
    view.move_cursor(7, 5);
    assert_eq!((view.cursor, view.scroll_offset), (Some(7), 3));
    view.last(5);
    assert_eq!((view.cursor, view.scroll_offset), (Some(19), 15));
    view.page(-1, 5);
    assert_eq!(view.cursor, Some(14));
    view.first(5);
    assert_eq!((view.cursor, view.scroll_offset), (Some(0), 0));
}

#[test]
fn an_empty_result_list_does_not_panic() {
    let mut view = SearchView::new(PathBuf::from("/root"));
    view.move_cursor(3, 5);
    view.last(5);
    view.scroll(ScrollDelta::Lines { x: 0.0, y: -3.0 }, 5);
    assert_eq!(view.cursor, None);
    assert_eq!(view.cursor_target(), None);
}

#[test]
fn the_wheel_scrolls_by_rows_and_holds_the_cursor_inside() {
    let events = (0..20)
        .map(|i| found(&format!("/root/f{i:02}.txt"), &[]))
        .collect();
    let mut view = view_with(events);
    view.scroll(ScrollDelta::Lines { x: 0.0, y: -3.0 }, 5);
    assert_eq!(view.scroll_offset, 3);
    assert_eq!(view.cursor, Some(3));
    view.scroll(ScrollDelta::Lines { x: 0.0, y: -100.0 }, 5);
    assert_eq!(view.scroll_offset, 15);
    let half_a_row = HIT_LIST_ROW_HEIGHT / 2.0;
    view.scroll(
        ScrollDelta::Pixels {
            x: 0.0,
            y: half_a_row,
        },
        5,
    );
    assert_eq!(view.scroll_offset, 15, "half a row does not move yet");
    view.scroll(
        ScrollDelta::Pixels {
            x: 0.0,
            y: half_a_row,
        },
        5,
    );
    assert_eq!(view.scroll_offset, 14);
}

#[test]
fn the_index_answer_is_cut_at_the_limit_and_the_rest_is_counted() {
    let mut view = SearchView::new(PathBuf::from("archive"));
    view.filters = Some(crate::filters::tests::loaded_search());

    view.mirror_index_within(10, 2);

    assert_eq!((view.results.len(), view.not_shown), (2, 4));
    view.mirror_index_within(10, 10);
    assert_eq!((view.results.len(), view.not_shown), (6, 0));
}

#[test]
fn progress_and_the_end_are_recorded() {
    let mut view = view_with(vec![]);
    view.apply_event(SearchEvent::Progress {
        scanned: 40,
        skipped: 2,
    });
    assert_eq!((view.scanned, view.skipped, view.running), (40, 2, true));
    let totals = SearchTotals {
        scanned: 90,
        files: 1,
        folders: 0,
        matches: 3,
        skipped: 5,
        truncated: false,
    };
    view.apply_event(SearchEvent::Finished(totals));
    assert_eq!(view.totals, Some(totals));
    assert_eq!((view.scanned, view.skipped, view.running), (90, 5, false));
}

#[test]
fn the_engine_query_carries_the_fields() {
    let mut view = SearchView::new(PathBuf::from("/root"));
    view.query = "needle".into();
    view.names = "*.rs".into();
    view.in_files = true;
    view.exclude = "target/".into();
    view.regex = true;
    view.case_sensitive = true;
    let query = view.query_for_engine();
    assert_eq!(query.root, PathBuf::from("/root"));
    assert_eq!(query.text, "needle");
    assert_eq!(query.include, "*.rs");
    assert_eq!(query.exclude, "target/");
    assert!(query.regex && query.case_sensitive && !query.whole_word);
    assert!(query.same_file_system);
}

#[test]
fn the_cursor_target_names_the_file_and_its_first_match() {
    let view = view_with(vec![
        found("/root/a.txt", &[7, 9]),
        found("/root/b.txt", &[]),
    ]);
    assert_eq!(
        view.cursor_target(),
        Some((PathBuf::from("/root/a.txt"), Some(7)))
    );
    let mut moved = view;
    moved.move_cursor(1, 10);
    assert_eq!(
        moved.cursor_target(),
        Some((PathBuf::from("/root/b.txt"), None))
    );
}

#[test]
fn a_content_row_shows_the_first_match_and_counts_the_others() {
    let view = view_with(vec![
        found("/root/a.txt", &[7, 9, 12]),
        found("/root/b.txt", &[3]),
    ]);
    let several = &view.results[0];
    assert_eq!(several.first_match().map(|m| m.number), Some(7));
    assert_eq!(several.more_matches(), 2);
    let single = &view.results[1];
    assert_eq!(single.first_match().map(|m| m.number), Some(3));
    assert_eq!(single.more_matches(), 0);
}

#[test]
fn a_name_search_has_no_matching_line_to_show() {
    let view = view_with(vec![found("/root/a.txt", &[])]);
    assert_eq!(view.results[0].first_match(), None);
    assert_eq!(view.results[0].more_matches(), 0);
}

#[test]
fn a_content_search_has_three_line_rows_and_a_name_search_two() {
    let height_is =
        |view: &SearchView, expected: f32| view.row_height().total_cmp(&expected).is_eq();
    let mut view = SearchView::new(PathBuf::from("/root"));
    view.begin(1);
    assert!(height_is(&view, HIT_LIST_ROW_HEIGHT));
    view.query = "needle".into();
    view.in_files = true;
    view.begin(2);
    assert!(height_is(&view, SEARCH_CONTENT_ROW_HEIGHT));
    view.query.clear();
    assert!(
        height_is(&view, SEARCH_CONTENT_ROW_HEIGHT),
        "the height is fixed for the result set"
    );
    view.begin(3);
    assert!(height_is(&view, HIT_LIST_ROW_HEIGHT));
}

#[test]
fn the_entry_of_a_result_carries_its_size_and_date() {
    let modified = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(86_400);
    let result = FileResult {
        path: PathBuf::from("/root/sub/a.txt"),
        is_dir: false,
        lines: Vec::new(),
        size: 42,
        modified: Some(modified),
    };
    let entry = result.entry().unwrap();
    assert_eq!(entry.name, std::ffi::OsString::from("a.txt"));
    assert_eq!((entry.size, entry.modified), (42, Some(modified)));
    assert!(!entry.is_dir);
}

#[test]
fn the_text_is_searched_only_while_the_box_is_ticked() {
    let mut view = SearchView::new(PathBuf::from("/root"));
    view.names = "*.md".into();
    view.query = "needle".into();
    assert!(view.is_name_search());
    assert_eq!(view.query_for_engine().text, "");
    view.in_files = true;
    assert!(!view.is_name_search());
    assert_eq!(view.query_for_engine().text, "needle");
    assert_eq!(view.query_for_engine().include, "*.md");
}

#[test]
fn names_ignore_the_case_toggle_while_the_box_is_off() {
    let mut view = SearchView::new(PathBuf::from("/root"));
    view.case_sensitive = true;
    assert!(!view.query_for_engine().case_sensitive);
    view.in_files = true;
    assert!(view.query_for_engine().case_sensitive);
}

#[test]
fn a_folder_hit_is_a_folder_row() {
    let mut view = view_with(vec![]);
    view.apply_event(SearchEvent::Folder {
        path: PathBuf::from("/root/docs"),
        modified: None,
    });
    view.apply_event(found("/root/a.txt", &[]));
    assert_eq!(paths(&view), ["/root/a.txt", "/root/docs"]);
    assert!(!view.results[0].entry().unwrap().is_dir);
    assert!(view.results[1].entry().unwrap().is_dir);
}

#[test]
fn the_hit_list_is_named_after_the_text_or_else_the_names() {
    let mut view = SearchView::new(PathBuf::from("/root"));
    view.names = " *.pdf ".into();
    view.query = "needle".into();
    assert_eq!(view.hit_list_title(), "*.pdf");
    view.in_files = true;
    assert_eq!(view.hit_list_title(), "needle");
}

#[test]
fn a_batch_is_merged_into_the_sorted_results_and_replaces_a_path_seen_before() {
    let mut view = view_with(vec![found("/root/b", &[1])]);
    view.apply_events(vec![
        found("/root/c", &[]),
        found("/root/a", &[]),
        found("/root/b", &[2, 3]),
    ]);

    assert_eq!(paths(&view), ["/root/a", "/root/b", "/root/c"]);
    assert_eq!(view.results[1].lines.len(), 2);
}

fn mail_hit(id: i64, account: &str, folder: &str) -> ncrs_index::MailHit {
    ncrs_index::MailHit {
        id: DocumentId::from_number(id),
        account: account.to_owned(),
        folder: folder.to_owned(),
        sender: "Ada".to_owned(),
        subject: format!("Mail {id}"),
        sent_at: None,
        gone_since: None,
        snippet: None,
        size: None,
        tags: Vec::new(),
        attachment_names: Vec::new(),
        filed_to: None,
        recognised: None,
    }
}

fn view_with_mails(origin: Origin) -> SearchView {
    let mut view = view_with(vec![found("/root/a.txt", &[1]), found("/root/b.txt", &[2])]);
    view.origin = origin;
    view.mail.ask("rent");
    view.mail_ran(vec![
        mail_hit(7, "work", "INBOX"),
        mail_hit(8, "home", "INBOX"),
        mail_hit(9, "work", "Archive"),
    ]);
    view
}

fn day(days: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(days * 86_400)
}

fn dated_mail(id: i64, days: i64) -> ncrs_index::MailHit {
    ncrs_index::MailHit {
        sent_at: chrono::DateTime::from_timestamp(days * 86_400, 0),
        ..mail_hit(id, "work", "INBOX")
    }
}

fn dated_file(path: &str, days: u64) -> SearchEvent {
    SearchEvent::File {
        path: PathBuf::from(path),
        lines: Vec::new(),
        size: 0,
        modified: Some(day(days)),
    }
}

/// Files a (day 10) and c (day 30), mails 7 (day 20) and 8 (day 40).
fn mixed_view() -> SearchView {
    let mut view = SearchView::new(PathBuf::from("/root"));
    view.origin = Origin::All;
    view.begin(1);
    view.apply_events(vec![
        dated_file("/root/a.txt", 10),
        dated_file("/root/c.txt", 30),
    ]);
    view.mail.ask("rent");
    view.mail_ran(vec![dated_mail(7, 20), dated_mail(8, 40)]);
    view
}

fn row_order(view: &SearchView) -> Vec<String> {
    (0..view.row_count())
        .map(|index| match view.row_at(index).unwrap() {
            RowRef::File(file) => view.results[file].path.display().to_string(),
            RowRef::Mail(_) => format!("mail {}", view.mail_at(index).unwrap().hit.id.number()),
        })
        .collect()
}

#[test]
fn files_and_mails_are_one_list_by_date_newest_first() {
    let view = mixed_view();

    assert_eq!(
        row_order(&view),
        ["mail 8", "/root/c.txt", "mail 7", "/root/a.txt"]
    );
}

#[test]
fn without_mails_the_files_stay_in_the_order_of_the_results() {
    let mut view = mixed_view();

    view.choose_origin(Origin::Files);

    assert_eq!(row_order(&view), ["/root/a.txt", "/root/c.txt"]);
}

#[test]
fn the_cursor_walks_a_mixed_list_and_names_file_or_mail_on_each_row() {
    let mut view = mixed_view();

    view.first(10);
    assert_eq!(view.cursor_mail(), Some(DocumentId::from_number(8)));
    assert_eq!(view.cursor_target(), None);
    view.move_cursor(1, 10);
    assert_eq!(view.cursor_mail(), None);
    assert_eq!(
        view.cursor_target().unwrap().0,
        PathBuf::from("/root/c.txt")
    );
    view.last(10);
    assert_eq!(
        view.cursor_target().unwrap().0,
        PathBuf::from("/root/a.txt")
    );
}

#[test]
fn marking_a_file_in_a_mixed_list_follows_its_row_not_its_place_in_the_results() {
    let mut view = mixed_view();

    view.select_row(1, 10);
    view.tag_and_move(1, 10);

    assert!(view.is_tagged(1), "c.txt is on row 1");
    assert!(!view.is_tagged(3), "a.txt is on row 3");
    assert_eq!(view.cursor, Some(2));
    assert_eq!(view.action_files(), [PathBuf::from("/root/c.txt")]);
    view.tag_and_move(1, 10);
    assert!(!view.is_tagged(2), "a mail row takes no mark");
}

#[test]
fn the_cursor_stays_on_its_row_when_a_newer_hit_sorts_in_front() {
    let mut view = mixed_view();
    view.select_row(2, 10);
    assert_eq!(view.cursor_mail(), Some(DocumentId::from_number(7)));

    view.apply_event(dated_file("/root/new.txt", 50));

    assert_eq!(view.cursor, Some(3));
    assert_eq!(view.cursor_mail(), Some(DocumentId::from_number(7)));
}

#[test]
fn scrolling_and_the_last_row_count_the_mixed_rows() {
    let mut view = mixed_view();

    view.last(2);

    assert_eq!(view.cursor, Some(3));
    assert_eq!(view.scroll_offset, 2);
}

#[test]
fn only_the_file_rows_in_view_are_asked_for_their_provenance_once() {
    let mut view = mixed_view();

    let first = view.provenance_to_ask(2);
    let again = view.provenance_to_ask(2);
    view.scroll_offset = 2;
    let rest = view.provenance_to_ask(2);

    assert_eq!(first, [PathBuf::from("/root/c.txt")]);
    assert!(again.is_empty());
    assert_eq!(rest, [PathBuf::from("/root/a.txt")]);
}

#[test]
fn the_mails_are_listed_after_the_files_when_the_origin_has_mails() {
    let view = view_with_mails(Origin::All);

    assert_eq!(view.row_count(), 5);
    assert!(view.mail_at(1).is_none(), "row 1 is a file");
    assert_eq!(view.mail_at(2).unwrap().hit.id, DocumentId::from_number(7));
    assert_eq!(view.mail_at(4).unwrap().hit.id, DocumentId::from_number(9));
    assert!(view.mail_at(5).is_none());
}

#[test]
fn only_the_files_are_listed_for_the_origin_files() {
    let view = view_with_mails(Origin::Files);

    assert_eq!(view.row_count(), 2);
    assert_eq!(view.mail_count(), 0);
    assert!(view.mail_at(2).is_none());
}

#[test]
fn the_cursor_walks_onto_the_mails_and_names_the_one_it_is_on() {
    let mut view = view_with_mails(Origin::All);

    view.select_row(1, 10);
    assert_eq!(view.cursor_mail(), None);
    view.move_cursor(1, 10);
    assert_eq!(view.cursor_mail(), Some(DocumentId::from_number(7)));
    view.last(10);
    assert_eq!(view.cursor_mail(), Some(DocumentId::from_number(9)));
    assert_eq!(view.cursor_target(), None, "a mail is no file to act on");
    assert!(view.action_files().is_empty());
}

#[test]
fn the_cursor_stays_on_its_mail_when_files_stream_in() {
    let mut view = view_with_mails(Origin::All);
    view.select_row(3, 10);

    view.apply_event(found("/root/c.txt", &[1]));

    assert_eq!(view.cursor_mail(), Some(DocumentId::from_number(8)));
}

#[test]
fn the_account_facet_narrows_the_listed_mails_and_the_rows() {
    let mut view = view_with_mails(Origin::Mails);
    view.clear_results();

    view.toggle_mail_facet(crate::filters::MailFacetValue::Account("work".to_owned()));

    assert_eq!(view.row_count(), 2);
    assert_eq!(view.mail_at(1).unwrap().hit.id, DocumentId::from_number(9));
}

#[test]
fn leaving_the_files_out_keeps_their_number_for_the_origin_choice() {
    let mut view = view_with_mails(Origin::All);
    assert_eq!(view.files_counted(), Some(2));

    view.choose_origin(Origin::Mails);
    view.clear_results();

    assert_eq!(view.files_counted(), Some(2));
    view.choose_origin(Origin::Files);
    assert_eq!(view.files_counted(), Some(0));
}

#[test]
fn the_mails_are_searched_for_the_names_unless_the_text_in_files_is_on() {
    let mut view = SearchView::new(PathBuf::from("/root"));
    view.names = "*.pdf; rent".to_owned();
    assert_eq!(view.mail_words(), ".pdf  rent");

    view.in_files = true;
    view.query = "deposit".to_owned();
    assert_eq!(view.mail_words(), "deposit");
}

#[test]
fn the_choice_of_the_origin_is_a_stop_while_there_are_filters() {
    let mut view = SearchView::new(PathBuf::from("/root"));
    view.filters = Some(SearchFilters::new(std::sync::Arc::default()));

    assert_eq!(
        stops(&mut view, false),
        [
            SearchField::Names,
            SearchField::Folder,
            SearchField::Origin,
            SearchField::List
        ]
    );
}

#[test]
fn a_narrowed_index_answer_keeps_the_file_or_the_row_number_of_a_moved_cursor() {
    let mut view = SearchView::new(PathBuf::from("archive"));
    view.filters = Some(crate::filters::tests::loaded_search());
    view.mirror_index(10);
    let files = view.found_files();
    let without = |file: usize| {
        files[file]
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned()
    };

    view.select_row(2, 10);
    view.exclude = without(0);
    view.mirror_index(10);
    assert_eq!(view.cursor_target().unwrap().0, files[2], "its file");
    assert_eq!(view.cursor, Some(1));

    view.exclude = without(2);
    view.mirror_index(10);
    assert_eq!(view.cursor, Some(1), "its row number");

    view.exclude.clear();
    view.mirror_index(10);
    view.last(10);
    view.exclude = without(files.len() - 1);
    view.mirror_index(10);
    assert_eq!(view.cursor, Some(files.len() - 2), "the last row left");

    view.forget_place();
    view.exclude.clear();
    view.mirror_index(10);
    assert_eq!(view.cursor, Some(0), "another question");
}

#[test]
fn mails_without_files_put_the_cursor_on_the_first_row() {
    let mut view = SearchView::new(PathBuf::from("/root"));
    view.origin = Origin::Mails;
    view.mail.ask("rent");
    view.mail_ran(vec![dated_mail(7, 20), dated_mail(8, 40)]);
    assert_eq!(view.cursor, Some(0));

    view.last(10);
    view.clear_results();
    assert_eq!(view.cursor, Some(0));
}

#[test]
fn a_new_answer_of_mails_moves_only_a_cursor_the_user_put_somewhere() {
    let answer = || vec![dated_mail(9, 50), dated_mail(8, 40), dated_mail(7, 20)];
    let mut untouched = mixed_view();
    assert_eq!(untouched.cursor_mail(), Some(DocumentId::from_number(8)));
    untouched.mail_ran(answer());
    assert_eq!(untouched.cursor, Some(0), "the newest hit");

    let mut moved = mixed_view();
    moved.first(10);
    moved.mail_ran(answer());
    assert_eq!(moved.cursor_mail(), Some(DocumentId::from_number(8)));

    moved.last(10);
    moved.choose_origin(Origin::Mails);
    moved.last(10);
    moved.mail_ran(vec![dated_mail(9, 50)]);
    assert_eq!(moved.rows.len(), 1, "no file is left in the list");
    assert_eq!(moved.cursor, Some(0), "the last row left");
}

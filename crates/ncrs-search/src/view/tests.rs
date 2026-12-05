use super::summary::with_unfinished;
use super::*;

fn result_with(lines: usize) -> FileResult {
    FileResult {
        path: std::path::PathBuf::from("/root/a.txt"),
        is_dir: false,
        lines: (1..=lines as u64)
            .map(|number| LineMatch {
                number,
                text: "needle".to_owned(),
                ranges: std::iter::once(0..6).collect(),
            })
            .collect(),
        size: 0,
        modified: None,
    }
}

#[test]
fn more_matching_lines_are_counted_behind_the_first() {
    for (lang, expected) in [
        (Language::English, "+3 more"),
        (Language::German, "+3 weitere"),
    ] {
        assert_eq!(
            more_matches_text(&result_with(4), lang).as_deref(),
            Some(expected)
        );
    }
}

#[test]
fn a_file_with_one_matching_line_or_none_has_no_count() {
    assert_eq!(more_matches_text(&result_with(1), Language::English), None);
    assert_eq!(more_matches_text(&result_with(0), Language::English), None);
}

#[test]
fn the_summary_names_the_accounts_that_are_not_read_to_the_end_while_mails_are_searched() {
    let mut search = SearchView::new(std::path::PathBuf::from("/root"));
    search.mail_unfinished = vec!["Privat".to_owned(), "Gmail".to_owned()];
    search.origin = ncrs_index::Origin::All;

    assert_eq!(
        with_unfinished("41 Dateien".to_owned(), &search, Language::German),
        "41 Dateien \u{b7} Privat, Gmail noch nicht fertig gelesen"
    );

    search.origin = ncrs_index::Origin::Files;
    assert_eq!(
        with_unfinished("41 Dateien".to_owned(), &search, Language::German),
        "41 Dateien"
    );
}

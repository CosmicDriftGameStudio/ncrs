use super::fixtures::{amount, hit, hit_with, loaded_list, ran_list, stored_queries, THIS_YEAR};
use super::*;

#[test]
fn templates_are_the_invoices_of_this_year_then_contracts_and_open_invoices() {
    let names = templates(2026, Language::English).map(|(name, _)| name);
    assert_eq!(
        names,
        [
            Msg::SavedQueriesTemplateNone,
            Msg::SavedQueriesTemplateInvoicesOfYear,
            Msg::SavedQueriesTemplateContracts,
            Msg::SavedQueriesTemplateOpenInvoices,
        ]
    );
}

#[test]
fn a_template_asks_for_exactly_its_criteria() {
    for lang in [Language::English, Language::German] {
        let [_, (_, invoices), (_, contracts), _] = templates(2026, lang);
        assert_eq!(
            invoices,
            QuerySpec {
                year: Some(2026),
                kind: Some("invoice".to_owned()),
                ..QuerySpec::default()
            }
        );
        assert_eq!(contracts.kind, Some("contract".to_owned()));
    }
    let [.., (name, open)] = templates(2026, Language::German);
    assert_eq!(
        open,
        QuerySpec {
            kind: Some("invoice".to_owned()),
            tags: ["offen".to_owned()].into(),
            ..QuerySpec::default()
        }
    );
    assert_eq!(Language::English.text(name), "Open invoices");
}

#[test]
fn totals_add_up_per_currency_by_code_and_skip_hits_without_amount() {
    let results = vec![
        hit_with(Some(amount(1_000, "USD")), false),
        hit_with(Some(amount(250, "EUR")), false),
        hit_with(None, false),
        hit_with(Some(amount(-50, "EUR")), true),
        hit_with(Some(amount(1, "USD")), false),
    ];

    assert_eq!(
        totals(&results),
        vec![amount(200, "EUR"), amount(1_001, "USD")]
    );
    let none = vec![hit_with(None, false)];
    assert!(totals(&none).is_empty());
}

#[test]
fn totals_saturate_instead_of_wrapping() {
    let results = vec![
        hit_with(Some(amount(i64::MAX, "EUR")), false),
        hit_with(Some(amount(5, "EUR")), false),
    ];

    assert_eq!(totals(&results), vec![amount(i64::MAX, "EUR")]);
}

#[test]
fn the_page_opens_busy_and_the_loaded_list_selects_nothing_until_a_report_is_chosen() {
    let mut list = SavedQueries::new(THIS_YEAR);
    assert!(list.busy);
    assert!(list.selected().is_none());

    list.loaded(stored_queries());

    assert!(!list.busy);
    assert!(list.selected().is_none());

    list.select(0);

    assert_eq!(list.name, "Company A 2024");
}

#[test]
fn selecting_a_report_takes_its_name_and_clears_what_was_found() {
    let mut list = ran_list();
    assert!(list.shown.hits.is_some());

    list.select(1);

    assert_eq!(list.selected(), list.rows.get(1));
    assert_eq!(list.name, "Taxes 2023");
    assert!(list.shown.hits.is_none());
}

#[test]
fn running_asks_for_the_criteria_of_the_selection_and_counts_the_hits() {
    let mut list = loaded_list();
    let id = list.selected().unwrap().id;

    let (serial, spec) = list.begin_run().unwrap();
    assert_eq!(spec.year, Some(2024));
    list.ran(serial, vec![hit("a.pdf", false), hit("b.pdf", true)]);

    assert_eq!(list.shown.hits.as_ref().unwrap().len(), 2);
    assert_eq!(list.hits().iter().filter(|hit| hit.missing).count(), 1);
    assert_eq!(list.hit_counts.get(&id), Some(&2));
}

#[test]
fn the_answer_of_an_older_run_is_dropped() {
    let mut list = loaded_list();
    let (old, _) = list.begin_run().unwrap();
    list.select(1);
    let (current, _) = list.begin_run().unwrap();

    list.ran(old, vec![hit("a.pdf", false)]);
    assert!(list.shown.hits.is_none());
    list.ran(current, vec![hit("b.pdf", false)]);
    assert_eq!(list.shown.hits.as_ref().unwrap().len(), 1);
}

#[test]
fn a_search_handed_over_is_the_unsaved_row_until_it_is_saved() {
    let mut list = SavedQueries::new(THIS_YEAR);
    let spec = QuerySpec {
        year: Some(2025),
        ..QuerySpec::default()
    };
    list.prefill("Mine".to_owned(), spec.clone());
    assert!(list.unsaved.is_some() && list.dialog().is_none());

    list.loaded(stored_queries());

    assert!(list.selected().is_none());
    assert_eq!(list.unsaved, Some(spec.clone()));
    assert_eq!(list.name, "Mine");
    let request = list.begin_save().unwrap();
    assert_eq!(request.id, None);
    assert_eq!(request.spec, spec);

    list.saved(stored_queries()[0].id);
    assert!(list.unsaved.is_none());
}

#[test]
fn leaving_the_unsaved_row_drops_it() {
    let mut list = SavedQueries::new(THIS_YEAR);
    list.prefill(String::new(), QuerySpec::default());
    list.loaded(stored_queries());

    list.select(0);

    assert!(list.unsaved.is_none());
    assert_eq!(list.selected(), list.rows.first());
}

#[test]
fn saving_needs_a_name_and_a_rename_changes_the_selected_report() {
    let mut list = loaded_list();
    let id = list.selected().unwrap().id;

    list.set_name("  ".to_owned());
    assert!(list.begin_save().is_none());
    assert_eq!(list.shown.problem, Some(Problem::NameMissing));

    list.set_name("Renamed".to_owned());
    let request = list.begin_save().unwrap();
    assert_eq!(request.id, Some(id));
    assert_eq!(request.name, "Renamed");
    assert!(list.busy);
}

#[test]
fn a_renamed_report_in_its_dialog_holds_unsaved_input() {
    let mut list = loaded_list();
    list.begin_edit(0);
    assert!(list.edit_is_open());
    assert!(!list.holds_unsaved_input());

    list.set_name("Renamed".to_owned());

    assert!(list.holds_unsaved_input());
}

#[test]
fn a_new_report_holds_input_only_once_something_is_filled_in() {
    let mut list = loaded_list();
    list.begin_new();
    assert!(list.edit_is_open());
    assert!(!list.holds_unsaved_input());

    list.set_name("Invoices".to_owned());
    assert!(list.holds_unsaved_input());

    list.set_name(" ".to_owned());
    assert!(!list.holds_unsaved_input());

    list.choose_template(1, Language::English);
    list.set_name(String::new());
    assert!(list.holds_unsaved_input());
}

#[test]
fn deleting_asks_first_and_only_the_second_step_deletes() {
    let mut list = loaded_list();
    assert!(list.begin_delete().is_none());

    list.ask_delete();
    assert!(list.dialog() == Some(&Dialog::Delete));
    assert!(list.dialog().is_some());
    list.cancel_step();
    assert!(list.begin_delete().is_none());

    list.ask_delete();
    let id = list.begin_delete().unwrap();
    list.deleted(id);
    assert!(list.selected().is_none());
}

#[test]
fn the_export_asks_first_and_only_the_go_hands_over_the_files() {
    let mut list = ran_list();
    assert!(list.begin_export().is_none());

    list.start_export(PathBuf::from("out"));
    assert_eq!(query_work::copies_of(list.hits()), 2);
    let (hits, folder) = list.begin_export().unwrap();
    assert_eq!(folder, PathBuf::from("out"));
    assert_eq!(hits.len(), 3);

    list.export_done(ExportSummary {
        copied: 2,
        skipped_existing: 0,
        skipped_missing: 1,
        csv_path: PathBuf::from("out/x.csv"),
    });
    assert!(list.shown.exported.is_some());
    assert!(!list.busy);
}

#[test]
fn nothing_to_copy_still_opens_the_export_step_and_shows_zero() {
    let mut list = loaded_list();
    let (serial, _) = list.begin_run().unwrap();
    list.ran(serial, vec![hit("gone.pdf", true)]);

    list.start_export(PathBuf::from("out"));

    assert!(list.dialog().is_some());
    assert_eq!(query_work::copies_of(list.hits()), 0);
}

#[test]
fn an_export_waiting_for_a_run_is_forgotten_when_the_report_changes() {
    let mut list = loaded_list();
    list.begin_run().unwrap();
    list.start_export(PathBuf::from("out"));
    list.begin_new();
    let (serial, _) = list.begin_run().unwrap();
    list.ran(serial, vec![hit("a.pdf", false)]);
    assert!(list.edit_is_open());
}

#[test]
fn an_export_waiting_for_a_run_is_forgotten_when_the_run_fails() {
    let mut list = loaded_list();
    list.begin_run().unwrap();
    list.start_export(PathBuf::from("out"));
    list.failed("boom".to_owned());
    let serial = list.begin_run().unwrap().0;
    list.ran(serial, vec![hit("a.pdf", false)]);
    assert!(list.dialog().is_none());
}

#[test]
fn the_counts_of_the_list_are_kept_by_report() {
    let mut list = loaded_list();
    let ids: Vec<_> = list.rows.iter().map(|query| query.id).collect();

    list.hit_counts.extend([(ids[0], 38), (ids[1], 7)]);

    assert_eq!(list.hit_counts.get(&ids[0]), Some(&38));
    assert_eq!(list.hit_counts.get(&ids[1]), Some(&7));
}

#[test]
fn a_failure_ends_busy_and_is_shown() {
    let mut list = SavedQueries::new(THIS_YEAR);

    list.failed("boom".to_owned());

    assert!(!list.busy);
    assert_eq!(list.shown.problem, Some(Problem::Failed("boom".to_owned())));
}

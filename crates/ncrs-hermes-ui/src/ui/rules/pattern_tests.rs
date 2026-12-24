use super::*;

#[test]
fn a_mistyped_block_offers_the_real_one_and_says_what_it_would_make() {
    let mut form = RuleForm::new();
    form.pattern = "{year}/{absender}".to_owned();

    let block = unknown_block_problem(&form, "absender", Language::German);

    assert_eq!(block.text, "{absender} gibt es nicht. Meinst du Absender?");
    assert_eq!(block.fixes.len(), 1);
    assert_eq!(block.fixes[0].0, "Absender einsetzen");
    assert_eq!(
        block.preview.as_deref(),
        Some("wird zu „{year}/{sender}“. Ein Ordner je Jahr; der Dateiname aus Absender.")
    );
}

#[test]
fn a_block_without_a_near_one_offers_nothing() {
    let form = RuleForm::new();

    let block = unknown_block_problem(&form, "zzzzzz", Language::German);

    assert!(block.fixes.is_empty());
}

#[test]
fn the_example_of_a_pattern_with_the_original_name_shows_a_name() {
    let mut form = RuleForm::new();
    form.pattern = "{year}/{original}".to_owned();

    assert_eq!(
        example_path(&form, Language::German).as_deref(),
        Some("2026/Scan_0042.pdf")
    );
}

#[test]
fn a_missing_pattern_says_so_once_a_save_was_tried() {
    let mut form = RuleForm::new();
    assert!(pattern_problem(&form, Language::German).is_none());

    assert!(form.save_request().is_none());

    let block = pattern_problem(&form, Language::German).unwrap();
    assert_eq!(
        block.text,
        "Trag ein Muster ein. Es legt fest, wie die Datei heißt und in welchen Ordner sie kommt."
    );
}

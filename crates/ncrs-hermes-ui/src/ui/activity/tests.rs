use ncrs_ui_kit::setting_rows::RowKey;

use super::*;
use crate::hermes_status::StateWord;
use crate::ui::activity_preview::filed_files_text;

#[test]
fn the_counted_nouns_use_the_singular_for_one_and_the_plural_for_two() {
    let de = Language::German;
    assert_eq!(mails_text(1, de), "1 Mail");
    assert_eq!(mails_text(2, de), "2 Mails");
    assert_eq!(files_text(1, de), "1 Datei");
    assert_eq!(files_text(2, de), "2 Dateien");
    assert_eq!(filed_files_text(1, de), "1 eingeordnete Datei");
    assert_eq!(filed_files_text(2, de), "2 eingeordnete Dateien");
}

fn idle() -> HermesStatus {
    HermesStatus {
        word: StateWord::Idle,
        working: 0,
        open: 0,
        waiting: 0,
        failed: 0,
        pdf_library_missing: false,
        stuck: false,
    }
}

fn now_rows(status: Option<HermesStatus>) -> Vec<SettingRow<'static, Message>> {
    let page = ActivityPage::new();
    groups(
        &page,
        status,
        None,
        Path::new(""),
        Language::German,
        &Palette::default(),
    )
    .into_iter()
    .next()
    .unwrap()
    .rows
}

#[test]
fn the_mailbox_line_names_the_last_sync_before_the_accounts_with_trouble() {
    let mut page = ActivityPage::new();
    page.set_mail_synced_at(Some(
        SystemTime::UNIX_EPOCH + Duration::from_secs(86_400 * 3),
    ));
    let rows_of = |shown: &ActivityPage| {
        groups(
            shown,
            Some(idle()),
            None,
            Path::new(""),
            Language::German,
            &Palette::default(),
        )
        .into_iter()
        .next()
        .unwrap()
        .rows
    };
    let calm = rows_of(&page);
    assert!(calm[1].label.starts_with("Postfächer: Abgleich "));
    assert!(!calm[1].label.ends_with(SEGMENT_SEPARATOR));
    page.set_mailbox_trouble(vec!["Firma: Passwort abgelehnt".to_owned()]);
    let troubled = rows_of(&page);
    assert!(troubled[1].label.starts_with("Postfächer: Abgleich "));
    assert!(troubled[1].label.ends_with(SEGMENT_SEPARATOR));
}

#[test]
fn a_running_first_read_is_a_line_of_its_own_above_the_status_line() {
    let mut page = ActivityPage::new();
    page.set_mail_sync(Some(MailSyncLine {
        account_label: "Privat".to_owned(),
        done: 412,
        of: 2876,
        minutes_left: Some(6),
    }));
    let rows = groups(
        &page,
        Some(idle()),
        None,
        Path::new(""),
        Language::German,
        &Palette::default(),
    )
    .into_iter()
    .next()
    .unwrap()
    .rows;
    assert_eq!(
        rows[0].label,
        "Privat: Abgleich 412 von 2.876 \u{b7} etwa 6 min"
    );
    assert_eq!(
        rows[1].label,
        "Hermes liest Mails … \u{b7} nichts in Arbeit"
    );
}

#[test]
fn an_idle_hermes_says_its_word_and_leaves_no_empty_row() {
    let rows = now_rows(Some(idle()));
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].label, "Hermes nichts in Arbeit");
    // a row without a link is a note: it shows the line as its text, not as an empty title
    assert_eq!(
        rows[0].description.as_deref(),
        Some("Hermes nichts in Arbeit")
    );
}

#[test]
fn files_that_wait_are_a_link_to_their_questions() {
    let rows = now_rows(Some(HermesStatus {
        waiting: 2,
        ..idle()
    }));

    assert!(rows[0]
        .key
        .as_ref()
        .is_some_and(|key| *key == RowKey::Buttons(vec![send(ActivityMessage::OpenWaiting)])));
}

#[test]
fn a_hermes_that_is_off_says_so_in_the_label() {
    let rows = now_rows(None);
    assert_eq!(rows[0].label, Language::German.text(Msg::ActivityPageOff));
    assert_eq!(
        rows[0].description.as_deref(),
        Some(Language::German.text(Msg::ActivityPageOff))
    );
}

fn plain_mail(file: &str) -> ActivityMail {
    ActivityMail {
        mail: ncrs_index::DocumentId::from_number(1),
        sender: "Allianz".to_owned(),
        subject: "Versicherungsschein".to_owned(),
        account: "privat".to_owned(),
        files: vec![std::path::PathBuf::from(file)],
        moved: None,
        is_undone: false,
    }
}

fn run_of_mails(mail: MailRun) -> ActivityBatch {
    ActivityBatch {
        kind: BatchKind::Hermes,
        run: ncrs_index::BatchId::from_number(1),
        at: 0,
        undone: false,
        undone_at: None,
        moves: Vec::new(),
        stayed: Vec::new(),
        name: None,
        mail: Some(mail),
    }
}

fn mail_run_named(name: &str, is_plan: bool) -> MailRun {
    MailRun {
        automatic: !is_plan,
        mails: Vec::new(),
        is_plan,
        rules: vec![(ncrs_index::RuleId::from_number(1), name.to_owned())],
    }
}

#[test]
fn a_plan_run_is_headed_plan_and_a_rule_run_rule() {
    let de = Language::German;
    assert_eq!(
        rule_parts(&mail_run_named("Alle Posteingänge", true), de),
        ["Plan Alle Posteingänge"]
    );
    assert_eq!(
        rule_parts(&mail_run_named("Telekom", false), de),
        ["Regel Telekom"]
    );
}

#[test]
fn the_question_about_a_rule_says_what_kind_the_mail_was_filed_as() {
    let mut page = ActivityPage::new();
    page.loaded(Vec::new());
    let mut question = RuleQuestion {
        rule: ncrs_index::RuleId::from_number(1),
        name: "Telekom".to_owned(),
        filed: Some(ncrs_filing::filing::UndoneFiling {
            at: 1_764_000_000,
            subject: "Auftragsbestätigung".to_owned(),
            file: None,
            kind: Some("Rechnung".to_owned()),
        }),
    };
    let with_kind = rule_question_reason(&page, &question, Language::German);
    assert!(with_kind.contains("„Auftragsbestätigung“ als Rechnung abgelegt"));
    if let Some(filed) = question.filed.as_mut() {
        filed.kind = None;
    }
    let without = rule_question_reason(&page, &question, Language::German);
    assert!(!without.contains(" als "));
}

#[test]
fn a_mail_whose_file_stayed_after_an_undo_still_counts_as_filed() {
    let stayed = "/Users/marc/Documents/Versicherung/Schein.pdf";
    let mut page = ActivityPage::new();
    let mail = plain_mail(stayed);
    let mut batch = run_of_mails(mail_run_named("Plan", true));
    batch.undone = true;
    assert!(mail_is_taken_back(&page, &batch, &mail));
    page.undone(&ncrs_filing::filing::ActivityUndo {
        undone: 0,
        left: 1,
        mails_moved_back: 1,
        mails_left: Vec::new(),
        stayed: vec![std::path::PathBuf::from(stayed)],
        ask_rules: Vec::new(),
        undone_mails: Vec::new(),
    });
    assert!(!mail_is_taken_back(&page, &batch, &mail));
}

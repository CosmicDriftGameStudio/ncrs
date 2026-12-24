use ncrs_config::config::{PauseReason, SourceSetting};
use ncrs_intake::{LocationTransfer, OnNoText, OnSeveralTargets, SortSource};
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

fn board_of(page: &ActivityPage, status: Option<HermesStatus>) -> Board<'static> {
    board_with(page, status, &Filing::default())
}

fn board_with(
    page: &ActivityPage,
    status: Option<HermesStatus>,
    filing: &Filing,
) -> Board<'static> {
    let tags = ncrs_config::file_list_tags::FileListTags::default();
    let view = ViewCtx {
        lang: Language::German,
        palette: &Palette::default(),
        window_size: iced::Size::new(1740.0, 1130.0),
        file_list_tags: &tags,
        jobs_busy: false,
        ai_download: None,
        home: Path::new(""),
        ocr_models_present: false,
        system_reads_scans: false,
    };
    board(page, &PageList::default(), status, None, filing, &view)
}

fn now_rows(status: Option<HermesStatus>) -> Vec<SettingRow<'static, Message>> {
    board_of(&ActivityPage::new(), status)
        .groups
        .into_iter()
        .next()
        .unwrap()
        .rows
}

#[test]
fn the_mailbox_line_names_the_last_sync_and_then_the_accounts_with_trouble() {
    let mut page = ActivityPage::new();
    page.set_mail_synced_at(Some(
        SystemTime::UNIX_EPOCH + Duration::from_secs(86_400 * 3),
    ));
    let status_line = |shown: &ActivityPage| {
        board_of(shown, Some(idle()))
            .groups
            .into_iter()
            .next()
            .unwrap()
            .rows
            .pop()
            .unwrap()
            .label
    };
    assert!(status_line(&page).starts_with("Hermes bereit \u{b7} Postfächer: Abgleich "));
    page.set_mailbox_trouble(vec!["Firma: Passwort abgelehnt".to_owned()]);
    assert!(status_line(&page).ends_with(&format!("{SEGMENT_SEPARATOR}Firma: Passwort abgelehnt")));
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
    let rows = board_of(&page, Some(idle())).groups.remove(0).rows;
    assert_eq!(
        rows[0].label,
        "Privat: Abgleich 412 von 2.876 \u{b7} etwa 6 min"
    );
    assert_eq!(rows[2].label, "Hermes liest Mails… \u{b7} bereit");
}

#[test]
fn an_idle_hermes_says_its_word_and_leaves_no_empty_row() {
    let rows = now_rows(Some(idle()));
    assert_eq!(rows.len(), 2);
    assert_eq!(
        rows[0].label,
        Language::German.text(Msg::ActivityPageWatchedNone)
    );
    assert_eq!(rows[1].label, "Hermes bereit");
}

#[test]
fn the_watched_line_names_the_watched_folders_and_neither_paused_nor_single_ones() {
    let setting = |name: &str, watch: bool, paused: Option<PauseReason>| SourceSetting {
        source: SortSource {
            path: Path::new("/home").join(name),
            include: String::new(),
            exclude: String::new(),
            targets: Vec::new(),
            watch,
            transfer: LocationTransfer::default(),
            no_text: OnNoText::default(),
            several: OnSeveralTargets::default(),
            own_volume: None,
        },
        paused,
    };
    let filing = Filing {
        sources: vec![
            setting("Downloads", true, None),
            setting("Once", false, None),
            setting(
                "Paused",
                true,
                Some(PauseReason::UnusablePath("x".to_owned())),
            ),
            setting("Documents", true, None),
        ],
        ..Filing::default()
    };
    let rows = board_with(&ActivityPage::new(), Some(idle()), &filing)
        .groups
        .remove(0)
        .rows;
    assert_eq!(rows[0].label, "Überwacht: Downloads, Documents");
}

#[test]
fn files_that_wait_are_a_line_under_waits_for_you_with_a_link_to_their_questions() {
    let board = board_of(
        &ActivityPage::new(),
        Some(HermesStatus {
            waiting: 2,
            ..idle()
        }),
    );
    let waiting = &board.groups[1];
    assert!(waiting
        .title
        .contains(Language::German.text(Msg::ActivityPageWaitingPinned)));
    assert!(waiting.rows[0]
        .key
        .as_ref()
        .is_some_and(|key| *key == RowKey::Buttons(vec![send(ActivityMessage::OpenWaiting)])));
    assert_eq!(
        board.lines.last().map(|line| &line.stop.key),
        Some(&Line::Files)
    );
}

#[test]
fn a_hermes_that_is_off_says_so_in_the_label() {
    let rows = now_rows(None);
    assert_eq!(rows[0].label, Language::German.text(Msg::ActivityPageOff));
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
        stayed_why: Vec::new(),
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

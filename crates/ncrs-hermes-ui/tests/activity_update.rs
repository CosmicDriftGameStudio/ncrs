//! What the activity page does with its messages: "Alles zeigen", the way back to "mit OK",
//! and which rules may be asked about running by themselves.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    clippy::indexing_slicing,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

use std::collections::BTreeSet;
use std::path::Path;

use ncrs_config::config::Filing;
use ncrs_config::file_list_tags::FileListTags;
use ncrs_config::palette::Palette;
use ncrs_filing::filing::{ActivityRuleStage, ActivityUndo, AskedRule, UndoneFiling};
use ncrs_hermes_ui::activity_page::ActivityPage;
use ncrs_hermes_ui::message::{ActivityMessage, RulesMessage};
use ncrs_hermes_ui::ui::activity::groups;
use ncrs_hermes_ui::{update_activity, Action, Bin, Ctx, Hermes, Message};
use ncrs_i18n::Language;
use ncrs_index::{
    Condition, ConditionKind, Index, Kinds, RuleConditions, RuleId, RuleMail, RuleSpec, RuleStage,
};
use ncrs_ui_kit::setting_rows::RowKey;

fn rule_id() -> RuleId {
    let dir = tempfile::TempDir::new().unwrap();
    let mut index = Index::create_plain(&dir.path().join("index.db")).unwrap();
    let spec = RuleSpec {
        name: Some("probe".to_owned()),
        conditions: RuleConditions::all_of(vec![Condition::new(ConditionKind::Word, "probe")]),
        extract_number: None,
        extract_date: None,
        extract_amount: None,
        kind: None,
        tags: BTreeSet::new(),
        filing_pattern: "{year}/{sender}".to_owned(),
        confirmed: true,
        enabled: true,
    };
    index.create_rule(&spec).unwrap()
}

fn with_ctx<R>(step: impl FnOnce(&Ctx<'_>) -> R) -> R {
    let kinds = Kinds::default();
    let tags = FileListTags::default();
    let nowhere = Path::new("/nowhere");
    let panel = |side| ncrs_hermes_ui::ctx::PanelFacts {
        side,
        directory: nowhere,
        request_id: 0,
        readable: true,
        visible: Vec::new(),
    };
    let ctx = Ctx {
        lang: Language::German,
        kinds: &kinds,
        file_list_tags: &tags,
        start_over_dialog_open: false,
        hermes_is_restarting: false,
        search_open: false,
        jobs_busy: false,
        watching_allowed: true,
        trash: Bin(ncrs_fs::system_trash(None)),
        filing_tab_source: None,
        config_path: None,
        mail_accounts: &[],
        mail_server: None,
        home: nowhere,
        filing_status_shortcut: None,
        active_panel_path: nowhere,
        other_panel_path: nowhere,
        now: std::time::SystemTime::now(),
        panels: [
            panel(ncrs_core::PanelSide::Left),
            panel(ncrs_core::PanelSide::Right),
        ],
        cursor_row: None,
        overlay_open: false,
        action_sources: Vec::new(),
        mail_folders: Vec::new(),
    };
    step(&ctx)
}

fn hermes_with(page: ActivityPage) -> Hermes {
    Hermes {
        activity: Some(page),
        ..Hermes::default()
    }
}

#[test]
fn all_runs_shows_the_whole_journal_and_stops_offering_it() {
    let mut hermes = hermes_with(ActivityPage::new());
    let before = hermes.activity.as_ref().unwrap().limit();
    drop(with_ctx(|ctx| {
        update_activity(&mut hermes, ActivityMessage::ShowAll, ctx)
    }));
    let page = hermes.activity.as_ref().unwrap();
    assert!(page.limit() > before);
    assert!(!page.has_older_runs());
}

#[test]
fn a_rule_goes_back_to_ok_only_with_an_index_and_says_so_when_it_is_closed() {
    let mut hermes = hermes_with(ActivityPage::new());
    let (_, actions) = with_ctx(|ctx| {
        update_activity(&mut hermes, ActivityMessage::SetRuleWithOk(rule_id()), ctx)
    });
    assert!(actions
        .iter()
        .any(|action| matches!(action, Action::ShowError(_))));
}

#[test]
fn a_rule_that_went_back_to_ok_tells_the_app_the_rules_changed() {
    let mut hermes = hermes_with(ActivityPage::new());
    let (_, actions) =
        with_ctx(|ctx| update_activity(&mut hermes, ActivityMessage::RuleStageSet(Ok(())), ctx));
    assert!(actions
        .iter()
        .any(|action| matches!(action, Action::RulesChanged)));
}

fn page_asking_about(rule: RuleId) -> Hermes {
    let mut page = ActivityPage::new();
    page.undone(&ActivityUndo {
        undone: 1,
        left: 0,
        mails_moved_back: 1,
        mails_left: Vec::new(),
        stayed: Vec::new(),
        undone_mails: Vec::new(),
        ask_rules: vec![AskedRule {
            rule,
            name: "Telekom".to_owned(),
            filed: Some(UndoneFiling {
                at: 1_764_000_000,
                subject: "Auftragsbestätigung".to_owned(),
                file: None,
                kind: None,
            }),
        }],
    });
    hermes_with(page)
}

#[test]
fn the_question_about_a_rule_goes_back_to_ok_and_is_closed_by_the_answer() {
    let rule = rule_id();
    let mut hermes = page_asking_about(rule);
    let (_, actions) =
        with_ctx(|ctx| update_activity(&mut hermes, ActivityMessage::ReturnRuleToOk, ctx));
    assert!(hermes.activity.as_ref().unwrap().question().is_none());
    assert!(actions
        .iter()
        .any(|action| matches!(action, Action::ShowError(_))));
}

#[test]
fn changing_the_rule_opens_its_form_and_leaving_it_only_closes_the_question() {
    let rule = rule_id();
    let mut hermes = page_asking_about(rule);
    let (_, actions) =
        with_ctx(|ctx| update_activity(&mut hermes, ActivityMessage::ChangeRule, ctx));
    assert_eq!(hermes.rule_to_edit, Some(rule));
    assert!(actions
        .iter()
        .any(|action| matches!(action, Action::ShowPage(_))));

    let mut leaving = page_asking_about(rule);
    let (_, leave_actions) =
        with_ctx(|ctx| update_activity(&mut leaving, ActivityMessage::LeaveRule, ctx));
    assert!(leaving.activity.as_ref().unwrap().question().is_none());
    assert!(leave_actions.is_empty());
}

fn stage_of(rule: RuleId, account: &str) -> ActivityRuleStage {
    ActivityRuleStage {
        rule,
        name: "Telekom".to_owned(),
        mail: RuleMail {
            move_to_folder: None,
            stage: RuleStage::WithOk,
            unchanged_oks: 3,
        },
        account: Some(account.to_owned()),
        filed_mails: 5,
        taken_back: 0,
        automatic_since: None,
        spec: ncrs_index::RuleSpec::default(),
    }
}

fn asks_for_automatic(page: &ActivityPage) -> bool {
    groups(
        page,
        None,
        None,
        &Filing::default(),
        Path::new("/home"),
        Language::German,
        &Palette::default(),
    )
    .iter()
    .flat_map(|group| group.rows.iter())
    .filter_map(|row| row.key.as_ref())
    .any(|key| match key {
        RowKey::Buttons(messages) => messages
            .iter()
            .any(|message| matches!(message, Message::Rules(RulesMessage::AskAutomatic { .. }))),
        _ => false,
    })
}

#[test]
fn a_rule_of_an_account_with_a_rejected_password_cannot_go_automatic() {
    let accounts = vec![("f".to_owned(), "Firma".to_owned())];
    let page = |trouble: Vec<String>| {
        let mut page = ActivityPage::new().with_accounts(accounts.clone());
        page.set_stages(vec![stage_of(rule_id(), "f")]);
        page.set_mailbox_trouble(trouble);
        page.switch_view(ncrs_hermes_ui::activity_page::ActivityView::Rules);
        page
    };
    assert!(asks_for_automatic(&page(Vec::new())));
    assert!(!asks_for_automatic(&page(vec![
        "Firma: Passwort abgelehnt".to_owned()
    ])));
}

#[test]
fn enter_on_the_question_before_an_undo_cancels_it_and_never_undoes() {
    use ncrs_index::BatchId;
    let mut page = ActivityPage::new();
    page.loaded(vec![ncrs_filing::filing::ActivityBatch {
        kind: ncrs_index::BatchKind::Hermes,
        run: BatchId::from_number(1),
        at: 0,
        undone: false,
        undone_at: None,
        moves: Vec::new(),
        stayed: Vec::new(),
        stayed_why: Vec::new(),
        name: None,
        mail: None,
    }]);
    page.ask_undo(BatchId::from_number(1));
    let mut hermes = hermes_with(page);
    drop(with_ctx(|ctx| {
        update_activity(&mut hermes, ActivityMessage::Enter, ctx)
    }));
    let after = hermes.activity.as_ref().unwrap();
    assert!(after.asked_batch().is_none());
    assert!(!after.is_undoing());
}

#[test]
fn editing_a_rule_from_its_detail_opens_its_form() {
    let rule = rule_id();
    let mut hermes = hermes_with(ActivityPage::new());
    let (_, actions) =
        with_ctx(|ctx| update_activity(&mut hermes, ActivityMessage::EditRule(rule), ctx));
    assert_eq!(hermes.rule_to_edit, Some(rule));
    assert!(actions.iter().any(|action| matches!(
        action,
        Action::ShowPage(ncrs_hermes_ui::message::HermesPage::Sorting)
    )));
}

#[test]
fn a_run_that_was_taken_back_is_told_to_the_app() {
    use ncrs_index::BatchId;
    let run = BatchId::from_number(1);
    let mut page = ActivityPage::new();
    page.loaded(vec![ncrs_filing::filing::ActivityBatch {
        kind: ncrs_index::BatchKind::Hermes,
        run,
        at: 0,
        undone: false,
        undone_at: None,
        moves: Vec::new(),
        stayed: Vec::new(),
        stayed_why: Vec::new(),
        name: None,
        mail: None,
    }]);
    page.ask_undo(run);
    page.begin_undo();
    let mut hermes = hermes_with(page);
    let generation = hermes.activity_generation;
    let (_, actions) = with_ctx(|ctx| {
        update_activity(
            &mut hermes,
            ActivityMessage::Undone {
                generation,
                result: Ok(ActivityUndo {
                    undone: 1,
                    left: 0,
                    mails_moved_back: 0,
                    mails_left: Vec::new(),
                    stayed: Vec::new(),
                    undone_mails: Vec::new(),
                    ask_rules: Vec::new(),
                }),
            },
            ctx,
        )
    });
    assert!(actions
        .iter()
        .any(|action| matches!(action, Action::RunUndone(done) if *done == run)));
}

#[test]
fn closing_the_pages_drops_the_question_that_waited_for_the_runs() {
    let mut hermes = hermes_with(ActivityPage::new());
    hermes.undo_to_ask = Some(ncrs_index::BatchId::from_number(1));
    hermes.close_pages();
    assert_eq!(hermes.undo_to_ask, None);
}

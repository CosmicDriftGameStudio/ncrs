//! The Activity page as the board shows it, once for each question that opens on it.

use crate::app::tests::support::acceptance_a::{all_inboxes_board, at, THREE_ACCOUNTS};
use crate::app::tests::support::acceptance_b::{board_clock, local_time};
use crate::app::tests::support::acceptance_b_activity::{board_activity, rule_ids};
use crate::app::tests::support::shots::{mail_board_app, matches_snapshot};
use crate::app::*;
use ncrs_filing::filing::{ActivityUndo, AskedRule, UndoneFiling, UndoneMail};
use ncrs_hermes_ui::automatic_ask::AutomaticAsk;
use ncrs_hermes_ui::ui::activity::Entry;
use ncrs_index::{BatchId, DocumentId};

/// The page with Hermes at rest, two files waiting and one that failed.
fn activity_app(step: impl FnOnce(&mut ncrs_hermes_ui::activity_page::ActivityPage)) -> App {
    let mut app = mail_board_app();
    app.wall_clock = board_clock();
    app.mail_accounts = crate::config::from_text(THREE_ACCOUNTS)
        .unwrap()
        .mail_accounts;
    app.mail_source = Some(Arc::new(all_inboxes_board()));
    app.mail = Some(ncrs_mail_view::State::new(
        ncrs_mail_view::Scope::AllInboxes,
        ncrs_mail_view::Mode::List,
    ));
    app.mail_side = PanelSide::Left;
    app.panels.active = PanelSide::Left;
    app.publish_key_state();
    let source = app.mail_source.clone().unwrap();
    drop(app.update_mail(ncrs_mail_view::run_job(
        source.as_ref(),
        ncrs_mail_view::Job::Boxes,
    )));
    let list = ncrs_mail_view::list_job(app.mail.as_ref().unwrap());
    drop(app.update_mail(ncrs_mail_view::run_job(source.as_ref(), list)));
    app.mail.as_mut().unwrap().synced_at = Some(at(0, 14, 19));
    app.apply_window_size(iced::Size::new(1740.0, 1130.0));
    app.home = PathBuf::from("/Users/marc");
    app.panels.right.path = app.home.join("files");
    drop(app.update(Message::FilingStatus(FilingStatusMessage::Open)));
    let mut page = board_activity();
    page.set_mail_synced_at(Some(local_time(11, 27, 14, 19)));
    page.ask_rule(ncrs_hermes_ui::activity_page::RuleQuestion {
        rule: rule_ids(11)[1],
        name: "Telekom".to_owned(),
        filed: Some(UndoneFiling {
            at: local_time(11, 25, 16, 40)
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |since| i64::try_from(since.as_secs()).unwrap_or(0)),
            subject: "Auftragsbestätigung".to_owned(),
            file: None,
            kind: Some("Rechnung".to_owned()),
        }),
    });
    step(&mut page);
    app.hermes.activity = Some(page);
    let rules = rule_ids(11);
    if let Some(shown_page) = app.hermes.activity.as_mut() {
        shown_page.set_mail_planned(6);
        shown_page.set_rule_planned([3, 4, 5, 6, 7, 8].map(|at| (rules[at], 1)).to_vec());
        shown_page.set_rule_conflicts(vec![(rules[9], rules[10]), (rules[10], rules[9])]);
    }
    let mut snapshot = ncrs_pipeline::Snapshot::off();
    snapshot.state = ncrs_pipeline::RunnerState::Idle;
    snapshot.steps = vec![ncrs_pipeline::StepSnapshot {
        name: "read",
        waiting: 0,
        done: 0,
        failed: 1,
        unchanged: 0,
    }];
    let now = app.wall_clock.now();
    app.hermes.filing_status.set_snapshot(snapshot, now);
    app.hermes.filing_status.questions_arrived(Ok(vec![
        ncrs_hermes_ui::filing_status::SourceQuestions {
            source: PathBuf::from("/Users/marc/Downloads"),
            count: 2,
        },
    ]));
    app
}

fn no_undo(rules: Vec<AskedRule>, stayed: Vec<PathBuf>) -> ActivityUndo {
    ActivityUndo {
        undone: 4,
        left: stayed.len(),
        mails_moved_back: 4,
        mails_left: Vec::new(),
        stayed,
        undone_mails: Vec::new(),
        ask_rules: rules,
    }
}

#[tokio::test]
async fn activity_the_question_before_a_run_is_taken_back() {
    let app = activity_app(|page| page.ask_undo(BatchId::from_number(6)));
    let on_row = cursor_on(app, &Entry::Run(BatchId::from_number(6)));
    matches_snapshot(&on_row, "acceptance_b_activity_undo_run_de");
}

#[tokio::test]
async fn activity_the_question_before_one_mail_is_taken_back() {
    // run 4 is already open in `activity_app`; toggling it again would fold it
    let app = activity_app(|page| {
        page.ask_undo_mail(BatchId::from_number(4), DocumentId::from_number(4));
    });
    let on_row = cursor_on(app, &Entry::Run(BatchId::from_number(4)));
    matches_snapshot(&on_row, "acceptance_b_activity_undo_mail_de");
}

#[tokio::test]
async fn activity_the_result_of_an_undo_with_a_file_that_stayed() {
    let app = activity_app(|page| {
        page.ask_undo(BatchId::from_number(6));
        page.begin_undo();
        page.undone(&no_undo(
            Vec::new(),
            vec![PathBuf::from(
                "/Users/marc/Documents/Versicherung/2026-11-24 Allianz Versicherungsschein.pdf",
            )],
        ));
    });
    let on_row = cursor_on(app, &Entry::Run(BatchId::from_number(6)));
    matches_snapshot(&on_row, "acceptance_b_activity_undo_result_de");
}

#[tokio::test]
async fn activity_the_question_about_the_rule_of_an_undone_run() {
    let telekom = rule_ids(11)[1];
    let app = activity_app(|page| {
        page.take_question();
        let filed_at = local_time(11, 25, 18, 40)
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| i64::try_from(since.as_secs()).unwrap_or(0));
        let telekom_asked = AskedRule {
            rule: telekom,
            name: "Telekom".to_owned(),
            filed: Some(UndoneFiling {
                at: filed_at,
                subject: "Auftragsbestätigung".to_owned(),
                file: Some(PathBuf::from(
                    "/Users/marc/Documents/Rechnungen/2026/2026-11-25 Telekom Auftragsbestätigung.pdf",
                )),
                kind: Some("Rechnung".to_owned()),
            }),
        };
        let mut undo = no_undo(vec![telekom_asked], Vec::new());
        undo.undone = 1;
        undo.mails_moved_back = 1;
        undo.undone_mails = vec![UndoneMail {
            sender: "Telekom".to_owned(),
            subject: "Auftragsbestätigung MagentaZuhause".to_owned(),
        }];
        page.undone(&undo);
    });
    let on_row = cursor_on(app, &Entry::RuleQuestion);
    matches_snapshot(&on_row, "acceptance_b_activity_rule_question_de");
}

#[tokio::test]
async fn activity_the_question_whether_a_rule_may_run_by_itself() {
    let sparkasse = rule_ids(11)[2];
    let mut app = activity_app(|page| {
        page.switch_view(ncrs_hermes_ui::activity_page::ActivityView::Rules);
        let mut stages = page.stages().to_vec();
        stages[2].mail.stage = ncrs_index::RuleStage::WithOk;
        stages[2].automatic_since = None;
        page.set_stages(stages);
        let mut batches = page.batches().to_vec();
        for mail in batches.iter_mut().filter_map(|batch| batch.mail.as_mut()) {
            if mail.rules.iter().any(|(_, name)| name == "Sparkasse") {
                mail.automatic = false;
                mail.is_plan = true;
            }
        }
        page.loaded(batches);
    });
    app.hermes.automatic.push(AutomaticAsk {
        rule: sparkasse,
        oks: 3,
    });
    let on_row = cursor_on(app, &Entry::Rule(sparkasse));
    matches_snapshot(&on_row, "acceptance_b_activity_automatic_de");
}

#[tokio::test]
async fn activity_the_question_whether_a_rule_may_run_by_itself_too_early() {
    let bahn = rule_ids(11)[7];
    let mut app =
        activity_app(|page| page.switch_view(ncrs_hermes_ui::activity_page::ActivityView::Rules));
    app.hermes
        .automatic
        .push(AutomaticAsk { rule: bahn, oks: 1 });
    let on_row = cursor_on(app, &Entry::Rule(bahn));
    matches_snapshot(&on_row, "acceptance_b_activity_automatic_early_de");
}

#[tokio::test]
async fn activity_the_journal_and_the_rules() {
    let app = activity_app(|_| {});
    let on_row = cursor_on(app, &Entry::Run(BatchId::from_number(6)));
    matches_snapshot(&on_row, "acceptance_b_activity_de");
}

#[tokio::test]
async fn activity_the_rules_view() {
    let app = activity_app(|page| {
        page.switch_view(ncrs_hermes_ui::activity_page::ActivityView::Rules);
    });
    let on_row = cursor_on(app, &Entry::Rule(rule_ids(11)[1]));
    matches_snapshot(&on_row, "acceptance_b_activity_rules_de");
}

/// The cursor of the settings page on the row of `entry`; its detail is what the picture shows.
fn cursor_on(mut app: App, entry: &ncrs_hermes_ui::ui::activity::Entry) -> App {
    let row = {
        let ctx = app.hermes_view_ctx();
        ncrs_hermes_ui::activity_entry_row(&app.hermes, entry, &ctx)
            .unwrap_or_else(|| panic!("the list has no row for {entry:?}"))
    };
    let page = app
        .settings
        .page
        .as_mut()
        .expect("the settings page is open");
    page.focus = ncrs_settings::focus::Focus {
        area: ncrs_settings::focus::Area::Rows,
        row,
        ..ncrs_settings::focus::Focus::default()
    };
    app
}

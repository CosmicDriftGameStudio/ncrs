//! The lists of the Hermes pages with the keyboard alone: the cursor keeps its row while rows come
//! and go, marks, menus, the filter, and every question.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    clippy::indexing_slicing,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod support;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime};

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::Size;
use ncrs_config::config::{Filing, MailSourceSetting, SourceSetting, TargetSetting};
use ncrs_config::file_list_tags::TagGroup;
use ncrs_filing::filing::{ActivityBatch, ActivityMail, MailRun};
use ncrs_filing::rules_work::{ListedRule, RulesLoad};
use ncrs_filing::tags_work::{TagsFailure, TagsLoaded};
use ncrs_hermes_ui::activity_page::{ActivityPage, ActivityView, FileFacts, PutBackAsk};
use ncrs_hermes_ui::automatic_ask::AutomaticAsk;
use ncrs_hermes_ui::keys::{list_key, question_key};
use ncrs_hermes_ui::question::{asking, focus, Asking};
use ncrs_hermes_ui::read_errors::ReadErrorGroup;
use ncrs_hermes_ui::rules_page::RulesPage;
use ncrs_hermes_ui::saved_queries::SavedQueries;
use ncrs_hermes_ui::sorting_page::SortingPage;
use ncrs_hermes_ui::tags_page::TagsPage;
use ncrs_hermes_ui::target_dialog::{
    SourceRemoval, TargetConfirmation, TargetQuestion, TargetRemoval,
};
use ncrs_hermes_ui::update::update;
use ncrs_hermes_ui::view::board;
use ncrs_hermes_ui::{
    list_keys, question_is_open, status_keys, Action, ActivityMessage, ConfirmAgain,
    ConfirmAgainKind, Ctx, Hermes, Line, ListMessage, Message, RulesMessage, TagsMessage,
};
use ncrs_i18n::{Language, Msg};
use ncrs_index::{
    BatchId, BatchKind, DocumentFields, DocumentId, KindLanguage, Kinds, QueryHit, QuerySpec, Rule,
    RuleConditions, RuleId, RuleOrigin, RuleSpec, SavedQuery, SavedQueryId, TagTally, TargetId,
};
use ncrs_intake::{
    LocationTransfer, MailSortSource, OnNoText, OnSeveralTargets, SortSource, SortTarget,
};
use ncrs_pipeline::{ErrorEntry, Snapshot, Task, NO_TEXT};
use ncrs_ui_kit::confirm::ConfirmFocus;
use ncrs_ui_kit::page::keys::KeyMode;
use ncrs_ui_kit::page::list_page::PageMessage;
use ncrs_ui_kit::page::test_support::Rig;
use tokio::runtime::Runtime;

type Page = Rig<Hermes, (), Message, Action>;

const DAY: i64 = 86_400;
const NOW: i64 = 1_790_000_000;

fn with_ctx<R>(step: impl FnOnce(&Ctx<'_>) -> R) -> R {
    support::with_ctx(Language::English, step)
}

/// Some answers start work on a thread at once, which needs a runtime around it.
fn runtime() -> &'static Runtime {
    static RUNTIME: OnceLock<Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| Runtime::new().unwrap())
}

fn key_message(hermes: &Hermes, key: &Key, held: Modifiers) -> Option<Message> {
    if question_is_open(hermes) {
        return question_key(key, held);
    }
    let menu_pressed = *key == Key::Named(Named::ContextMenu);
    list_key(list_keys(hermes)?, key, held, menu_pressed)
}

/// The page after it has read its rows.
fn opened(hermes: Hermes) -> Page {
    let mut page = Rig {
        state: hermes,
        ctx: (),
        key: |hermes, (), key, held| key_message(hermes, key, held),
        update: |hermes, message, ()| {
            let _guard = runtime().enter();
            with_ctx(|ctx| update(hermes, message, ctx).unwrap().1)
        },
        answers: |_| None,
    };
    drop(rows_changed(&mut page));
    page
}

/// Any message has the page look at its rows again.
fn rows_changed(page: &mut Page) -> Vec<Action> {
    let sized = PageMessage::Sized(Size::new(900.0, 180.0));
    page.send(Message::List(ListMessage::Page(sized)))
}

fn shown(page: &Page) -> Vec<Line> {
    with_ctx(|ctx| {
        let lines = board(&page.state, &ctx.view).unwrap().lines;
        lines.into_iter().map(|line| line.stop.key).collect()
    })
}

fn mode(page: &Page) -> KeyMode {
    list_keys(&page.state).unwrap().mode
}

fn marked(page: &Page) -> Vec<Line> {
    with_ctx(|ctx| {
        let stops = board(&page.state, &ctx.view).unwrap().stops();
        page.state.list.list().ticked(&stops).cloned().collect()
    })
}

/// Whether a yes did its work. Without an index that is the message that there is none.
fn acted(page: &Page, actions: &[Action]) -> bool {
    let hermes = &page.state;
    let reports = hermes.saved_queries.as_ref();
    !actions.is_empty()
        || hermes
            .tags
            .as_ref()
            .is_some_and(|tags| tags.problem().is_some())
        || hermes
            .rules
            .as_ref()
            .is_some_and(|rules| rules.problem().is_some())
        || reports.is_some_and(|open| open.busy || open.shown.problem.is_some())
}

fn read_again(actions: &[Action]) -> Vec<&Path> {
    match actions {
        [Action::ReadPathsAgain(files)] => files.iter().map(PathBuf::as_path).collect(),
        other => panic!("nothing is read again: {other:?}"),
    }
}

fn paths(names: &[&'static str]) -> Vec<&'static Path> {
    names.iter().map(|name| Path::new(*name)).collect()
}

fn file(name: &str) -> Line {
    Line::ErrorFile(PathBuf::from(name))
}

/// The newest error is the first row of its group.
fn set_errors(hermes: &mut Hermes, newest_first: &[(&str, &str)]) {
    let mut snapshot = Snapshot::off();
    snapshot.errors = newest_first
        .iter()
        .rev()
        .zip(1..)
        .map(|((name, message), at)| ErrorEntry {
            file: PathBuf::from(*name),
            task: Task::Scan,
            message: (*message).to_owned(),
            at: SystemTime::UNIX_EPOCH + Duration::from_secs(at),
            sequence: 1,
        })
        .collect();
    let status = &mut hermes.filing_status;
    status.set_snapshot(snapshot, SystemTime::UNIX_EPOCH);
}

const FULL: &str = "disk full";

fn read_errors(newest_first: &[(&str, &str)]) -> Page {
    let mut hermes = Hermes::default();
    hermes.filing_status.open_page();
    set_errors(&mut hermes, newest_first);
    opened(hermes)
}

fn three_errors() -> Page {
    read_errors(&[("/a.pdf", FULL), ("/b.pdf", FULL), ("/c.pdf", FULL)])
}

fn tags_loaded(own: &[&str]) -> TagsLoaded {
    let counted = |names: &[&str]| names.iter().map(|name| ((*name).to_owned(), 3)).collect();
    TagsLoaded {
        tally: TagTally {
            own: counted(own),
            kind: counted(&["invoice", "contract"]),
            sender: counted(&["telekom", "stadtwerke", "bank", "versicherung"]),
            ..TagTally::default()
        },
        ..TagsLoaded::default()
    }
}

fn tags() -> Page {
    let mut tags = TagsPage::new(Kinds::built_in(KindLanguage::English));
    tags.loaded(tags_loaded(&["steuer", "offen", "privat"]));
    opened(Hermes {
        tags: Some(tags),
        ..Hermes::default()
    })
}

fn tag(name: &str) -> Line {
    Line::Tag(TagGroup::Own, name.to_owned())
}

fn reports() -> Page {
    let mut reports = SavedQueries::new(2026);
    let rows = [(1, "Company A 2024"), (2, "Taxes 2023")];
    let rows = rows.map(|(number, name)| SavedQuery {
        id: SavedQueryId::from_number(number),
        name: name.to_owned(),
        spec: QuerySpec::default(),
    });
    reports.loaded(rows.into());
    reports.select(0);
    let (serial, _) = reports.begin_run().unwrap();
    let hit = QueryHit {
        path: PathBuf::from("archive/a.pdf"),
        fields: DocumentFields::default(),
        missing: false,
        stamp: None,
        missing_since: None,
        from_mail: None,
    };
    reports.ran(serial, vec![hit]);
    opened(Hermes {
        saved_queries: Some(reports),
        ..Hermes::default()
    })
}

fn documents() -> SortTarget {
    SortTarget {
        id: TargetId::new("documents").unwrap(),
        name: "Documents".to_owned(),
        path: PathBuf::from("/home/anna/Documents"),
        own_volume: Some(false),
    }
}

/// Rules with these numbers, in this order.
fn rules_in_order(numbers: &[i64]) -> RulesLoad {
    let listed = numbers.iter().zip(0..).map(|(number, at)| ListedRule {
        rule: Rule {
            id: RuleId::from_number(*number),
            position: at + 1,
            origin: RuleOrigin::Hand,
            target: documents().id,
            spec: RuleSpec {
                name: Some(format!("Rule {number}")),
                conditions: RuleConditions::all_of(Vec::new()),
                filing_pattern: "{year}/{sender}.pdf".to_owned(),
                confirmed: true,
                enabled: true,
                ..RuleSpec::default()
            },
        },
        global_index: usize::try_from(at).unwrap(),
        hits: 3,
    });
    RulesLoad {
        rules: listed.collect(),
    }
}

fn rule(number: i64) -> Line {
    Line::Rule(RuleId::from_number(number))
}

fn sorting() -> Page {
    let mut rules = RulesPage::new();
    rules.loaded(rules_in_order(&[1, 2, 3]));
    let source = SortSource {
        path: PathBuf::from("/home/anna/Downloads"),
        include: "*.pdf".to_owned(),
        exclude: String::new(),
        targets: vec![documents().id],
        watch: true,
        transfer: LocationTransfer::Move,
        no_text: OnNoText::Ask,
        several: OnSeveralTargets::Ask,
        own_volume: Some(false),
    };
    opened(Hermes {
        sorting: Some(SortingPage::default()),
        rules: Some(rules),
        filing_config: Filing {
            enabled: true,
            targets: vec![TargetSetting {
                target: documents(),
                paused: None,
            }],
            sources: vec![SourceSetting {
                source,
                paused: None,
            }],
            mail_sources: vec![MailSourceSetting {
                source: MailSortSource {
                    account: "anna".to_owned(),
                    folder: "INBOX".to_owned(),
                    include: "*.pdf".to_owned(),
                    exclude: String::new(),
                    targets: vec![documents().id],
                    watch: true,
                },
                paused: None,
            }],
            ..Filing::default()
        },
        ..Hermes::default()
    })
}

/// One run a day, the newest first; the days of the first three are open.
fn runs() -> Vec<ActivityBatch> {
    let run = |number: i64| {
        let to = |at: usize| PathBuf::from(format!("/home/anna/Documents/{number}-{at}.pdf"));
        let from = |at: usize| PathBuf::from(format!("/home/anna/Scans/{number}-{at}.pdf"));
        ActivityBatch {
            kind: BatchKind::Hermes,
            run: BatchId::from_number(number),
            at: NOW - (5 - number) * DAY,
            undone: false,
            undone_at: None,
            moves: (0..3).map(|at| (from(at), to(at))).collect(),
            stayed: Vec::new(),
            stayed_why: Vec::new(),
            name: None,
            mail: None,
        }
    };
    (1..=5).rev().map(run).collect()
}

fn runs_with_mail() -> Vec<ActivityBatch> {
    let mut runs = runs();
    runs[0].mail = Some(MailRun {
        automatic: false,
        mails: vec![ActivityMail {
            mail: DocumentId::from_number(1),
            sender: "Telekom".to_owned(),
            subject: "Invoice".to_owned(),
            account: "anna".to_owned(),
            files: vec![PathBuf::from("/home/anna/Documents/invoice.pdf")],
            moved: None,
            is_undone: false,
        }],
        is_plan: true,
        rules: Vec::new(),
    });
    runs
}

fn journal() -> ActivityPage {
    ActivityPage::new()
        .in_utc()
        .with_now(SystemTime::UNIX_EPOCH + Duration::from_secs(NOW.unsigned_abs()))
}

fn activity() -> Page {
    let mut journal = journal();
    journal.loaded(runs());
    opened(Hermes {
        activity: Some(journal),
        ..Hermes::default()
    })
}

fn run(number: i64) -> Line {
    Line::Run(BatchId::from_number(number))
}

/// Every page with a row that has a menu.
fn pages() -> [(Page, Line); 5] {
    [
        (three_errors(), file("/b.pdf")),
        (tags(), tag("offen")),
        (reports(), Line::Report(SavedQueryId::from_number(1))),
        (sorting(), rule(2)),
        (activity(), run(4)),
    ]
}

#[test]
fn the_cursor_stays_on_its_file_while_others_come_and_go() {
    let mut page = three_errors();
    drop(page.press("down down"));
    assert_eq!(page.state.line(), Some(&file("/c.pdf")));

    set_errors(
        &mut page.state,
        &[("/new.pdf", FULL), ("/b.pdf", FULL), ("/c.pdf", FULL)],
    );
    drop(rows_changed(&mut page));

    assert_eq!(read_again(&page.press("r")), paths(&["/c.pdf"]));
    let copied = page.press("cmd+c");
    assert!(
        matches!(copied.as_slice(), [Action::CopyText(text)] if text.starts_with("/c.pdf")),
        "{copied:?}"
    );
}

#[test]
fn a_file_that_goes_leaves_the_cursor_on_the_next_one() {
    let mut page = three_errors();
    drop(page.press("down"));
    set_errors(&mut page.state, &[("/a.pdf", FULL), ("/c.pdf", FULL)]);
    drop(rows_changed(&mut page));
    assert_eq!(page.state.line(), Some(&file("/c.pdf")));
}

#[test]
fn a_new_group_on_top_leaves_the_open_one_open() {
    let mut page = three_errors();
    drop(page.press("down"));
    set_errors(
        &mut page.state,
        &[("/scan.pdf", NO_TEXT), ("/a.pdf", FULL), ("/b.pdf", FULL)],
    );
    drop(rows_changed(&mut page));
    let lines = shown(&page);
    assert!(lines.contains(&Line::ErrorGroup(ReadErrorGroup::NoText)));
    assert!(lines.contains(&file("/a.pdf")));
    assert!(!lines.contains(&file("/scan.pdf")));
    assert_eq!(page.state.line(), Some(&file("/b.pdf")));
}

#[test]
fn the_marked_files_are_read_again_together() {
    let mut page = three_errors();
    let actions = page.press("space shift+down r");
    assert_eq!(read_again(&actions), paths(&["/a.pdf", "/b.pdf"]));
}

#[test]
fn a_mark_goes_with_its_file() {
    let mut page = three_errors();
    drop(page.press("space shift+down"));
    set_errors(&mut page.state, &[("/b.pdf", FULL), ("/c.pdf", FULL)]);
    drop(rows_changed(&mut page));
    assert_eq!(read_again(&page.press("r")), paths(&["/b.pdf"]));

    set_errors(
        &mut page.state,
        &[("/a.pdf", FULL), ("/b.pdf", FULL), ("/c.pdf", FULL)],
    );
    drop(rows_changed(&mut page));
    assert_eq!(marked(&page), [file("/b.pdf")]);
}

#[test]
fn marking_all_marks_exactly_the_files_shown() {
    let mut page = read_errors(&[("/scan.pdf", NO_TEXT), ("/a.pdf", FULL), ("/b.pdf", FULL)]);
    drop(page.press("cmd+a"));
    assert_eq!(marked(&page), [file("/scan.pdf")]);
    drop(page.press("shift+right"));
    assert!(shown(&page).contains(&file("/a.pdf")));
    assert_eq!(marked(&page), [file("/scan.pdf")]);
}

#[test]
fn space_on_a_shut_group_marks_its_files() {
    let mut page = read_errors(&[("/scan.pdf", NO_TEXT), ("/a.pdf", FULL), ("/b.pdf", FULL)]);
    page.state.go_to(Line::ErrorGroup(ReadErrorGroup::Other));
    drop(page.press("space"));
    assert!(!shown(&page).contains(&file("/a.pdf")));
    drop(page.press("right"));
    assert_eq!(marked(&page), [file("/a.pdf"), file("/b.pdf")]);
}

#[test]
fn the_long_steps_stay_inside_the_list_of_every_page() {
    for (mut page, _) in pages() {
        let lines = shown(&page);
        drop(page.press("end"));
        assert_eq!(page.state.line(), lines.last());
        drop(page.press("pagedown"));
        assert_eq!(page.state.line(), lines.last());
        drop(page.press("pageup home"));
        assert_eq!(page.state.line(), lines.first());
        drop(page.press("pageup"));
        assert_eq!(page.state.line(), lines.first());
        drop(page.press("pagedown"));
        assert!(page.state.line().is_some_and(|line| lines.contains(line)));
    }
}

#[test]
fn the_menu_opens_at_the_row_and_shuts_again_on_every_page() {
    for (mut page, line) in pages() {
        page.state.go_to(line.clone());
        for shut in ["menu", "esc"] {
            assert!(page.press("menu").is_empty());
            assert_eq!(mode(&page), KeyMode::Menu, "{line:?}");
            assert!(page.press(shut).is_empty());
            assert_eq!(mode(&page), KeyMode::List, "{line:?}");
            assert_eq!(page.state.line(), Some(&line));
        }
    }
}

#[test]
fn enter_runs_the_last_entry_of_the_menu_on_every_page() {
    for (mut page, line) in pages() {
        page.state.go_to(line.clone());
        let actions = page.press("menu end enter");
        match line {
            Line::ErrorFile(_) => assert!(matches!(actions.as_slice(), [Action::ShowError(_)])),
            Line::Tag(_, name) => assert_eq!(asking(&page.state), Some(Asking::DeleteTag(name))),
            Line::Report(_) => assert_eq!(asking(&page.state), Some(Asking::DeleteReport)),
            Line::Run(run) => assert_eq!(asking(&page.state), Some(Asking::Undo(run))),
            _ => assert!(acted(&page, &actions), "the rule is not moved"),
        }
    }
}

#[test]
fn an_entry_picked_for_a_row_that_went_does_nothing() {
    let mut page = tags();
    page.state.go_to(tag("offen"));
    drop(page.press("menu"));
    let result = Ok(tags_loaded(&["steuer", "privat"]));
    let generation = page.state.tags_generation;
    drop(page.send(Message::Tags(TagsMessage::Done { generation, result })));
    assert_eq!(mode(&page), KeyMode::List);

    let picked = PageMessage::MenuPressed(1);
    let actions = page.send(Message::List(ListMessage::Page(picked)));
    assert!(actions.is_empty(), "{actions:?}");
    assert_eq!(asking(&page.state), None);
}

fn type_filter(page: &mut Page, text: &str) {
    drop(page.press("/"));
    assert_eq!(mode(page), KeyMode::Field);
    let typed = PageMessage::Typed(text.to_owned());
    drop(page.send(Message::List(ListMessage::Page(typed))));
}

#[test]
fn the_filter_of_the_tags_hands_the_keys_back_and_is_cleared_before_the_page_is_left() {
    let mut page = tags();
    type_filter(&mut page, "o");
    drop(page.press("down enter"));
    assert_eq!(mode(&page), KeyMode::List);
    assert_eq!(page.state.list.filter(), "o");
    assert!(!acted(&page, &[]), "a tag was ticked");

    assert!(page.press("esc").is_empty());
    assert_eq!(page.state.list.filter(), "");
    let left = page.press("esc");
    assert!(matches!(left.as_slice(), [Action::LeaveList]), "{left:?}");
}

#[test]
fn a_filter_without_a_hit_says_what_was_typed() {
    let mut page = tags();
    type_filter(&mut page, "xyz");
    let notes: Vec<_> = with_ctx(|ctx| {
        let groups = board(&page.state, &ctx.view).unwrap().groups;
        let rows = groups.into_iter().flat_map(|group| group.rows);
        rows.map(|row| row.label).collect()
    });
    assert!(notes.iter().any(|note| note.contains("xyz")), "{notes:?}");
    assert!(notes.iter().all(|note| !note.contains("{filter}")));
}

#[test]
fn a_tag_in_use_puts_the_cursor_on_its_box_and_escape_closes_only_that() {
    let mut page = tags();
    let held = rules_in_order(&[7]).rules.remove(0).rule;
    page.state.go_to(tag("steuer"));
    drop(page.press("menu end enter tab"));
    page.state.tags.as_mut().unwrap().begin_delete().unwrap();
    let result = Err(TagsFailure::InUse(vec![(held.id, held.spec)]));
    let generation = page.state.tags_generation;
    drop(page.send(Message::Tags(TagsMessage::Done { generation, result })));
    let the_box = Line::TagInUse("steuer".to_owned());
    assert_eq!(page.state.line(), Some(&the_box));

    assert!(page.press("esc").is_empty());
    assert!(!shown(&page).contains(&the_box));
    let left = page.press("esc");
    assert!(matches!(left.as_slice(), [Action::LeaveList]), "{left:?}");
}

#[test]
fn enter_changes_the_rule_under_the_cursor_and_space_switches_it() {
    let mut page = sorting();
    page.state.go_to(rule(2));
    drop(page.press("enter"));
    assert_eq!(page.state.rules.as_ref().unwrap().edited_index(), Some(1));

    let mut page = sorting();
    page.state.go_to(rule(2));
    drop(page.press("space"));
    let rules = page.state.rules.as_ref().unwrap();
    assert!(rules.form().is_none());
    assert!(rules.problem().is_some(), "the rule is not switched");
}

#[test]
fn the_cursor_goes_with_a_rule_that_moves() {
    let mut page = sorting();
    page.state.go_to(rule(1));
    drop(page.press("menu end enter"));
    let result = Ok(rules_in_order(&[2, 1, 3]));
    let generation = page.state.rules_generation;
    drop(page.send(Message::Rules(RulesMessage::Loaded { generation, result })));
    assert_eq!(page.state.line(), Some(&rule(1)));
    drop(page.press("down"));
    assert_eq!(page.state.line(), Some(&rule(3)));
}

#[test]
fn left_goes_from_a_rule_to_its_target_folds_it_and_then_leaves() {
    let mut page = sorting();
    let target = Line::Target(documents().id);
    page.state.go_to(rule(2));
    assert!(page.press("left").is_empty());
    assert_eq!(page.state.line(), Some(&target));
    assert!(page.press("left").is_empty());
    assert!(!shown(&page).contains(&rule(2)));
    let left = page.press("left");
    assert!(matches!(left.as_slice(), [Action::LeaveList]), "{left:?}");
}

fn again(name: &str) -> ConfirmAgain {
    ConfirmAgain {
        paths: vec![PathBuf::from(name)],
        kind: ConfirmAgainKind::ProcessAgain,
        asked_by_button: false,
    }
}

fn removal(index: usize) -> SourceRemoval {
    SourceRemoval {
        index,
        name: "Downloads".to_owned(),
    }
}

/// Every question that is asked, on the page it is asked on. A report is copied into `folder`.
fn questions(folder: &Path) -> Vec<Page> {
    let ask = |mut page: Page, step: &dyn Fn(&mut Hermes)| {
        step(&mut page.state);
        drop(rows_changed(&mut page));
        page
    };
    let target = |asked: TargetQuestion| {
        ask(sorting(), &move |hermes| {
            hermes.target_removal = Some(asked.clone());
        })
    };
    let on_tags =
        |step: &dyn Fn(&mut TagsPage)| ask(tags(), &|hermes| step(hermes.tags.as_mut().unwrap()));
    let on_reports = |step: &dyn Fn(&mut SavedQueries)| {
        ask(reports(), &|hermes| {
            step(hermes.saved_queries.as_mut().unwrap());
        })
    };
    let automatic = AutomaticAsk {
        rule: RuleId::from_number(1),
        oks: 3,
    };
    vec![
        ask(three_errors(), &|hermes| {
            hermes.confirm_again.push_back(again("/a.pdf"));
        }),
        ask(activity(), &|hermes| {
            let journal = hermes.activity.as_mut().unwrap();
            journal.ask_undo(BatchId::from_number(4));
        }),
        ask(activity(), &|hermes| {
            let journal = hermes.activity.as_mut().unwrap();
            journal.loaded(runs_with_mail());
            journal.ask_undo_mail(BatchId::from_number(5), DocumentId::from_number(1));
        }),
        opened({
            let mut over_the_panels = Hermes::default();
            over_the_panels.automatic.push(automatic);
            over_the_panels
        }),
        on_tags(&|tags| tags.ask_delete("steuer".to_owned())),
        on_tags(&|tags| tags.ask_release("steuer".to_owned())),
        on_reports(&SavedQueries::ask_delete),
        on_reports(&|reports| reports.start_export(folder.to_path_buf())),
        ask(sorting(), &|hermes| {
            hermes.rules.as_mut().unwrap().ask_delete(0);
        }),
        target(TargetQuestion::Remove(TargetRemoval {
            id: documents().id,
            name: "Documents".to_owned(),
            rules: 3,
            busy: false,
        })),
        target(TargetQuestion::Confirm(TargetConfirmation::new(
            documents(),
            214,
        ))),
        target(TargetQuestion::RemoveSource(removal(0))),
        target(TargetQuestion::RemoveMailSource(removal(0))),
    ]
}

#[test]
fn enter_alone_takes_nothing_away_and_tab_reaches_the_other_button() {
    let folder = tempfile::TempDir::new().unwrap();
    let all = || questions(folder.path()).into_iter();
    for ((mut at_once, mut after_tab), mut escaped) in all().zip(all()).zip(all()) {
        let asked = asking(&at_once.state).unwrap();
        let is_harmless = matches!(asked, Asking::ConfirmAgain(_) | Asking::ExportReport);
        let starts_on = if is_harmless {
            ConfirmFocus::Confirm
        } else {
            ConfirmFocus::Cancel
        };
        assert_eq!(focus(&at_once.state), starts_on, "{asked:?}");

        let actions = at_once.press("enter");
        assert_eq!(acted(&at_once, &actions), is_harmless, "{asked:?}");
        assert_eq!(asking(&at_once.state), None);

        let actions = after_tab.press("tab enter");
        assert_eq!(acted(&after_tab, &actions), !is_harmless, "{asked:?}");

        let actions = escaped.press("tab esc");
        assert!(!acted(&escaped, &actions), "{asked:?}");
        assert_eq!(asking(&escaped.state), None);
    }
}

#[test]
fn the_list_behind_a_question_gets_no_key() {
    let folder = tempfile::TempDir::new().unwrap();
    for page in questions(folder.path()) {
        for key in [
            Named::ArrowDown,
            Named::End,
            Named::ContextMenu,
            Named::Backspace,
        ] {
            let sent = (page.key)(&page.state, &(), &Key::Named(key), Modifiers::empty());
            assert_eq!(sent, None);
        }
    }
}

#[test]
fn the_second_of_two_questions_starts_anew() {
    let mut page = three_errors();
    page.state.confirm_again.push_back(again("/a.pdf"));
    page.state.confirm_again.push_back(again("/b.pdf"));
    drop(page.press("tab"));
    assert_eq!(focus(&page.state), ConfirmFocus::Cancel);
    drop(page.press("enter"));
    let second = Some(Asking::ConfirmAgain(again("/b.pdf")));
    assert_eq!(asking(&page.state), second);
    assert_eq!(focus(&page.state), ConfirmFocus::Confirm);
}

#[test]
fn a_question_that_comes_by_itself_takes_the_keys_from_the_filter_and_the_menu() {
    for opens in ["/", "menu"] {
        let mut page = tags();
        page.state.go_to(tag("offen"));
        drop(page.press(opens));
        assert_ne!(page.state.list.mode(), KeyMode::List);
        page.state.confirm_again.push_back(again("/a.pdf"));
        drop(rows_changed(&mut page));
        assert_eq!(mode(&page), KeyMode::Question);
        drop(page.press("esc"));
        assert_eq!(mode(&page), KeyMode::List, "{opens}");
    }
}

/// What the status bar says about a key while the cursor stands on `line`.
fn hint(page: &mut Page, line: Line, key: &str) -> Option<Msg> {
    page.state.go_to(line);
    let hints = with_ctx(|ctx| status_keys(&page.state, &ctx.view));
    let found = hints.into_iter().find(|(cap, _)| cap == key);
    found.map(|(_, does)| does)
}

#[test]
fn the_status_bar_names_what_the_keys_do_on_the_line() {
    let group = || Line::ErrorGroup(ReadErrorGroup::Other);
    let mut errors = three_errors();
    let again = Some(Msg::ReadErrorsKeyAgain);
    assert_eq!(hint(&mut errors, file("/a.pdf"), "R"), again);
    assert_eq!(hint(&mut errors, group(), "R"), None);
    assert_eq!(hint(&mut errors, group(), "\u{21b5}"), None);
    assert_eq!(hint(&mut errors, file("/a.pdf"), "/"), None);

    let edit = Some(Msg::PageKeyEdit);
    assert_eq!(hint(&mut sorting(), rule(2), "\u{21b5}"), edit);
    let toggle = Some(Msg::SpaceKeyToggle);
    assert_eq!(hint(&mut tags(), tag("offen"), "\u{21b5}"), toggle);
}

#[test]
fn the_status_bar_names_each_step_of_escape() {
    let mut page = tags();
    let says = |page: &mut Page| hint(page, tag("offen"), "Esc");
    assert_eq!(says(&mut page), Some(Msg::SettingsKeyHandleBack));
    let result = Err(TagsFailure::Other("the index is locked".to_owned()));
    let generation = page.state.tags_generation;
    drop(page.send(Message::Tags(TagsMessage::Done { generation, result })));
    assert_eq!(says(&mut page), Some(Msg::SpaceKeyBack));
    assert!(page.press("esc").is_empty());
    assert_eq!(says(&mut page), Some(Msg::SettingsKeyHandleBack));
}

#[test]
fn tab_walks_the_views_of_the_activity_and_then_leaves() {
    let view = |page: &Page| page.state.activity.as_ref().unwrap().view();
    let mut page = activity();
    assert!(page.press("tab").is_empty());
    assert_eq!(view(&page), ActivityView::Rules);
    let left = page.press("tab");
    assert!(
        matches!(left.as_slice(), [Action::NextArea { back: false }]),
        "{left:?}"
    );
    assert!(page.press("shift+tab").is_empty());
    assert_eq!(view(&page), ActivityView::Journal);
    let left = page.press("shift+tab");
    assert!(
        matches!(left.as_slice(), [Action::NextArea { back: true }]),
        "{left:?}"
    );
}

#[test]
fn enter_goes_into_the_details_of_a_run_and_escape_comes_back() {
    let pane = |page: &Page| page.state.activity.as_ref().unwrap().detail_focus();
    let mut page = activity();
    page.state.go_to(run(4));
    assert!(page.press("enter").is_empty());
    assert_eq!(pane(&page), Some(0));
    assert!(page.press("esc").is_empty());
    assert_eq!(pane(&page), None);
    assert_eq!(page.state.line(), Some(&run(4)));

    let buttons =
        with_ctx(|ctx| ncrs_hermes_ui::view::detail_messages(&page.state, &run(4), &ctx.view));
    let by_key = page.press("enter down enter");
    let by_button = activity().send(buttons[1].clone());
    assert_eq!(format!("{by_key:?}"), format!("{by_button:?}"));
    assert!(!by_key.is_empty(), "the second button does nothing");
}

#[test]
fn a_run_asked_for_before_the_page_has_read_is_under_the_cursor_afterwards() {
    let mut page = opened(Hermes {
        activity: Some(journal()),
        reveal: Some(run(1)),
        ..Hermes::default()
    });
    let generation = page.state.activity_generation;
    let result = Ok(runs());
    let loaded = ActivityMessage::Loaded { generation, result };
    drop(page.send(Message::Activity(loaded)));
    assert_eq!(page.state.line(), Some(&run(1)));
    assert!(shown(&page).contains(&run(1)));
}

fn put_back_question() -> Page {
    let mut page = activity();
    let facts = FileFacts {
        size: 1,
        changed: None,
    };
    let journal = page.state.activity.as_mut().unwrap();
    journal.ask_put_back(PutBackAsk {
        run: BatchId::from_number(4),
        path: PathBuf::from("/home/anna/Documents/4-0.pdf"),
        old_place: PathBuf::from("/home/anna/Scans/4-0.pdf"),
        restored: facts,
        existing: facts,
        focused: 0,
    });
    page
}

#[test]
fn a_file_at_the_old_place_is_replaced_only_from_the_last_button() {
    let ask = |page: &Page| {
        let journal = page.state.activity.as_ref().unwrap();
        journal.put_back_ask().map(|ask| ask.focused)
    };
    let mut page = put_back_question();
    assert!(page.press("enter").is_empty());
    assert_eq!(ask(&page), None);

    let mut page = put_back_question();
    assert!(page.press("right right").is_empty());
    assert_eq!(ask(&page), Some(2));
    let replaced = page.press("enter");
    assert!(matches!(replaced.as_slice(), [Action::ShowError(_)]));
    assert_eq!(ask(&page), None);
}

/// The menus, the ring of a question and the lists without a hit.
mod ui_tests {
    use iced::widget::{container, stack};
    use iced::{Element, Length};
    use iced_test::Simulator;
    use ncrs_hermes_ui::{dialogs, page_content, row_menu};
    use ncrs_ui_kit::layout::SETTINGS_WIDE_PAGE_MAX_WIDTH;
    use ncrs_ui_kit::page::test_support::WINDOW;
    use ncrs_ui_kit::snapshot_support::ReferenceSnapshot as _;

    use super::*;

    fn picture(page: &Page, name: &str) {
        support::with_ctx(Language::German, |ctx| {
            let hermes = &page.state;
            let open = hermes.open_page().unwrap();
            let under = container(page_content(hermes, open, &ctx.view, true))
                .max_width(SETTINGS_WIDE_PAGE_MAX_WIDTH);
            let mut layers: Vec<Element<'_, Message>> =
                vec![container(under).center_x(Length::Fill).into()];
            layers.extend(row_menu(hermes, &ctx.view));
            let over = dialogs(hermes, &ctx.view).into_iter();
            layers.extend(over.map(|dialog| container(dialog).center(Length::Fill).into()));
            let matches = Simulator::with_size(
                iced::Settings {
                    default_font: ncrs_ui_kit::APP_FONT,
                    ..iced::Settings::default()
                },
                WINDOW,
                stack(layers),
            )
            .snapshot(&iced::Theme::Dark)
            .unwrap()
            .matches_reference_image(format!("tests/snapshots/{name}.png"))
            .unwrap();
            assert!(matches, "the picture differs from {name}");
        });
    }

    #[test]
    fn the_menu_of_a_row_on_every_page_picture() {
        let names = ["read-errors", "tags", "reports", "rules", "activity"];
        for ((mut page, line), name) in pages().into_iter().zip(names) {
            page.state.go_to(line);
            drop(page.press("menu"));
            picture(&page, &format!("{name}-row-menu"));
        }
    }

    #[test]
    fn the_ring_of_a_question_on_each_button_picture() {
        let mut page = tags();
        page.state.go_to(tag("steuer"));
        drop(page.press("menu end enter"));
        picture(&page, "tag-delete-question-on-cancel");
        drop(page.press("tab"));
        picture(&page, "tag-delete-question-on-confirm");
    }

    #[test]
    fn lists_without_a_hit_name_the_filter_picture() {
        for (mut page, name) in [(tags(), "tags"), (activity(), "activity")] {
            type_filter(&mut page, "xyz");
            picture(&page, &format!("{name}-no-match"));
        }
    }

    #[test]
    fn an_activity_that_could_not_be_read_picture() {
        let mut page = activity();
        let generation = page.state.activity_generation;
        let result = Err("the index is locked".to_owned());
        let failed = ActivityMessage::Loaded { generation, result };
        drop(page.send(Message::Activity(failed)));
        picture(&page, "activity-failed");
    }
}

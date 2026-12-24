//! The pages with rows on them, driven by keys, and every question they ask.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime};

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::Size;
use ncrs_config::config::{Filing, MailSourceSetting, SourceSetting, TargetSetting};
use ncrs_config::file_list_tags::TagGroup;
use ncrs_core::facts::{RunDay, RunFacts};
use ncrs_filing::filing::{ActivityBatch, ActivityMail, MailRun};
use ncrs_filing::rules_work::{ListedRule, RulesLoad};
use ncrs_filing::tags_work::TagsLoaded;
use ncrs_hermes_ui::activity_page::ActivityPage;
use ncrs_hermes_ui::automatic_ask::AutomaticAsk;
use ncrs_hermes_ui::keys::{list_key, question_key};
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
    list_keys, question_is_open, Action, ConfirmAgain, ConfirmAgainKind, Ctx, Hermes, Line,
    ListMessage, Message,
};
use ncrs_i18n::Language;
use ncrs_index::{
    BatchId, BatchKind, DocumentFields, DocumentId, KindLanguage, Kinds, QueryHit, QuerySpec, Rule,
    RuleConditions, RuleId, RuleOrigin, RuleSpec, SavedQuery, SavedQueryId, TagTally, TargetId,
};
use ncrs_intake::{
    LocationTransfer, MailSortSource, OnNoText, OnSeveralTargets, SortSource, SortTarget,
};
use ncrs_pipeline::{ErrorEntry, Snapshot, Task};
use ncrs_ui_kit::page::keys::KeyMode;
use ncrs_ui_kit::page::list_page::PageMessage;
use ncrs_ui_kit::page::test_support::Rig;
use tokio::runtime::Runtime;

use crate::support;

pub type Page = Rig<Hermes, (), Message, Action>;

pub const DAY: i64 = 86_400;
pub const NOW: i64 = 1_790_000_000;

pub fn with_ctx<R>(step: impl FnOnce(&Ctx<'_>) -> R) -> R {
    support::with_ctx(Language::English, step)
}

/// Some answers start work on a thread at once, which needs a runtime around it.
pub fn runtime() -> &'static Runtime {
    static RUNTIME: OnceLock<Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| Runtime::new().unwrap())
}

pub fn key_message(hermes: &Hermes, key: &Key, held: Modifiers) -> Option<Message> {
    if question_is_open(hermes) {
        return question_key(key, held);
    }
    let menu_pressed = *key == Key::Named(Named::ContextMenu);
    list_key(list_keys(hermes)?, key, held, menu_pressed)
}

/// The page after it has read its rows.
pub fn opened(hermes: Hermes) -> Page {
    let mut page = Rig {
        state: hermes,
        ctx: (),
        key: |open, (), key, held| key_message(open, key, held),
        update: |open, message, ()| {
            let _guard = runtime().enter();
            with_ctx(|ctx| update(open, message, ctx).unwrap().1)
        },
        answers: |_| None,
    };
    drop(rows_changed(&mut page));
    page
}

/// Any message has the page look at its rows again.
pub fn rows_changed(page: &mut Page) -> Vec<Action> {
    let sized = PageMessage::Sized(Size::new(900.0, 180.0));
    page.send(Message::List(ListMessage::Page(sized)))
}

pub fn shown(page: &Page) -> Vec<Line> {
    with_ctx(|ctx| {
        let lines = board(&page.state, &ctx.view).unwrap().lines;
        lines.into_iter().map(|line| line.stop.key).collect()
    })
}

pub fn mode(page: &Page) -> KeyMode {
    list_keys(&page.state).unwrap().mode
}

pub fn marked(page: &Page) -> Vec<Line> {
    with_ctx(|ctx| {
        let stops = board(&page.state, &ctx.view).unwrap().stops();
        page.state.list.list().ticked(&stops).cloned().collect()
    })
}

/// Whether a yes did its work. Without an index that is the message that there is none.
pub fn acted(page: &Page, actions: &[Action]) -> bool {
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

pub fn read_again(actions: &[Action]) -> Vec<&Path> {
    match actions {
        [Action::ReadPathsAgain(files)] => files.iter().map(PathBuf::as_path).collect(),
        other => panic!("nothing is read again: {} actions", other.len()),
    }
}

pub fn paths(names: &[&'static str]) -> Vec<&'static Path> {
    names.iter().map(|name| Path::new(*name)).collect()
}

pub fn file(name: &str) -> Line {
    Line::ErrorFile(PathBuf::from(name))
}

/// The newest error is the first row of its group.
pub fn set_errors(hermes: &mut Hermes, newest_first: &[(&str, &str)]) {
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

pub const FULL: &str = "disk full";

pub fn read_errors(newest_first: &[(&str, &str)]) -> Page {
    let mut hermes = Hermes::default();
    hermes.filing_status.open_page();
    set_errors(&mut hermes, newest_first);
    opened(hermes)
}

pub fn three_errors() -> Page {
    read_errors(&[("/a.pdf", FULL), ("/b.pdf", FULL), ("/c.pdf", FULL)])
}

pub fn tags_loaded(own: &[&str]) -> TagsLoaded {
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

pub fn tags() -> Page {
    let mut tags = TagsPage::new(Kinds::built_in(KindLanguage::English));
    tags.loaded(tags_loaded(&["steuer", "offen", "privat"]));
    opened(Hermes {
        tags: Some(tags),
        ..Hermes::default()
    })
}

pub fn tag(name: &str) -> Line {
    Line::Tag(TagGroup::Own, name.to_owned())
}

pub fn reports() -> Page {
    let mut reports = SavedQueries::new(2026);
    let rows = [(1, "Company A 2024"), (2, "Taxes 2023")];
    let queries = rows.map(|(number, name)| SavedQuery {
        id: SavedQueryId::from_number(number),
        name: name.to_owned(),
        spec: QuerySpec::default(),
    });
    reports.loaded(queries.into());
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

pub fn documents() -> SortTarget {
    SortTarget {
        id: TargetId::new("documents").unwrap(),
        name: "Documents".to_owned(),
        path: PathBuf::from("/home/anna/Documents"),
        own_volume: Some(false),
    }
}

/// Rules with these numbers, in this order.
pub fn rules_in_order(numbers: &[i64]) -> RulesLoad {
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

pub fn rule(number: i64) -> Line {
    Line::Rule(RuleId::from_number(number))
}

pub fn sorting() -> Page {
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

/// A run in the history of the page Einsortieren that can be put back.
pub const FILED: i64 = 3;

pub fn history() -> Page {
    let mut page = sorting();
    page.state.sorting.as_mut().unwrap().runs = vec![RunFacts {
        batch: FILED,
        day: RunDay::Today,
        time: "14:02".to_owned(),
        files: 12,
        from: "Downloads".to_owned(),
        to: "Documents".to_owned(),
        examples: Vec::new(),
        undoable: true,
    }];
    drop(rows_changed(&mut page));
    page
}

/// One run a day, the newest first; the days of the first three are open.
pub fn runs() -> Vec<ActivityBatch> {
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

pub fn runs_with_mail() -> Vec<ActivityBatch> {
    let mail = |number: i64| ActivityMail {
        mail: DocumentId::from_number(number),
        sender: "Telekom".to_owned(),
        subject: format!("Invoice {number}"),
        account: "anna".to_owned(),
        files: vec![PathBuf::from(format!(
            "/home/anna/Documents/invoice-{number}.pdf"
        ))],
        moved: None,
        is_undone: false,
    };
    let mut runs = runs();
    runs[0].mail = Some(MailRun {
        automatic: false,
        mails: vec![mail(1), mail(2)],
        is_plan: true,
        rules: Vec::new(),
    });
    runs
}

pub fn journal() -> ActivityPage {
    ActivityPage::new()
        .in_utc()
        .with_now(SystemTime::UNIX_EPOCH + Duration::from_secs(NOW.unsigned_abs()))
}

pub fn activity() -> Page {
    let mut journal = journal();
    journal.loaded(runs());
    opened(Hermes {
        activity: Some(journal),
        ..Hermes::default()
    })
}

pub fn run(number: i64) -> Line {
    Line::Run(BatchId::from_number(number))
}

/// Every page with a row that has a menu.
pub fn pages() -> [(Page, Line); 5] {
    [
        (three_errors(), file("/b.pdf")),
        (tags(), tag("offen")),
        (reports(), Line::Report(SavedQueryId::from_number(1))),
        (sorting(), rule(2)),
        (activity(), run(4)),
    ]
}

pub fn again(name: &str) -> ConfirmAgain {
    ConfirmAgain {
        paths: vec![PathBuf::from(name)],
        kind: ConfirmAgainKind::ProcessAgain,
        asked_by_button: false,
    }
}

pub fn removal(index: usize) -> SourceRemoval {
    SourceRemoval {
        index,
        name: "Downloads".to_owned(),
    }
}

/// Every question that is asked, on the page it is asked on. A report is copied into `folder`.
pub fn questions(folder: &Path) -> Vec<Page> {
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
        ask(history(), &|hermes| {
            hermes.sorting.as_mut().unwrap().asking_undo = Some(FILED);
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

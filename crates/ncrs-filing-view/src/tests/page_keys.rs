//! What the keys do in the list, pressed one after the other as the app sends them.

use std::collections::{BTreeMap, HashMap};

use ncrs_filing::sorting::{
    AttachmentRow, MailOutcome, MailPlanRow, MailRunReport, RowPlace, Taken,
};
use ncrs_index::{
    ContentHash, DocumentFields, DocumentId, MailFacts, MailPlace, RuleId, RuleMail, RuleStage,
};
use ncrs_intake::{LocationTransfer, MailSortSource};
use ncrs_ui_kit::format::menu_key_label;
use ncrs_ui_kit::kit::ENTER_KEY;
use ncrs_ui_kit::page::keys::KeyMode;

use super::*;
use crate::mail::{
    AutomaticQuestion, Change as MailChange, Decided as MailDecided, FiledMail, MailMessage,
    MailSession, NotFiled, NotFiledCause, Outcome, Reread,
};
use crate::status::{file_all_key, key_hints};
use crate::Group;

const FIRST_OF_PLAN: i64 = 101;

fn number(mail: i64) -> DocumentId {
    DocumentId::from_number(mail)
}

fn mail_row(mail: i64, state: RowState) -> MailPlanRow {
    MailPlanRow {
        mail: number(mail),
        place: MailPlace {
            account: "gmail".to_owned(),
            folder: "INBOX".to_owned(),
            uidvalidity: 1,
            uid: 1,
        },
        facts: MailFacts {
            account: "gmail".to_owned(),
            folder: "INBOX".to_owned(),
            from: String::new(),
            subject: format!("mail {mail}"),
            attachment_name: None,
        },
        sent_at: None,
        unread: false,
        answered: false,
        rule: Some(RuleId::from_number(1)),
        rule_mail: RuleMail {
            move_to_folder: None,
            stage: RuleStage::WithOk,
            unchanged_oks: 0,
        },
        attachments: vec![AttachmentRow {
            document: number(mail + 1000),
            part: "2".to_owned(),
            file_name: format!("{mail}.pdf"),
            hash: ContentHash([1; 32]),
            state,
        }],
    }
}

fn placed(mail: i64) -> MailPlanRow {
    let place = RowPlace {
        target: id("t1"),
        rule: RuleId::from_number(1),
        relative: Path::new("2026").join(format!("{mail}.pdf")),
        fields: DocumentFields::default(),
    };
    mail_row(mail, RowState::Place(place))
}

/// Mails 1, 2, … wait for a rule; the plan has 101, 102, ….
fn mail_rows(waits: i64, plan: i64) -> Vec<MailPlanRow> {
    let waiting = (1..=waits).map(|mail| mail_row(mail, RowState::NoRule));
    let filed = (0..plan).map(|at| placed(FIRST_OF_PLAN + at));
    waiting.chain(filed).collect()
}

fn mail_plan(setup: &Setup, session: u64, rows: Vec<MailPlanRow>) -> Message {
    let target = SortTarget {
        id: id("t1"),
        name: "Documents".to_owned(),
        path: setup.path("Documents"),
        own_volume: Some(false),
    };
    Message::Mail(MailMessage::Planned {
        session,
        result: Ok(Box::new(MailDecided {
            rows,
            waiting: Vec::new(),
            targets: vec![target],
            rule_names: HashMap::new(),
            moves: HashMap::new(),
            existing: BTreeMap::new(),
            target_folders: BTreeSet::new(),
        })),
    })
}

fn mailbox() -> State {
    let source = MailSortSource {
        account: "gmail".to_owned(),
        folder: "INBOX".to_owned(),
        include: String::new(),
        exclude: String::new(),
        targets: vec![id("t1")],
        watch: false,
    };
    State {
        mail: Some(MailSession::new(source, Vec::new())),
        ..State::default()
    }
}

fn mail_rig(setup: &Setup, waits: i64, plan: i64) -> FilingRig {
    let mut rig = rig(mailbox(), setup.ctx());
    let shown = mail_of(&rig).id;
    rig.send(mail_plan(setup, shown, mail_rows(waits, plan)));
    rig
}

fn mail_of(rig: &FilingRig) -> &MailSession {
    rig.state.mail.as_ref().unwrap()
}

fn is_at_mail(rig: &FilingRig, mail: i64) -> bool {
    rig.state.cursor() == Some(PlanStop::Mail(number(mail)))
}

fn is_at_file(rig: &FilingRig, name: &str) -> bool {
    rig.state.cursor() == Some(PlanStop::File(name.into()))
}

fn mode(rig: &FilingRig) -> KeyMode {
    rig.state.key_mode()
}

#[test]
fn enter_marks_the_first_answer_and_takes_it_the_second_time() {
    let setup = setup();
    one_of_each(&setup);
    let mut rig = rig(setup.planned(), setup.ctx());
    assert!(is_at_file(&rig, "a.txt"), "the first row from the start");
    assert!(rig.press("enter").is_empty());
    assert_eq!(session(&rig.state).renaming.as_deref(), Some("A1.txt"));
    rig.press("esc");
    for name in ["blank.txt", "both.txt", "none.txt"] {
        rig.press("down");
        assert!(is_at_file(&rig, name));
        assert_eq!(rig.state.marked_link(), None);
        assert!(rig.press("enter").is_empty());
        assert_eq!(rig.state.marked_link(), Some(0));
        assert_eq!(mode(&rig), KeyMode::List);
    }
    let asked = rig.press("enter");
    assert!(matches!(asked.as_slice(), [Action::OpenRuleForm { .. }]));
    assert!(session(&rig.state).running.is_none());
    assert!(session(&rig.state).changes.is_empty());
}

#[test]
fn enter_marks_the_first_answer_of_a_mail_and_shows_one_without_answers() {
    let setup = setup();
    let mut rig = mail_rig(&setup, 2, 2);
    assert!(is_at_mail(&rig, 1), "the first row from the start");
    assert!(rig.press("enter").is_empty());
    assert_eq!(rig.state.marked_link(), Some(0));
    let asked = rig.press("enter");
    assert!(matches!(asked.as_slice(), [Action::PickFolder { .. }]));

    let last = number(FIRST_OF_PLAN + 1);
    assert_eq!(rig.press("end enter"), [Action::ShowMail(last)]);
    assert!(rig.press("home enter").is_empty());
    assert!(mail_of(&rig).running.is_none());
    assert!(mail_of(&rig).error.is_none(), "nothing tried to file");
}

#[test]
fn cmd_enter_files_everything_whatever_row_has_the_cursor() {
    for place in ["home", "end", "home down"] {
        let setup = setup();
        one_of_each(&setup);
        let mut rig = rig(setup.planned(), setup.ctx());
        rig.press(place);
        rig.press("cmd+enter");
        assert!(session(&rig.state).running.is_some(), "from {place}");
    }

    let no_server = LANG.text(Msg::FilingViewMailNoServer);
    let mail_setup = setup();
    let mut mails = mail_rig(&mail_setup, 2, 2);
    for place in ["home", "end", "home down"] {
        mails.press(place);
        mails.state.mail.as_mut().unwrap().error = None;
        mails.press("cmd+enter");
        assert_eq!(mail_of(&mails).error.as_deref(), Some(no_server));
    }
}

/// The open questions of a watched source, both.txt among them.
fn watched(setup: &Setup) -> FilingRig {
    setup.watch();
    one_of_each(setup);
    rig(setup.questions(), setup.ctx())
}

#[test]
fn cmd_enter_does_nothing_for_a_watched_source() {
    let setup = setup();
    let mut rig = watched(&setup);
    assert!(rig.press("cmd+enter").is_empty());
    assert!(session(&rig.state).running.is_none());
    assert!(session(&rig.state).answering.is_empty());
}

#[test]
fn escape_closes_menu_question_name_and_bar_before_it_goes_to_the_panels_and_the_plan_stays() {
    let setup = setup();
    one_of_each(&setup);
    let mut rig = rig(setup.planned(), setup.ctx());
    for (keys, opened) in [
        ("menu", KeyMode::Menu),
        ("f2", KeyMode::Text),
        ("down down enter enter", KeyMode::Question),
    ] {
        rig.press(keys);
        assert_eq!(mode(&rig), opened);
        assert!(rig.press("esc").is_empty());
        assert_eq!(mode(&rig), KeyMode::List);
    }
    assert!(rig.press("tab esc").is_empty());
    assert!(!bar_has_keys(&rig.state));
    assert!(rig.press("esc").is_empty(), "only unmarks the answer");
    assert_eq!(rig.state.marked_link(), None);

    assert_eq!(rig.press("esc"), [Action::ToPanels]);
    assert_eq!(session(&rig.state).rows.len(), 4);
    assert!(is_at_file(&rig, "both.txt"));
}

#[test]
fn escape_closes_menu_question_and_bar_of_a_mailbox_first() {
    let setup = setup();
    let mut rig = mail_rig(&setup, 2, 2);
    rig.press("down menu");
    assert_eq!(mode(&rig), KeyMode::Menu);
    assert!(rig.press("esc").is_empty());

    let asked = AutomaticQuestion {
        rule: RuleId::from_number(1),
        oks: 5,
        name: "Invoices".to_owned(),
        example: String::new(),
    };
    rig.state.mail.as_mut().unwrap().questions = vec![asked];
    assert_eq!(mode(&rig), KeyMode::Question);
    assert!(rig.press("esc").is_empty(), "the rule goes on asking");
    assert!(rig.press("tab esc").is_empty());
    assert!(!bar_has_keys(&rig.state));

    assert_eq!(rig.press("esc"), [Action::ToPanels]);
    assert!(is_at_mail(&rig, 2));
}

#[test]
fn escape_in_the_question_of_a_watched_source_decides_nothing() {
    let setup = setup();
    let mut rig = watched(&setup);
    rig.send(Message::Select(PathBuf::from("both.txt")));
    rig.press("enter enter");
    assert!(question_is_open(&rig.state));
    assert!(rig.press("esc").is_empty());
    let shown = session(&rig.state);
    assert!(shown.question.is_none());
    assert!(shown.answering.is_empty() && shown.changes.is_empty());
    assert!(is_at_file(&rig, "both.txt"));
}

#[test]
fn the_cursor_keeps_its_place_when_its_row_goes_and_when_the_plan_is_made_again() {
    let setup = setup();
    one_of_each(&setup);
    let mut rig = rig(setup.planned(), setup.ctx());
    rig.press("down down");
    fs::remove_file(setup.path("Inbox/both.txt")).unwrap();
    setup.plan_again(&mut rig.state);
    assert!(is_at_file(&rig, "none.txt"), "the row at its place");
    setup.write("Inbox/aa.txt", "invoice Ref A2");
    setup.plan_again(&mut rig.state);
    assert!(is_at_file(&rig, "none.txt"), "also with a new row above");
}

#[test]
fn the_cursor_of_a_mailbox_keeps_its_place_too() {
    let setup = setup();
    let mut rig = mail_rig(&setup, 3, 2);
    rig.press("down");
    let shown = mail_of(&rig).id;
    let mut rows = mail_rows(3, 2);
    rows.remove(1);
    rig.send(mail_plan(&setup, shown, rows));
    assert!(is_at_mail(&rig, 3), "the row at its place");
    rig.send(mail_plan(&setup, shown, mail_rows(3, 2)));
    assert!(is_at_mail(&rig, 3), "also with a row above");
}

#[test]
fn a_file_asked_for_before_its_row_arrived_has_the_cursor_after_the_plan() {
    let setup = setup();
    one_of_each(&setup);
    let mut rig = rig(State::default(), setup.ctx());
    drop(open(&mut rig.state, setup.source(), true, &rig.ctx));
    rig.send(Message::Select(PathBuf::from("none.txt")));
    let first_look = Message::Planned {
        session: session(&rig.state).id,
        read: false,
        result: Ok(Box::new(setup.decided(false))),
    };
    rig.send(first_look);
    setup.plan_again(&mut rig.state);
    assert!(is_at_file(&rig, "none.txt"));
}

#[test]
fn a_mail_asked_for_before_its_row_arrived_is_not_left_behind_the_folded_line() {
    let setup = setup();
    let mut rig = rig(mailbox(), setup.ctx());
    let last = FIRST_OF_PLAN + 7;
    let shown = mail_of(&rig).id;
    rig.state.mail.as_mut().unwrap().planning = true;
    rig.send(Message::Mail(MailMessage::Select(number(last))));
    rig.send(mail_plan(&setup, shown, mail_rows(1, 8)));
    assert!(is_at_mail(&rig, last));
    assert_eq!(rig.state.stops().len(), 11, "two heads and every mail");
}

#[test]
fn the_picked_folder_goes_to_the_row_that_asked_not_to_the_cursor() {
    let setup = setup();
    one_of_each(&setup);
    let folder = setup.path("Documents/Picked");
    fs::create_dir_all(&folder).unwrap();

    let mut files = rig(setup.planned(), setup.ctx());
    let asked = files.press("down f6");
    assert!(matches!(asked.as_slice(), [Action::PickFolder { .. }]));
    files.press("down");
    files.send(Message::FolderPicked(Some(folder.clone())));
    let changed: Vec<_> = session(&files.state).changes.keys().collect();
    assert_eq!(changed, [Path::new("blank.txt")]);
    assert!(is_at_file(&files, "both.txt"));

    let mut mails = mail_rig(&setup, 2, 2);
    let mail_asked = mails.press("f6");
    assert!(matches!(mail_asked.as_slice(), [Action::PickFolder { .. }]));
    mails.press("down");
    mails.send(Message::FolderPicked(Some(folder)));
    let changed_mails: Vec<_> = mail_of(&mails).changes.keys().collect();
    assert_eq!(changed_mails, [&number(1)]);
}

#[test]
fn heads_fold_with_left_and_right_and_the_rest_opens_with_enter() {
    let setup = setup();
    let mut rig = mail_rig(&setup, 3, 7);
    rig.press("left");
    assert_eq!(rig.state.cursor(), Some(PlanStop::Group(Group::Waits)));
    rig.press("left");
    assert!(!mail_of(&rig).is_open(Group::Waits));
    rig.press("right");
    assert!(mail_of(&rig).is_open(Group::Waits));

    rig.press("end");
    assert_eq!(rig.state.cursor(), Some(PlanStop::Rest(Group::Plan)));
    rig.press("enter");
    let sixth = FIRST_OF_PLAN + 5;
    assert!(is_at_mail(&rig, sixth), "the first that was behind it");
    rig.press("end");
    assert!(is_at_mail(&rig, sixth + 1));
}

#[test]
fn every_row_of_a_result_is_reached_with_down() {
    let setup = setup();
    let mut rig = mail_rig(&setup, 2, 2);
    let filed = |mail| FiledMail {
        row: placed(mail),
        answer: None,
        suffixed: None,
    };
    let held = NotFiled {
        row: placed(201),
        cause: NotFiledCause::MovedAway,
        reread: Reread::Idle,
    };
    rig.state.mail.as_mut().unwrap().outcome = Some(Outcome {
        done: (301..=307).map(filed).collect(),
        not_filed: vec![held],
        ..Outcome::default()
    });
    rig.press("home");
    let mut reached = Vec::new();
    while reached.last() != rig.state.cursor().as_ref() {
        reached.extend(rig.state.cursor());
        rig.press("down");
    }
    let mail = |mail| PlanStop::Mail(number(mail));
    let mut all = vec![
        PlanStop::Group(Group::NotFiled),
        mail(201),
        PlanStop::Group(Group::WaitsAfterRun),
        PlanStop::Group(Group::Done),
    ];
    all.extend((301..=305).map(mail));
    all.extend([
        PlanStop::Rest(Group::Done),
        PlanStop::Group(Group::Plan),
        mail(101),
        mail(102),
    ]);
    assert_eq!(reached, all);

    rig.press("home down down right down");
    assert!(is_at_mail(&rig, 1), "the mails that wait open again");
}

#[test]
fn f8_leaves_the_marked_mails_and_the_second_press_takes_it_back() {
    let setup = setup();
    let mut rig = mail_rig(&setup, 4, 1);
    rig.press("shift+down shift+down f8");
    let three = [number(1), number(2), number(3)];
    let left = &mail_of(&rig).changes;
    assert_eq!(left.len(), 3);
    assert!(three
        .iter()
        .all(|mail| left.get(mail) == Some(&MailChange::Stay)));
    assert_eq!(mail_of(&rig).marked(), three, "the marks are kept");

    rig.press("f8");
    assert!(mail_of(&rig).changes.is_empty());
}

#[test]
fn the_menu_opens_with_the_menu_key_and_an_entry_whose_row_changed_does_nothing() {
    let setup = setup();
    one_of_each(&setup);
    let mut files = rig(setup.planned(), setup.ctx());
    files.press("end menu menu");
    assert_eq!(mode(&files), KeyMode::List, "a second press shuts it");
    let asked = files.press("menu enter");
    assert!(matches!(asked.as_slice(), [Action::OpenRuleForm { .. }]));

    files.press("menu");
    let shown = files.state.session.as_mut().unwrap();
    shown.rows.last_mut().unwrap().state = RowState::NoText;
    assert!(files.press("enter").is_empty());
    assert!(session(&files.state).changes.is_empty());

    let mut mails = mail_rig(&setup, 2, 2);
    let mail_asked = mails.press("menu enter");
    assert!(matches!(mail_asked.as_slice(), [Action::PickFolder { .. }]));
    mails.press("menu");
    let row = &mut mails.state.mail.as_mut().unwrap().rows[0];
    row.attachments = placed(1).attachments;
    assert!(mails.press("enter").is_empty());

    mails.press("home menu");
    assert_eq!(mode(&mails), KeyMode::List, "a head has no menu");
}

#[test]
fn the_key_line_names_only_what_works_at_that_moment() {
    let setup = setup();
    one_of_each(&setup);
    let mut rig = rig(setup.planned(), setup.ctx());
    let does = |now: &FilingRig, key: &str| {
        let mut hints = key_hints(&now.state, LANG).into_iter();
        let of_key = hints.find(|(named, _)| named == key);
        of_key.map(|(_, does)| does)
    };
    let escape = LANG.text(Msg::SpaceKeyNameEscape);
    assert_eq!(does(&rig, ENTER_KEY), Some(Msg::PageKeyRename));
    for (transfer, files_all) in [
        (LocationTransfer::Copy, Msg::FilingViewKeyCopyAll),
        (LocationTransfer::Move, Msg::FilingViewKeyMoveAll),
    ] {
        rig.state.session.as_mut().unwrap().source.transfer = transfer;
        assert_eq!(does(&rig, &file_all_key()), Some(files_all));
    }

    rig.press("end");
    assert_eq!(does(&rig, ENTER_KEY), None, "it only marks an answer");
    assert_eq!(does(&rig, escape), Some(Msg::FilingViewKeyToPanels));
    assert!(does(&rig, menu_key_label()).is_some());
    rig.press("right");
    assert_eq!(does(&rig, ENTER_KEY), Some(Msg::FilingViewKeyTakeAnswer));
    assert_eq!(does(&rig, escape), Some(Msg::FilingViewKeyUnmark));

    let running = Some(Arc::new(RunProgress::new(4)));
    rig.state.session.as_mut().unwrap().running = running;
    for key in [menu_key_label(), "F6", "F8"] {
        assert_eq!(does(&rig, key), None, "{key} during a run");
    }
    assert!(rig.press("f6").is_empty());
}

#[test]
fn the_key_line_names_folding_once_and_a_plan_only_while_there_is_one() {
    let setup = setup();
    let escape = LANG.text(Msg::SpaceKeyNameEscape);
    for (plan, escape_does) in [(2, Msg::FilingViewKeyToPanels), (0, Msg::SpaceKeyBack)] {
        let mut rig = mail_rig(&setup, 2, plan);
        rig.state.mail.as_mut().unwrap().outcome = Some(Outcome::default());
        rig.press("home");
        assert!(matches!(rig.state.cursor(), Some(PlanStop::Group(_))));
        let hints = key_hints(&rig.state, LANG);
        let folds = hints.iter().filter(|(_, does)| *does == Msg::SpaceKeyFold);
        assert_eq!(folds.count(), 1);
        assert!(hints.contains(&(escape.to_owned(), escape_does)));
        let files_all = hints
            .iter()
            .any(|(_, does)| matches!(does, Msg::FilingViewKeyCopyAll | Msg::FilingViewKeyMoveAll));
        assert_eq!(files_all, plan > 0);
    }
}

#[test]
fn a_watched_file_that_is_being_filed_offers_no_folder() {
    let setup = setup();
    let mut rig = watched(&setup);
    rig.send(Message::Select(PathBuf::from("both.txt")));
    let shown = rig.state.session.as_mut().unwrap();
    shown.answering.insert(PathBuf::from("both.txt"));
    assert!(rig.press("f6").is_empty());
    rig.press("menu");
    assert_eq!(mode(&rig), KeyMode::List, "nothing is left for a menu");
}

#[test]
fn a_menu_whose_row_went_while_the_next_plan_is_made_does_nothing_to_its_neighbour() {
    let setup = setup();
    one_of_each(&setup);
    let mut rig = rig(setup.planned(), setup.ctx());
    rig.press("menu");
    assert_eq!(mode(&rig), KeyMode::Menu);
    let shown = rig.state.session.as_mut().unwrap();
    let neighbour = shown
        .rows
        .iter()
        .find(|row| row.relative == Path::new("a.txt"));
    let mut renamed = neighbour.cloned().unwrap();
    renamed.relative = PathBuf::from("aa.txt");
    shown.rows.retain(|row| row.relative != Path::new("a.txt"));
    shown.rows.insert(0, renamed);
    shown.planning = true;
    assert!(is_at_file(&rig, "aa.txt"), "it stands in for the row");
    assert!(rig.press("enter").is_empty());
    assert_eq!(session(&rig.state).renaming, None);
}

#[test]
fn a_click_in_the_list_ends_the_new_name_even_on_its_own_row() {
    let setup = setup();
    one_of_each(&setup);
    let own_row = PathBuf::from("a.txt");
    let clicks = [
        Message::Page(PageMessage::Pressed(PlanStop::File(own_row.clone()))),
        Message::Select(own_row),
    ];
    for click in clicks {
        let mut rig = rig(setup.planned(), setup.ctx());
        rig.press("f2");
        assert_eq!(mode(&rig), KeyMode::Text);
        rig.send(click);
        assert_eq!(mode(&rig), KeyMode::List);
        assert!(session(&rig.state).changes.is_empty());
    }
}

#[test]
fn a_right_click_opens_no_menu_while_a_rule_asks() {
    let setup = setup();
    let mut rig = mail_rig(&setup, 2, 2);
    let right_click = || Message::Page(PageMessage::MenuAt(PlanStop::Mail(number(2))));
    rig.send(right_click());
    assert_eq!(mode(&rig), KeyMode::Menu);
    rig.press("esc");
    rig.state.mail.as_mut().unwrap().questions = vec![AutomaticQuestion {
        rule: RuleId::from_number(1),
        oks: 5,
        name: "Invoices".to_owned(),
        example: String::new(),
    }];
    rig.send(right_click());
    assert!(mail_of(&rig).page.menu().is_none());
}

#[test]
fn f8_drops_the_report_of_the_last_run_in_both_directions() {
    let setup = setup();
    let mut rig = mail_rig(&setup, 2, 2);
    for stays in [true, false] {
        rig.state.mail.as_mut().unwrap().outcome = Some(Outcome::default());
        rig.press("f8");
        assert!(mail_of(&rig).outcome.is_none());
        assert_eq!(mail_of(&rig).changes.is_empty(), !stays);
    }
}

#[test]
fn a_digit_answers_a_taken_name_and_goes_on_to_the_next_mail_that_waits() {
    let setup = setup();
    let mut rig = mail_rig(&setup, 0, 0);
    let shown = mail_of(&rig).id;
    let taken = |mail| {
        let place = RowPlace {
            target: id("t1"),
            rule: RuleId::from_number(1),
            relative: Path::new("2026").join(format!("{mail}.pdf")),
            fields: DocumentFields::default(),
        };
        let by = Taken::OnDisk;
        mail_row(mail, RowState::NameTaken { place, by })
    };
    rig.send(mail_plan(&setup, shown, vec![taken(1), taken(2)]));
    rig.press("1");
    let answered: Vec<_> = mail_of(&rig).changes.keys().collect();
    assert_eq!(answered, [&number(1)]);
    assert!(is_at_mail(&rig, 2));
}

#[test]
fn the_move_button_files_and_leaves_the_question_of_a_rule_open() {
    let setup = setup();
    let mut rig = mail_rig(&setup, 0, 2);
    rig.state.mail.as_mut().unwrap().questions = vec![AutomaticQuestion {
        rule: RuleId::from_number(1),
        oks: 5,
        name: "Invoices".to_owned(),
        example: String::new(),
    }];
    rig.send(Message::File(LocationTransfer::Move));
    let no_server = LANG.text(Msg::FilingViewMailNoServer);
    assert_eq!(mail_of(&rig).error.as_deref(), Some(no_server));
    assert_eq!(mail_of(&rig).questions.len(), 1);
}

fn asks_about_rule_one(oks: u32) -> AutomaticQuestion {
    AutomaticQuestion {
        rule: RuleId::from_number(1),
        oks,
        name: String::new(),
        example: String::new(),
    }
}

#[test]
fn a_second_run_does_not_ask_twice_about_the_same_rule() {
    let setup = setup();
    let mut rig = mail_rig(&setup, 0, 2);
    rig.state.mail.as_mut().unwrap().questions = vec![asks_about_rule_one(3)];
    let report = MailRunReport {
        run: None,
        entries: Vec::new(),
        ask_automatic: vec![(RuleId::from_number(1), 4), (RuleId::from_number(2), 3)],
    };
    let shown = mail_of(&rig).id;
    rig.send(Message::Mail(MailMessage::Ran(shown, Ok(Box::new(report)))));
    let asked: Vec<_> = mail_of(&rig)
        .questions
        .iter()
        .map(|question| (question.rule, question.oks))
        .collect();
    assert_eq!(
        asked,
        [(RuleId::from_number(1), 4), (RuleId::from_number(2), 3)]
    );
}

#[test]
fn cancel_stops_the_run_before_it_answers_the_question_of_a_rule() {
    let setup = setup();
    let mut rig = mail_rig(&setup, 0, 2);
    let progress = Arc::new(RunProgress::new(2));
    let session = rig.state.mail.as_mut().unwrap();
    session.questions = vec![asks_about_rule_one(3)];
    session.running = Some(Arc::clone(&progress));
    rig.send(Message::Cancel);
    assert!(progress.is_stopped());
    assert_eq!(mail_of(&rig).questions.len(), 1);
}

#[test]
fn the_menu_of_a_taken_name_offers_to_leave_it_once() {
    let setup = setup();
    let mut rig = mail_rig(&setup, 0, 0);
    let shown = mail_of(&rig).id;
    let place = RowPlace {
        target: id("t1"),
        rule: RuleId::from_number(1),
        relative: Path::new("2026").join("1.pdf"),
        fields: DocumentFields::default(),
    };
    let by = Taken::OnDisk;
    let row = mail_row(1, RowState::NameTaken { place, by });
    rig.send(mail_plan(&setup, shown, vec![row]));
    let leaving = crate::menu::menu_items(&rig.state, LANG)
        .into_iter()
        .flatten()
        .filter(|item| {
            matches!(
                item.message,
                Some(Message::Stay | Message::Mail(MailMessage::Leave(_)))
            )
        })
        .count();
    assert_eq!(leaving, 1);
}

/// Not `QuestionConfirm`: that one is an answer, which the app holds back once the trial is over.
#[test]
fn enter_on_leave_sends_what_the_button_sends() {
    let setup = setup();
    let mut rig = watched(&setup);
    rig.send(Message::Select(PathBuf::from("both.txt")));
    rig.press("enter enter");
    let pressed = |now: &FilingRig| {
        let enter = Key::Named(Named::Enter);
        filing_key(&enter, Modifiers::empty(), key_facts(&now.state), false)
    };
    assert_eq!(pressed(&rig), Some(Message::QuestionConfirm));
    rig.press("shift+tab");
    assert_eq!(pressed(&rig), Some(Message::QuestionConfirm));
    rig.press("tab tab");
    assert_eq!(pressed(&rig), Some(Message::QuestionLeave));
}

/// Three mails of the last run were not filed, with mails that wait and a plan below them.
fn not_filed_rig(setup: &Setup) -> FilingRig {
    let mut rig = mail_rig(setup, 2, 2);
    let held = |mail| NotFiled {
        row: placed(mail),
        cause: NotFiledCause::MovedAway,
        reread: Reread::Idle,
    };
    rig.state.mail.as_mut().unwrap().outcome = Some(Outcome {
        not_filed: (201..=203).map(held).collect(),
        ..Outcome::default()
    });
    rig
}

#[test]
fn a_mail_that_was_not_filed_leaves_its_place_to_the_next_one() {
    let setup = setup();
    for leave in ["f8", "right right enter"] {
        let mut rig = not_filed_rig(&setup);
        rig.send(Message::Mail(MailMessage::Select(number(202))));
        rig.press(leave);
        assert_eq!(mail_of(&rig).not_filed().len(), 2, "{leave}");
        assert!(is_at_mail(&rig, 203), "{leave}: {:?}", rig.state.cursor());
        rig.press(leave);
        let after_last = rig.state.cursor();
        assert_eq!(after_last, Some(PlanStop::Group(Group::WaitsAfterRun)));
    }
}

#[test]
fn a_mail_left_while_it_is_in_the_plan_again_keeps_the_cursor() {
    let setup = setup();
    let mut rig = not_filed_rig(&setup);
    let mut rows = mail_rows(2, 2);
    rows.push(placed(202));
    let shown = mail_of(&rig).id;
    rig.send(Message::Mail(MailMessage::Select(number(202))));
    rig.send(mail_plan(&setup, shown, rows));
    rig.press("right right enter");
    assert!(is_at_mail(&rig, 202), "{:?}", rig.state.cursor());
    assert_eq!(mail_of(&rig).marked_link, None);
}

#[test]
fn a_mail_clicked_and_left_while_the_plan_is_made_does_not_send_the_cursor_to_the_top() {
    let setup = setup();
    let mut rig = not_filed_rig(&setup);
    rig.press("home");
    rig.state.mail.as_mut().unwrap().planning = true;
    let third = PlanStop::Mail(number(203));
    rig.send(Message::Page(PageMessage::Pressed(third)));
    rig.press("f8");
    let shown = mail_of(&rig).id;
    rig.send(mail_plan(&setup, shown, mail_rows(2, 2)));
    let after = rig.state.cursor();
    assert_eq!(after, Some(PlanStop::Group(Group::WaitsAfterRun)));
}

#[test]
fn a_mail_run_counts_the_filed_mails_only_once_in_what_is_left() {
    let setup = setup();
    let mut rig = mail_rig(&setup, 0, 10);
    let entries = (0..4)
        .map(|at| {
            let outcome = MailOutcome::Filed {
                files: 1,
                moved: false,
                placed: Vec::new(),
            };
            (number(FIRST_OF_PLAN + at), outcome)
        })
        .collect();
    let report = MailRunReport {
        run: Some(ncrs_index::BatchId::from_number(1)),
        entries,
        ask_automatic: Vec::new(),
    };
    let shown = mail_of(&rig).id;
    let asked = rig.send(Message::Mail(MailMessage::Ran(shown, Ok(Box::new(report)))));
    assert!(
        matches!(
            asked.as_slice(),
            [Action::Filed {
                filed: 4,
                left: 6,
                ..
            }]
        ),
        "got {asked:?}"
    );
}

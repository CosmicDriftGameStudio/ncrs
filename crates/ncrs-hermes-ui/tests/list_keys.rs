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

#[path = "support/pages.rs"]
mod pages;
mod support;

use std::path::PathBuf;

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use ncrs_filing::filing::ActivityRuleStage;
use ncrs_filing::tags_work::TagsFailure;
use ncrs_hermes_ui::activity_page::{ActivityView, FileFacts, PutBackAsk};
use ncrs_hermes_ui::automatic_ask::AutomaticAsk;
use ncrs_hermes_ui::question::{asking, focus, Asking};
use ncrs_hermes_ui::read_errors::ReadErrorGroup;
use ncrs_hermes_ui::sorting_page::{SortingMessage, SourceState};
use ncrs_hermes_ui::view::board;
use ncrs_hermes_ui::{
    status_keys, Action, ActivityMessage, Hermes, Line, ListMessage, Message, RulesMessage,
    TagsMessage,
};
use ncrs_i18n::{Language, Msg};
use ncrs_index::{BatchId, RuleId, RuleMail, RuleStage};
use ncrs_pipeline::NO_TEXT;
use ncrs_ui_kit::confirm::ConfirmFocus;
use ncrs_ui_kit::page::keys::KeyMode;
use ncrs_ui_kit::page::list_page::PageMessage;

use pages::*;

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
fn the_menu_of_a_marked_file_reads_all_marked_ones_again() {
    let mut page = three_errors();
    // From the end: "/a.pdf" is no full path on Windows, there the menu does not start with "Show".
    let actions = page.press("space shift+down menu end up up enter");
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
            _ => assert_eq!(asking(&page.state), Some(Asking::DeleteRule)),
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
    assert_eq!(mode(page), KeyMode::Field, "\"/\" opens the filter");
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
        rows.filter_map(|row| row.description).collect()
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

    let mut switched = sorting();
    switched.state.go_to(rule(2));
    drop(switched.press("space"));
    let rules = switched.state.rules.as_ref().unwrap();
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

        let tabbed = after_tab.press("tab enter");
        assert_eq!(acted(&after_tab, &tabbed), !is_harmless, "{asked:?}");

        let cancelled = escaped.press("tab esc");
        assert!(!acted(&escaped, &cancelled), "{asked:?}");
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

#[test]
fn undoing_a_run_of_the_history_asks_first_from_every_way_in() {
    let line = Line::FiledRun(BatchId::from_number(FILED));
    let ask = Message::Sorting(SortingMessage::AskUndo(FILED));
    let by_click = Message::List(ListMessage::Control(line.clone(), Box::new(ask)));
    type Way<'a> = &'a dyn Fn(&mut Page) -> Vec<Action>;
    let ways: [Way<'_>; 3] = [
        &|page| page.press("enter"),
        &|page| page.press("menu enter"),
        &|page| page.send(by_click.clone()),
    ];
    for way in ways {
        let mut page = history();
        page.state.go_to(line.clone());
        assert!(way(&mut page).is_empty());
        assert_eq!(asking(&page.state), Some(Asking::UndoSorting(FILED)));
        assert_eq!(focus(&page.state), ConfirmFocus::Cancel);
        assert_eq!(page.state.line(), Some(&line));
    }
}

#[test]
fn a_question_about_a_run_goes_with_the_run() {
    let mut page = history();
    page.state
        .go_to(Line::FiledRun(BatchId::from_number(FILED)));
    drop(page.press("enter"));
    page.state.sorting.as_mut().unwrap().runs.clear();
    drop(rows_changed(&mut page));
    assert_eq!(mode(&page), KeyMode::List);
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
fn the_status_bar_names_the_mail_that_enter_shows_for_an_attachment() {
    let name = "invoice.pdf";
    let mut page = read_errors(&[(name, FULL)]);
    let senders = [(PathBuf::from(name), "Telekom".to_owned())];
    page.state.filing_status.set_mail_senders(senders.into());
    let shows_mail = Some(Msg::FilingStatusShowMail);
    assert_eq!(hint(&mut page, file(name), "\u{21b5}"), shows_mail);
}

#[test]
fn the_status_bar_names_the_first_button_of_a_source() {
    for (state, does) in [
        (SourceState::Ready { questions: 0 }, Msg::PageKeyEdit),
        (SourceState::Ready { questions: 2 }, Msg::SortingShowPlan),
        (SourceState::FolderMissing, Msg::SortingRepickFolder),
    ] {
        let mut page = sorting();
        page.state.sorting.as_mut().unwrap().states = vec![state];
        let source = Line::Source(PathBuf::from("/home/anna/Downloads"));
        assert_eq!(hint(&mut page, source, "\u{21b5}"), Some(does));
    }
}

#[test]
fn the_status_bar_names_each_step_of_escape() {
    let mut page = tags();
    let says = |open: &mut Page| hint(open, tag("offen"), "Esc");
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
    let left_back = page.press("shift+tab");
    assert!(
        matches!(left_back.as_slice(), [Action::NextArea { back: true }]),
        "{left_back:?}"
    );
}

/// Run 4 was undone and one of its files stayed: the details offer to keep it and to show it.
fn activity_with_a_file_that_stayed() -> Page {
    let mut runs = runs();
    let undone = &mut runs[1];
    undone.undone = true;
    undone.stayed = vec![undone.moves[0].1.clone()];
    let mut page = activity();
    page.state.activity.as_mut().unwrap().loaded(runs);
    page
}

#[test]
fn enter_goes_into_the_details_of_a_run_and_escape_comes_back() {
    let pane = |page: &Page| page.state.activity.as_ref().unwrap().detail_focus();
    let mut page = activity_with_a_file_that_stayed();
    page.state.go_to(run(4));
    assert!(page.press("enter").is_empty());
    assert_eq!(pane(&page), Some(0));
    assert!(page.press("esc").is_empty());
    assert_eq!(pane(&page), None);
    assert_eq!(page.state.line(), Some(&run(4)));

    let buttons =
        with_ctx(|ctx| ncrs_hermes_ui::view::detail_messages(&page.state, &run(4), &ctx.view));
    let by_key = page.press("enter down enter");
    let by_button = activity_with_a_file_that_stayed().send(buttons[1].clone());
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

    let mut replacing = put_back_question();
    assert!(replacing.press("right right").is_empty());
    assert_eq!(ask(&replacing), Some(2));
    let replaced = replacing.press("enter");
    assert!(matches!(replaced.as_slice(), [Action::ShowError(_)]));
    assert_eq!(ask(&replacing), None);
}

/// The menus, the ring of a question and the lists without a hit.
mod ui_tests {
    use iced::widget::{container, stack, Id};
    use iced::{Element, Length};
    use iced_test::Simulator;
    use ncrs_hermes_ui::{dialogs, page_content, row_menu};
    use ncrs_ui_kit::layout::SETTINGS_WIDE_PAGE_MAX_WIDTH;
    use ncrs_ui_kit::page::test_support::WINDOW;
    use ncrs_ui_kit::row_scroll::FOCUSED_ROW_ID;
    use ncrs_ui_kit::snapshot_support::ReferenceSnapshot as _;

    use super::*;

    fn with_simulator<T>(page: &Page, look: impl FnOnce(&mut Simulator<'_, Message>) -> T) -> T {
        support::with_ctx(Language::German, |ctx| {
            let hermes = &page.state;
            let open = hermes.open_page().unwrap();
            let under = container(page_content(hermes, open, &ctx.view, true))
                .max_width(SETTINGS_WIDE_PAGE_MAX_WIDTH);
            let mut layers: Vec<Element<'_, Message>> = vec![container(under)
                .center_x(Length::Fill)
                .height(Length::Fill)
                .into()];
            layers.extend(row_menu(hermes, &ctx.view));
            let over = dialogs(hermes, &ctx.view).into_iter();
            layers.extend(over.map(|dialog| container(dialog).center(Length::Fill).into()));
            look(&mut Simulator::with_size(
                iced::Settings {
                    default_font: ncrs_ui_kit::APP_FONT,
                    ..iced::Settings::default()
                },
                WINDOW,
                stack(layers),
            ))
        })
    }

    fn picture(page: &Page, name: &str) {
        let matches = with_simulator(page, |simulator| {
            simulator
                .snapshot(&iced::Theme::Dark)
                .unwrap()
                .matches_reference_image(format!("tests/snapshots/{name}.png"))
                .unwrap()
        });
        assert!(matches, "the picture differs from {name}");
    }

    #[test]
    fn the_menu_of_a_row_on_every_page_picture() {
        let names = ["read-errors", "tags", "reports", "rules", "activity"];
        for ((mut page, line), name) in pages().into_iter().zip(names) {
            page.state.go_to(line);
            drop(page.press("menu"));
            // What the page measures once the row is on the screen.
            let row = with_simulator(&page, |simulator| {
                let of_cursor = Id::new(FOCUSED_ROW_ID);
                simulator.find(of_cursor).unwrap().bounds()
            });
            let measured = PageMessage::MenuMeasured(Some(row));
            drop(page.send(Message::List(ListMessage::Page(measured))));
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

fn mail_rule(number: i64) -> ActivityRuleStage {
    ActivityRuleStage {
        rule: RuleId::from_number(number),
        name: format!("rule {number}"),
        mail: RuleMail {
            move_to_folder: None,
            stage: RuleStage::WithOk,
            unchanged_oks: 3,
        },
        account: None,
        filed_mails: 0,
        taken_back: 0,
        automatic_since: None,
        spec: ncrs_index::RuleSpec::default(),
    }
}

fn ask_about(page: &mut Page, number: i64) {
    page.state.automatic.push(AutomaticAsk {
        rule: RuleId::from_number(number),
        oks: 3,
    });
}

fn switch_to(page: &mut Page, view: ActivityView) {
    let switch = ActivityMessage::SwitchView(view);
    drop(page.send(Message::Activity(switch)));
}

fn stages_read(page: &mut Page) {
    let generation = page.state.activity_generation;
    let result = Ok(vec![mail_rule(1), mail_rule(2)]);
    let loaded = ActivityMessage::StagesLoaded { generation, result };
    drop(page.send(Message::Activity(loaded)));
}

#[test]
fn the_journal_stays_while_a_further_question_waits_for_the_rules() {
    let view = |page: &Page| page.state.activity.as_ref().unwrap().view();
    let mut page = activity();
    stages_read(&mut page);
    ask_about(&mut page, 1);
    ask_about(&mut page, 2);
    switch_to(&mut page, ActivityView::Rules);
    switch_to(&mut page, ActivityView::Journal);
    drop(rows_changed(&mut page));
    assert_eq!(view(&page), ActivityView::Journal);
    assert_eq!(asking(&page.state), None);
    drop(page.press("/"));
    drop(rows_changed(&mut page));
    assert_eq!(
        mode(&page),
        KeyMode::Field,
        "an unseen question took the filter"
    );

    drop(page.press("esc"));
    switch_to(&mut page, ActivityView::Rules);
    let second = RuleId::from_number(2);
    assert_eq!(asking(&page.state), Some(Asking::Automatic(second)));
    assert_eq!(page.state.line(), Some(&Line::Stage(second)));
}

#[test]
fn a_question_waits_for_rules_that_arrive_after_the_runs() {
    let mut page = activity();
    switch_to(&mut page, ActivityView::Rules);
    ask_about(&mut page, 2);
    drop(rows_changed(&mut page));
    assert!(page.state.automatic.is_asking());
    stages_read(&mut page);
    assert!(page.state.automatic.is_asking());
    assert_eq!(
        page.state.line(),
        Some(&Line::Stage(RuleId::from_number(2)))
    );
}

#[test]
fn the_menu_of_a_mail_rule_names_no_key_for_editing_it() {
    let mut page = activity();
    stages_read(&mut page);
    switch_to(&mut page, ActivityView::Rules);
    let edit = Message::Activity(ActivityMessage::EditRule(RuleId::from_number(1)));
    let key = with_ctx(|ctx| {
        let lines = board(&page.state, &ctx.view).unwrap().lines;
        lines
            .into_iter()
            .flat_map(|line| line.menu.into_iter().flatten())
            .find(|item| item.message.as_ref() == Some(&edit))
            .map(|item| item.key)
    });
    assert_eq!(key.as_deref(), Some(""));
}

#[test]
fn the_other_view_of_the_activity_starts_without_the_filter() {
    let mut page = activity();
    type_filter(&mut page, "4-1.pdf");
    switch_to(&mut page, ActivityView::Rules);
    assert_eq!(page.state.list.filter(), "");
}

#[test]
fn a_space_after_the_filter_text_changes_nothing() {
    let mut page = activity();
    stages_read(&mut page);
    type_filter(&mut page, "4-1.pdf ");
    assert!(shown(&page).contains(&run(4)));
    switch_to(&mut page, ActivityView::Rules);
    let typed = PageMessage::Typed("rule 1 ".to_owned());
    drop(page.send(Message::List(ListMessage::Page(typed))));
    assert!(shown(&page).contains(&Line::Stage(RuleId::from_number(1))));
}

#[test]
fn the_status_bar_names_folding_only_while_no_filter_holds_the_groups_open() {
    let fold = "\u{2190}/\u{2192}";
    let mut page = tags();
    assert_eq!(hint(&mut page, tag("offen"), fold), Some(Msg::SpaceKeyFold));
    type_filter(&mut page, "o");
    drop(page.press("down enter"));
    assert_eq!(mode(&page), KeyMode::List);
    assert_eq!(hint(&mut page, tag("offen"), fold), None);
}

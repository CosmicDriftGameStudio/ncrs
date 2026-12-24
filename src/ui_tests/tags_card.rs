use super::app_simulator as simulator;
use std::collections::BTreeSet;

use iced::advanced::widget::Id;

use ncrs_index::{Condition, ConditionKind, RuleConditions, RuleId, RuleSpec};

use super::*;
use crate::config::Filing;
use crate::file_list_tags::{TagExceptions, TagGroup};
use crate::messages::{HermesPage, SettingsFeature, SettingsMessage, TagsMessage};
use crate::tags_page::fixtures::loaded_page;
use crate::tags_page::TagsPage;
use crate::tags_work::{TagsFailure, TagsLoaded};
use ncrs_hermes_ui::{Line, ListMessage};
use ncrs_ui_kit::page::keys::PageKey;
use ncrs_ui_kit::row_scroll::{FOCUSED_ROW_ID, PAGE_ID};

fn on_page(message: PageMessage<Line>) -> Message {
    Message::HermesList(ListMessage::Page(message))
}

fn steuer() -> Line {
    Line::Tag(TagGroup::Own, "steuer".to_owned())
}

fn shows(page: TagsPage, label: &str) -> bool {
    simulator(&app_with(page)).find(label).is_ok()
}

fn counted(tags: &[(&str, u64)]) -> Vec<(String, u64)> {
    tags.iter()
        .map(|(tag, count)| ((*tag).to_owned(), *count))
        .collect()
}

/// The tags and counts of the design board.
fn board_page() -> TagsPage {
    let mut page = TagsPage::new(ncrs_index::Kinds::built_in(
        ncrs_index::KindLanguage::English,
    ));
    let mut senders = counted(&[("telekom", 48), ("stadtwerke-musterhausen", 24)]);
    senders.extend((1..=38).map(|n| (format!("absender-{n}"), 1)));
    page.loaded(TagsLoaded {
        tally: ncrs_index::TagTally {
            own: counted(&[("steuer", 23), ("offen", 3), ("privat", 8)]),
            kind: counted(&[("invoice", 412), ("contract", 31), ("notice", 12)]),
            sender: senders,
            recipient: counted(&[("firma-a-gmbh", 9), ("max-muster", 4)]),
            year: counted(&[
                ("2026", 40),
                ("2025", 61),
                ("2024", 58),
                ("2023", 44),
                ("2022", 30),
                ("2021", 12),
            ]),
        },
        exceptions: TagExceptions::from([((TagGroup::Kind, "notice".to_owned()), false)]),
    });
    page
}

/// The page with the senders open.
fn app_with(page: TagsPage) -> App {
    App::with_tags(page).with_tag_group_open(TagGroup::Sender)
}

fn renaming() -> TagsPage {
    let mut page = board_page();
    page.start_rename("steuer".to_owned());
    page
}

fn refused_delete() -> TagsPage {
    let mut page = board_page();
    page.ask_delete("steuer".to_owned());
    assert_eq!(page.begin_delete().as_deref(), Some("steuer"));
    page.failed(TagsFailure::InUse(vec![(
        RuleId::unused_in(&[]),
        RuleSpec {
            name: None,
            conditions: RuleConditions::all_of(vec![Condition::new(
                ConditionKind::Sender,
                "Company A",
            )]),
            extract_number: None,
            extract_date: None,
            extract_amount: None,
            kind: Some("Invoice".to_owned()),
            tags: BTreeSet::from(["steuer".to_owned()]),
            filing_pattern: "{year}/{sender}".to_owned(),
            confirmed: true,
            enabled: true,
        },
    )]));
    page
}

#[test]
fn the_page_shows_the_switch_and_the_tags() {
    for label in [
        "Tags",
        "Show tags",
        "At most 3 per file, then “+1”. Applies to both file lists.",
        "HERMES",
        "steuer",
        "invoice",
        "… and 38 more",
    ] {
        assert!(shows(board_page(), label), "{label}");
    }
}

#[test]
fn the_german_page_uses_the_plain_words() {
    let app = app_with(board_page()).in_language(Language::German);
    let mut sim = simulator(&app);
    for label in [
        "Schlagworte",
        "Schlagwort suchen",
        "HERMES",
        "… und 38 weitere",
    ] {
        assert!(sim.find(label).is_ok(), "{label}");
    }
}

#[test]
fn a_search_that_finds_nothing_says_so() {
    let mut app = App::with_tags(loaded_page());
    let _ = app.update(on_page(PageMessage::Typed("nothing like it".to_owned())));
    simulator(&app)
        .find("No tag matches \"nothing like it\". Without the filter you see all of them again.")
        .unwrap();
}

#[test]
fn the_button_of_the_remove_question_removes_the_tag() {
    let mut asking = loaded_page();
    asking.ask_delete("steuer".to_owned());
    let app = App::with_tags(asking);
    let mut sim = simulator(&app);
    sim.click(button_repeating_the_title("Remove tag"))
        .expect("the confirm button");
    assert!(sim
        .into_messages()
        .any(|message| matches!(message, Message::Tags(TagsMessage::ConfirmDelete))));
}

#[test]
fn the_delete_question_has_its_button_and_a_refused_delete_names_the_rules() {
    assert!(renaming().is_editing());
    let mut asking = loaded_page();
    asking.ask_delete("steuer".to_owned());
    assert!(shows(asking, "Remove tag"));
    for label in [
        "‘steuer’ is used by 1 rule, so it cannot be removed.",
        "Open rules",
        "Take out of the rule and remove…",
        "Click a rule name to open that rule. “Year” means one folder per year of the document.",
    ] {
        assert!(shows(refused_delete(), label), "{label}");
    }
}

#[test]
fn the_release_question_shows_the_rule_before_and_after() {
    let mut asking = refused_delete();
    asking.ask_release("steuer".to_owned());
    let app = App::with_tags(asking);
    let mut sim = simulator(&app);
    sim.click(button_repeating_the_title("Take out of rules and remove"))
        .expect("the confirm button");
    assert!(sim
        .into_messages()
        .any(|message| matches!(message, Message::Tags(TagsMessage::ConfirmRelease))));
}

#[test]
fn the_buttons_of_the_box_open_the_rules_or_ask_to_release() {
    let app = App::with_tags(refused_delete());
    let mut sim = simulator(&app);
    sim.click("Open rules").expect("the button");
    sim.click("Take out of the rule and remove…")
        .expect("the button");
    let messages: Vec<_> = sim.into_messages().map(without_focus).collect();
    let sent = |wanted: TagsMessage| messages.contains(&Message::Tags(wanted));
    assert!(
        sent(TagsMessage::OpenRules("steuer".to_owned())),
        "{messages:?}"
    );
    assert!(
        sent(TagsMessage::AskRelease("steuer".to_owned())),
        "{messages:?}"
    );
}

#[test]
fn a_sidebar_click_opens_the_page_and_closes_the_other() {
    let mut app = App::with_saved_queries(crate::saved_queries::fixtures::loaded_list());
    let _ = app.update(Message::HermesPage(HermesPage::Tags));
    assert!(app.saved_queries_for_test().is_none());
    assert!(app.tags_for_test().is_some());
}

#[test]
fn escape_closes_the_dialog_first_and_then_the_settings() {
    let mut app = App::with_tags(renaming());
    let _ = app.update(Message::Settings(SettingsMessage::Close));
    assert!(app
        .tags_for_test()
        .is_some_and(|page| page.step().is_none()));
    assert!(app.open_hermes_page().is_some());
    let _ = app.update(Message::Settings(SettingsMessage::Close));
    assert!(app.open_hermes_page().is_none());
}

#[test]
fn escape_closes_the_box_of_a_tag_in_use_before_the_settings() {
    let mut app = App::with_tags(refused_delete());
    let _ = app.update(Message::Settings(SettingsMessage::Close));
    assert!(app.tags_for_test().is_some_and(|page| !page.shows_in_use()));
    assert!(app.open_hermes_page().is_some());
}

#[test]
fn the_work_done_sets_the_exceptions_the_file_list_follows() {
    let mut app = App::with_tags(loaded_page());
    let generation = app.tags_generation_for_test();
    let loaded = |exceptions: TagExceptions| TagsLoaded {
        exceptions,
        ..TagsLoaded::default()
    };
    let _ = app.update(Message::Tags(TagsMessage::Done {
        generation: generation.wrapping_add(1),
        result: Ok(loaded(TagExceptions::from([(
            (TagGroup::Own, "old".to_owned()),
            true,
        )]))),
    }));
    assert!(app.tag_exceptions_for_test().is_empty(), "a stale answer");

    let _ = app.update(Message::Tags(TagsMessage::Done {
        generation,
        result: Ok(loaded(TagExceptions::from([(
            (TagGroup::Own, "steuer".to_owned()),
            false,
        )]))),
    }));
    assert_eq!(
        app.tag_exceptions_for_test(),
        &TagExceptions::from([((TagGroup::Own, "steuer".to_owned()), false)])
    );
}

#[test]
fn the_settings_button_shows_the_tags_page_in_the_same_settings() {
    let mut app = App::with_settings_open(SettingsFeature::Look, Filing::default());
    let _ = app.update(Message::Settings(SettingsMessage::ChooseFileListTags));
    assert!(app.tags_for_test().is_some());
    assert_eq!(app.open_hermes_page(), Some(HermesPage::Tags));
    assert!(app.settings_for_test().is_some());
}

#[test]
fn the_look_page_has_the_switch_and_not_the_removed_ones() {
    let app = App::with_settings_open(SettingsFeature::Look, Filing::default());
    let mut sim = simulator(&app);
    assert!(sim.find("Show tags").is_ok(), "the switch");
    assert!(sim.find("Tags in the file list").is_err(), "removed row");
    assert!(sim.find("Which tags?").is_err(), "removed group");
    assert!(sim.find("Only show these").is_err(), "removed row");
}

fn matches_snapshot(page: TagsPage, name: &str) {
    app_matches_snapshot(app_with(page), name);
}

fn app_matches_snapshot(app: App, name: &str) {
    let language = if name.ends_with("_de") {
        Language::German
    } else {
        Language::English
    };
    let translated = app.in_language(language);
    let matches = simulator(&translated)
        .snapshot(&iced::Theme::Dark)
        .unwrap()
        .matches_reference_image(format!("tests/snapshots/{name}.png"))
        .expect("snapshot comparison");
    assert!(
        matches,
        "the view does not match tests/snapshots/{name}.png"
    );
}

#[test]
fn the_view_matches_its_snapshots() {
    for suffix in ["en", "de"] {
        matches_snapshot(board_page(), &format!("hermes_tags_{suffix}"));
        matches_snapshot(renaming(), &format!("hermes_tags_rename_{suffix}"));
        matches_snapshot(refused_delete(), &format!("hermes_tags_in_use_{suffix}"));
    }
}

#[test]
fn the_open_menu_shows_its_entries_in_full() {
    let mut app = app_with(board_page());
    let _ = app.update(on_page(PageMessage::MenuAt(steuer())));
    // Measured as the page does it: from its own top, below the bar of the tabs.
    let bounds = |id| {
        let found = simulator(&app).find(Id::new(id));
        found.expect("the page and the row of the menu").bounds()
    };
    let (page, in_window) = (bounds(PAGE_ID), bounds(FOCUSED_ROW_ID));
    let row = iced::Rectangle {
        y: in_window.y - page.y,
        ..in_window
    };
    let _ = app.update(on_page(PageMessage::MenuMeasured(Some(row))));
    app_matches_snapshot(app, "menu_open_tags_de");
}

#[test]
fn a_right_click_on_the_cells_of_an_own_tag_opens_its_menu() {
    let app = app_with(board_page());
    let mut sim = simulator(&app);
    sim.point_at(iced::Point::new(750.0, 250.0));
    sim.simulate([iced::Event::Mouse(iced::mouse::Event::ButtonPressed(
        iced::mouse::Button::Right,
    ))]);
    let wanted = on_page(PageMessage::MenuAt(steuer()));
    let messages: Vec<_> = sim.into_messages().collect();
    assert!(messages.contains(&wanted), "{messages:?}");
}

#[test]
fn an_option_tap_opens_the_menu_of_the_own_tag_the_keyboard_is_on() {
    let mut app = app_with(board_page());
    assert!(!app.tags_menu_is_open_for_test());
    let _ = app.update(on_page(PageMessage::Pressed(steuer())));
    let _ = app.update(on_page(PageMessage::Key(PageKey::Menu)));
    assert!(app.tags_menu_is_open_for_test());
    let _ = app.update(on_page(PageMessage::Key(PageKey::Menu)));
    assert!(!app.tags_menu_is_open_for_test(), "a second tap shuts it");
}

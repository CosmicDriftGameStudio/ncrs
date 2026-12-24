//! The search with the keyboard only: real key presses, and what they ask of the app.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use ncrs_i18n::{Language, Msg};
use ncrs_ui_kit::layout;
use ncrs_ui_kit::page::keys::KeyMode;
use ncrs_ui_kit::page::test_support::Rig;

use super::*;
use crate::engine::{SearchError, SearchEvent, SearchTotals};
use crate::filters::FacetValue;
use crate::keys::{search_key, SearchKey, SearchKeyFacts};

type SearchRig = Rig<Search, Ctx, SearchMessage, Action>;

/// As the app does it: the keymap names the menu key.
fn message_of(search: &Search, _ctx: &Ctx, key: &Key, held: Modifiers) -> Option<SearchMessage> {
    if *key == Key::Named(Named::ContextMenu) {
        return Some(SearchMessage::Key(PageKey::Menu));
    }
    match search_key(search.key_mode(), key, held, SearchKeyFacts::default())? {
        SearchKey::Message(message) => Some(message),
        SearchKey::Bound => None,
    }
}

fn rig_of(search: Search) -> SearchRig {
    Rig {
        state: search,
        ctx: ctx(false),
        key: message_of,
        update: |open, message, ctx| send(open, message, ctx).into_iter().collect(),
        answers: |_| None,
    }
}

fn file(name: &str) -> SearchEvent {
    SearchEvent::File {
        path: std::path::PathBuf::from(format!("/root/{name}")),
        lines: Vec::new(),
        size: 0,
        modified: None,
    }
}

fn finished() -> SearchEvent {
    SearchEvent::Finished(SearchTotals {
        scanned: 40,
        files: 0,
        folders: 0,
        matches: 0,
        skipped: 0,
        truncated: false,
    })
}

fn shown(rig: &SearchRig) -> &SearchView {
    view(&rig.state)
}

fn shown_mut(rig: &mut SearchRig) -> &mut SearchView {
    rig.state.view.as_mut().unwrap()
}

/// A batch of the search that runs now.
fn arrive(rig: &mut SearchRig, names: &[&str]) {
    let generation = shown(rig).generation;
    let events = names.iter().map(|name| file(name)).collect();
    rig.send(SearchMessage::Events { generation, events });
}

fn finish(rig: &mut SearchRig) {
    let generation = shown(rig).generation;
    rig.send(SearchMessage::Events {
        generation,
        events: vec![finished()],
    });
}

/// A finished search for "rent" that found `names`; the names have the keyboard.
fn with_files(names: &[&str]) -> SearchRig {
    let mut search = open_search(&std::env::temp_dir());
    let shown = search.view.as_mut().unwrap();
    shown.names = "rent".to_owned();
    shown.begin(1);
    search.generation = 1;
    let mut rig = rig_of(search);
    arrive(&mut rig, names);
    finish(&mut rig);
    rig
}

fn with_filters(rig: &mut SearchRig) {
    shown_mut(rig).filters = Some(SearchFilters::new(Arc::default()));
}

fn cursor_name(rig: &SearchRig) -> Option<String> {
    let (path, _) = shown(rig).cursor_target()?;
    Some(path.file_name()?.to_str()?.to_owned())
}

/// The files changed under the hits: the same question is asked again.
fn restart(rig: &mut SearchRig) {
    drop(rig.state.restart(&rig.ctx));
    assert!(shown(rig).running);
}

#[test]
fn enter_in_a_field_goes_to_the_hits_and_only_enter_there_opens_one() {
    let mut rig = with_files(&["a", "b"]);

    assert!(rig.press("enter").is_empty());
    assert_eq!(shown(&rig).focused, SearchField::List);
    assert_eq!(rig.press("enter"), [Action::ActivateCursor]);
}

#[test]
fn enter_sent_by_a_field_the_mouse_went_to_opens_nothing() {
    let mut rig = with_files(&["a"]);
    rig.press("enter");

    assert!(rig.send(SearchMessage::ToList).is_empty());
}

#[test]
fn enter_on_a_missing_folder_stays_there_until_the_folder_exists() {
    let home = tempfile::tempdir().unwrap();
    let late = home.path().join("late");
    let mut rig = with_files(&["a"]);
    rig.press("tab");
    rig.send(SearchMessage::FolderChanged(late.display().to_string()));
    assert!(shown(&rig).folder_missing);

    assert!(rig.press("enter").is_empty());
    assert_eq!(shown(&rig).focused, SearchField::Folder);

    std::fs::create_dir(&late).unwrap();
    assert!(rig.press("enter").is_empty());
    assert_eq!(shown(&rig).focused, SearchField::List);
    assert_eq!(shown(&rig).root, late);
}

#[test]
fn escape_goes_to_the_hits_then_folds_the_filters_then_closes() {
    let mut rig = with_files(&["a"]);
    with_filters(&mut rig);
    rig.send(SearchMessage::ToggleMore);
    assert_eq!(shown(&rig).focused, SearchField::Exclude);

    assert!(rig.press("esc").is_empty());
    assert_eq!(shown(&rig).focused, SearchField::List);
    assert!(shown(&rig).more_is_open());

    assert!(rig.press("esc").is_empty());
    assert!(!shown(&rig).more_is_open());
    assert_eq!(shown(&rig).focused, SearchField::List);

    assert_eq!(rig.press("esc"), [Action::Close]);
    assert_eq!(shown(&rig).names, "rent");
    assert_eq!(shown(&rig).query, "");
}

/// The stops `chord` walks from the focused one, until it leaves for the other panel.
fn walk(rig: &mut SearchRig, chord: &str) -> Vec<SearchField> {
    let mut stops = Vec::new();
    for _ in 0..10 {
        match rig.press(chord).as_slice() {
            [] => stops.push(shown(rig).focused),
            [Action::SwitchPanel] => {
                assert_eq!(shown(rig).focused, SearchField::List);
                return stops;
            }
            other => panic!("{other:?}"),
        }
    }
    panic!("the walk never leaves: {stops:?}");
}

#[test]
fn tab_walks_every_stop_and_then_goes_to_the_other_panel() {
    use SearchField::{Exclude, Folder, List, Names, Origin as OriginStop, Query};

    let mut rig = with_files(&["a"]);
    assert_eq!(walk(&mut rig, "tab"), [Folder, Exclude, List]);
    assert_eq!(walk(&mut rig, "shift+tab"), [Exclude, Folder, Names]);

    with_filters(&mut rig);
    shown_mut(&mut rig).in_files = true;
    shown_mut(&mut rig).focused = Names;
    assert_eq!(walk(&mut rig, "tab"), [Folder, Query, OriginStop, List]);

    shown_mut(&mut rig).more_requested = true;
    assert_eq!(
        walk(&mut rig, "shift+tab"),
        [Exclude, OriginStop, Query, Folder, Names]
    );
}

#[test]
fn tab_skips_the_folder_of_a_server_which_is_no_field() {
    use SearchField::{Exclude, List, Names};

    let mut rig = with_files(&["a"]);
    rig.ctx = ctx(true);

    assert_eq!(walk(&mut rig, "tab"), [Exclude, List]);
    assert_eq!(walk(&mut rig, "shift+tab"), [Exclude, Names]);
}

#[test]
fn emptying_exclude_keeps_its_field_open() {
    let mut rig = with_files(&["a"]);
    with_filters(&mut rig);
    shown_mut(&mut rig).exclude = "x".to_owned();
    assert!(shown(&rig).more_is_open());

    rig.send(SearchMessage::ExcludeChanged(String::new()));

    assert!(shown(&rig).more_is_open());
    assert_eq!(shown(&rig).focused, SearchField::Exclude);
}

#[test]
fn the_search_key_goes_from_the_hits_to_the_words_and_leaves_them_alone() {
    for chord in ["/", "cmd+f"] {
        let mut rig = with_files(&["a"]);
        rig.press("enter");
        assert!(rig.press(chord).is_empty());
        assert_eq!(shown(&rig).focused, SearchField::Names);

        shown_mut(&mut rig).in_files = true;
        shown_mut(&mut rig).query = "deposit".to_owned();
        rig.press("esc");
        assert!(rig.press(chord).is_empty());
        assert_eq!(shown(&rig).focused, SearchField::Query);
        assert_eq!(shown(&rig).names, "rent");
        assert_eq!(shown(&rig).query, "deposit");
    }
}

#[test]
fn a_letter_typed_on_the_hits_goes_on_in_the_field_of_the_words() {
    let mut rig = with_files(&["a"]);
    shown_mut(&mut rig).in_files = true;
    rig.press("esc");

    rig.send(SearchMessage::AppendToQuery("x".to_owned()));

    assert_eq!(shown(&rig).focused, SearchField::Query);
    assert_eq!(shown(&rig).query, "x");
    assert_eq!(shown(&rig).names, "rent");
}

#[test]
fn the_menu_key_opens_the_file_menu_on_a_file_only() {
    let mut files = with_files(&["a"]);
    files.press("enter");
    assert_eq!(files.press("menu"), [Action::OpenMenuAtCursor]);

    let mut mails = rig_of(search_with_mails(Origin::Mails));
    mails.press("enter");
    assert!(mails.press("menu").is_empty());
}

#[test]
fn on_the_origin_no_key_marks_a_file_or_opens_its_menu() {
    let mut rig = with_files(&["a", "b"]);
    shown_mut(&mut rig).focused = SearchField::Origin;

    assert!(rig.press("space shift+down menu").is_empty());
    for message in [
        SearchMessage::Key(PageKey::MarkAll),
        SearchMessage::ToggleTag,
        SearchMessage::TagMove(1),
        SearchMessage::TagAll,
    ] {
        assert!(rig.send(message).is_empty());
    }

    assert!(shown(&rig).tagged.is_empty());
    let moved = cursor_name(&rig);
    assert_eq!(moved.as_deref(), Some("b"), "Shift+Down moves like Down");
}

#[test]
fn the_menu_opens_below_the_cursor_row() {
    let numbered: Vec<String> = (0..200).map(|number| format!("{number:03}")).collect();
    let names: Vec<&str> = numbered.iter().map(String::as_str).collect();
    let mut rig = with_files(&names);
    let anchor = |current: &SearchRig| current.state.cursor_row_anchor(300.0, 20.0).unwrap();
    let height = shown(&rig).row_height();
    rig.press("enter home");
    let first = anchor(&rig);
    let header = layout::search_header_height(false, false, layout::SearchMore::Folded);
    assert_eq!(
        first,
        layout::cursor_row_anchor(300.0, 0, height, 20.0 + header)
    );

    rig.press("down");
    assert_eq!(anchor(&rig).y, first.y + height);

    rig.press("end");
    assert!(shown(&rig).scroll_offset > 0);
    let last_in_view = (rig.state.rows - 1) as f32;
    assert_eq!(anchor(&rig).y, first.y + last_in_view * height);

    with_filters(&mut rig);
    let more = layout::search_header_height(true, false, layout::SearchMore::Folded) - header;
    rig.press("home");
    assert_eq!(anchor(&rig).y, first.y + more);
}

#[test]
fn the_same_question_brings_the_cursor_back_to_its_file() {
    let mut rig = with_files(&["b", "c", "d"]);
    rig.press("enter down");
    assert_eq!(cursor_name(&rig).as_deref(), Some("c"));

    restart(&mut rig);
    arrive(&mut rig, &["d", "e"]);
    assert_eq!(shown(&rig).cursor, Some(1), "not found yet: its row number");
    arrive(&mut rig, &["a", "a2", "b", "c"]);
    assert_eq!(cursor_name(&rig).as_deref(), Some("c"));
    finish(&mut rig);

    assert_eq!(cursor_name(&rig).as_deref(), Some("c"));
    assert_eq!(shown(&rig).cursor, Some(3));
}

#[test]
fn the_menu_opened_while_the_search_runs_again_keeps_its_file() {
    let mut rig = with_files(&["b", "c"]);
    rig.press("enter down");
    restart(&mut rig);
    arrive(&mut rig, &["d"]);
    rig.press("menu");
    arrive(&mut rig, &["a", "c"]);
    assert_eq!(cursor_name(&rig).as_deref(), Some("d"));
}

#[test]
fn a_file_that_is_gone_leaves_the_cursor_on_its_row_number() {
    let mut rig = with_files(&["a", "b", "c", "d"]);
    rig.press("enter down");

    restart(&mut rig);
    arrive(&mut rig, &["a", "c", "d"]);
    finish(&mut rig);
    assert_eq!(cursor_name(&rig).as_deref(), Some("c"));

    rig.press("end");
    restart(&mut rig);
    arrive(&mut rig, &["a", "c"]);
    finish(&mut rig);
    assert_eq!(cursor_name(&rig).as_deref(), Some("c"), "the last row left");

    restart(&mut rig);
    finish(&mut rig);
    assert_eq!(shown(&rig).cursor, None);
}

#[test]
fn another_question_starts_at_the_first_row() {
    let mut rig = with_files(&["a", "b", "c"]);
    rig.press("enter end");

    rig.send(SearchMessage::NamesChanged("other".to_owned()));
    let generation = shown(&rig).generation;
    rig.send(SearchMessage::Debounced(generation));
    arrive(&mut rig, &["a", "b", "c"]);
    finish(&mut rig);

    assert_eq!(shown(&rig).cursor, Some(0));
}

#[test]
fn a_cursor_moved_while_the_search_runs_stays_where_it_was_put() {
    let mut rig = with_files(&["a", "b", "c"]);
    rig.press("enter end");

    restart(&mut rig);
    arrive(&mut rig, &["a", "b"]);
    rig.press("home");
    arrive(&mut rig, &["c"]);
    finish(&mut rig);

    assert_eq!(cursor_name(&rig).as_deref(), Some("a"));
}

#[test]
fn enter_on_the_box_of_an_empty_result_presses_its_green_button() {
    let mut pattern = with_files(&[]);
    let broken = shown_mut(&mut pattern);
    broken.regex = true;
    broken.error = Some(SearchError::Regex("unclosed group".to_owned()));
    assert!(pattern.press("enter enter").is_empty());
    assert!(!shown(&pattern).regex);
    assert_eq!(shown(&pattern).focused, SearchField::List);

    let mut filtered = with_files(&[]);
    with_filters(&mut filtered);
    let narrowed = shown_mut(&mut filtered);
    if let Some(filters) = narrowed.filters.as_mut() {
        filters.toggle(FacetValue::Year(2025));
    }
    narrowed.mirror_index(10);
    assert!(narrowed.is_filtered());
    assert!(filtered.press("enter enter").is_empty());
    assert!(!shown(&filtered).is_filtered());
    assert_eq!(shown(&filtered).focused, SearchField::List);
}

#[test]
fn enter_on_an_empty_result_without_a_button_does_nothing() {
    let mut rig = with_files(&[]);

    assert!(rig.press("enter enter").is_empty());
}

#[test]
fn enter_opens_a_mail_listed_next_to_a_pattern_that_does_not_compile() {
    let mut rig = rig_of(search_with_mails(Origin::All));
    let broken = shown_mut(&mut rig);
    broken.regex = true;
    broken.error = Some(SearchError::Regex("unclosed group".to_owned()));

    let offered = |shown: Msg| named(&rig).iter().any(|(_, does)| *does == shown);
    assert!(!offered(Msg::SearchKeyToButtons));
    assert!(offered(Msg::SpaceKeyChoose), "the mails can be walked");

    let mail = ncrs_index::DocumentId::from_number(5);
    assert_eq!(rig.press("enter enter"), [Action::ShowMail(mail)]);
    assert!(shown(&rig).regex);
}

#[test]
fn the_bar_names_enter_on_an_empty_result_with_a_green_button() {
    let lang = Language::English;
    let with_enter = |does| {
        keys(&[
            ("\u{21b5}", does),
            ("/", Msg::SpaceKeySearch),
            (lang.text(Msg::SpaceKeyNameTab), Msg::MailViewHintOtherPanel),
            (
                lang.text(Msg::SpaceKeyNameEscape),
                Msg::SplitterEscapeCloses,
            ),
        ])
    };
    let mut pattern = with_files(&[]);
    let broken = shown_mut(&mut pattern);
    broken.regex = true;
    broken.error = Some(SearchError::Regex("unclosed group".to_owned()));
    pattern.press("enter");
    assert_eq!(named(&pattern), with_enter(Msg::SearchEmptyRegexOff));

    let mut filtered = with_files(&[]);
    with_filters(&mut filtered);
    let narrowed = shown_mut(&mut filtered);
    if let Some(filters) = narrowed.filters.as_mut() {
        filters.toggle(FacetValue::Year(2025));
    }
    narrowed.mirror_index(10);
    filtered.press("enter");
    assert_eq!(named(&filtered), with_enter(Msg::SearchRemoveFilters));
}

fn named(rig: &SearchRig) -> Vec<(String, Msg)> {
    rig.state.status_keys(Language::English)
}

fn keys(pairs: &[(&str, Msg)]) -> Vec<(String, Msg)> {
    pairs
        .iter()
        .map(|(key, does)| ((*key).to_owned(), *does))
        .collect()
}

#[test]
fn the_bar_names_only_the_keys_that_work_where_the_keyboard_is() {
    let lang = Language::English;
    let tab = lang.text(Msg::SpaceKeyNameTab);
    let escape = lang.text(Msg::SpaceKeyNameEscape);
    let mut rig = with_files(&["a"]);
    with_filters(&mut rig);

    assert_eq!(rig.state.key_mode(), KeyMode::Field);
    assert_eq!(
        named(&rig),
        keys(&[
            ("\u{2191}\u{2193}", Msg::SpaceKeyChoose),
            ("\u{21b5}", Msg::SettingsKeyHandleBack),
            (tab, Msg::SpaceKeyNextArea),
            (escape, Msg::SpaceKeyBack),
        ])
    );

    rig.press("tab tab");
    assert_eq!(shown(&rig).focused, SearchField::Origin);
    assert_eq!(rig.state.key_mode(), KeyMode::List);
    assert_eq!(
        named(&rig),
        keys(&[
            ("\u{2190}\u{2192}", Msg::SpaceKeyChoose),
            ("\u{21b5}", Msg::SettingsKeyHandleBack),
            (tab, Msg::SpaceKeyNextArea),
            (escape, Msg::SpaceKeyBack),
        ])
    );

    rig.press("enter");
    let on_a_file = |leaves| {
        keys(&[
            (lang.text(Msg::MailViewHintSpaceKey), Msg::MailViewHintMark),
            ("\u{21b5}", Msg::SearchHintShowInOther),
            ("/", Msg::SpaceKeySearch),
            (ncrs_ui_kit::format::menu_key_label(), Msg::MailViewHintMenu),
            (tab, Msg::MailViewHintOtherPanel),
            (escape, leaves),
        ])
    };
    assert_eq!(named(&rig), on_a_file(Msg::SplitterEscapeCloses));
    shown_mut(&mut rig).more_requested = true;
    assert_eq!(named(&rig), on_a_file(Msg::SpaceKeyBack));

    let mut mails = rig_of(search_with_mails(Origin::Mails));
    mails.press("enter");
    assert_eq!(
        named(&mails),
        keys(&[
            ("\u{21b5}", Msg::SearchHintShowInOther),
            ("/", Msg::SpaceKeySearch),
            (tab, Msg::MailViewHintOtherPanel),
            (escape, Msg::SplitterEscapeCloses),
        ])
    );

    let mut nothing = rig_of(open_search(&std::env::temp_dir()));
    nothing.press("enter");
    assert_eq!(
        named(&nothing),
        keys(&[
            ("/", Msg::SpaceKeySearch),
            (tab, Msg::MailViewHintOtherPanel),
            (escape, Msg::SplitterEscapeCloses),
        ])
    );
}

#[test]
fn the_bar_offers_no_list_while_nothing_was_found() {
    let lang = Language::English;
    let tab = (lang.text(Msg::SpaceKeyNameTab), Msg::SpaceKeyNextArea);
    let escape = (lang.text(Msg::SpaceKeyNameEscape), Msg::SpaceKeyBack);
    let mut rig = with_files(&[]);
    assert!(shown(&rig).is_empty_result());
    assert_eq!(rig.state.key_mode(), KeyMode::Field);
    assert_eq!(named(&rig), keys(&[tab, escape]));

    shown_mut(&mut rig).error = Some(crate::engine::SearchError::Regex("error: bad".into()));
    let to_buttons = ("\u{21b5}", Msg::SearchKeyToButtons);
    assert_eq!(named(&rig), keys(&[to_buttons, tab, escape]));
}

#[test]
fn the_menu_of_a_file_stays_with_it_when_a_hit_comes_in_above() {
    let mut rig = with_files(&["m.txt"]);
    rig.press("enter menu");
    shown_mut(&mut rig).apply_event(crate::engine::SearchEvent::File {
        path: std::path::PathBuf::from("/root/a.txt"),
        lines: Vec::new(),
        size: 0,
        modified: None,
    });
    let (path, _) = shown(&rig).cursor_target().unwrap();
    assert!(path.ends_with("m.txt"), "{path:?}");
}

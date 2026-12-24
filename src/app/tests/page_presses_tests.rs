//! Whole presses on the pages of the key table: what the app has done once their messages ran.

use iced::advanced::widget::operation::{Focusable, Outcome};
use iced::advanced::widget::Id;
use iced::{Rectangle, Task};
use iced_test::futures::futures::StreamExt as _;
use iced_test::runtime::{task, Action};
use ncrs_hermes_ui::ui::target_dialog::{FOLDER_FIELD_ID, NAME_FIELD_ID};
use ncrs_settings::focus::Focus;
use ncrs_ui_kit::credential_dialog::CREDENTIAL_ID;
use ncrs_ui_kit::page::keys::{KeyMode, PageKey, Step};
use ncrs_ui_kit::page::list_page::FILTER_ID;
use ncrs_viewer::load::{Doc, Loaded};

use super::*;
use crate::messages::SettingsFeature;

const LEFT: PanelSide = PanelSide::Left;

fn page(name: &str) -> App {
    let found = page_keys_fixtures::PAGES
        .iter()
        .find(|(own, _)| *own == name);
    found.unwrap_or_else(|| panic!("no page {name}")).1()
}

/// Runs what a press or a tap sent; exactly one message may come out.
fn deliver(app: &mut App, mut sent: Vec<Message>) -> Task<Message> {
    assert_eq!(sent.len(), 1, "{sent:?}");
    app.update(sent.remove(0))
}

fn tap(app: &mut App) {
    app.publish_key_state();
    let sent = option_tap(app);
    drop(deliver(app, sent));
}

fn pressed(app: &mut App, key: Key, modifiers: Modifiers) -> Vec<Message> {
    app.publish_key_state();
    let press = Press {
        label: String::new(),
        key,
        modifiers,
    };
    ignored_key(app, &press)
}

fn press(app: &mut App, named: Named) {
    let sent = pressed(app, Key::Named(named), Modifiers::empty());
    drop(deliver(app, sent));
}

fn command(app: &mut App, key: Key) -> Vec<Message> {
    pressed(app, key, Modifiers::COMMAND)
}

struct Field {
    id: &'static str,
    focused: bool,
}

impl Focusable for Field {
    fn is_focused(&self) -> bool {
        self.focused
    }

    fn focus(&mut self) {
        self.focused = true;
    }

    fn unfocus(&mut self) {
        self.focused = false;
    }
}

/// The field with the keyboard after the widget operations of `task` ran over `ids`, of which the
/// first had it before.
async fn focused_after(task: Task<Message>, ids: &[&'static str]) -> Vec<&'static str> {
    let mut fields: Vec<Field> = ids
        .iter()
        .enumerate()
        .map(|(place, id)| Field {
            id,
            focused: place == 0,
        })
        .collect();
    let mut actions = task::into_stream(task).expect("Tab moves the keyboard");
    while let Some(action) = actions.next().await {
        let Action::Widget(first) = action else {
            continue;
        };
        let mut next = Some(first);
        while let Some(mut operation) = next.take() {
            for field in &mut fields {
                let id = Id::new(field.id);
                operation.focusable(Some(&id), Rectangle::default(), field);
            }
            if let Outcome::Chain(chained) = operation.finish() {
                next = Some(chained);
            }
        }
    }
    let focused = fields.iter().filter(|field| field.focused);
    focused.map(|field| field.id).collect()
}

fn tab_with_a_field_focused() -> Message {
    Message::TabInPageAnswered {
        backward: false,
        field_focused: true,
    }
}

/// The question for a password, as the broker of git sends it for `job`.
fn login_asked(job: u64) -> Message {
    Message::GitAsked(ncrs_git::askpass::AskRequest {
        id: 1,
        job,
        prompt: "Password: ".to_owned(),
        kind: ncrs_git::askpass::PromptKind::Secret,
    })
}

const FILTER_THEN_PASSWORD: [&str; 2] = [FILTER_ID, CREDENTIAL_ID];

#[tokio::test]
async fn a_login_question_of_git_gets_the_keyboard_only_in_the_shown_tab() {
    for (shown_tab, has_keyboard) in [(None, CREDENTIAL_ID), (Some(ShownTab::Notes), FILTER_ID)] {
        let mut app = page("Git, filter");
        let tab = app.shown_git_tab().unwrap();
        app.shown_tab = shown_tab.unwrap_or(app.shown_tab);
        let job = app.git_tabs.get(tab).unwrap().job_token.0;
        let asked = app.update(login_asked(job));
        let focused = focused_after(asked, &FILTER_THEN_PASSWORD).await;
        assert_eq!(focused, [has_keyboard]);
        assert!(app.git_tabs.get(tab).unwrap().actions.dialog.is_some());
    }
}

#[tokio::test]
async fn a_login_question_of_the_repos_gets_the_keyboard_only_on_the_shown_page() {
    for (shown_tab, has_keyboard) in [(None, CREDENTIAL_ID), (Some(ShownTab::Notes), FILTER_ID)] {
        let mut app = page("Repos, filter");
        app.shown_tab = shown_tab.unwrap_or(app.shown_tab);
        let job = app.repos.as_ref().unwrap().job;
        let asked = app.update(login_asked(job));
        let focused = focused_after(asked, &FILTER_THEN_PASSWORD).await;
        assert_eq!(focused, [has_keyboard]);
        assert!(app.repos.as_ref().unwrap().credential.is_some());
    }
}

#[tokio::test]
async fn a_second_tap_of_option_shuts_the_menu_of_a_file() {
    let mut app = App::with_fixed_panels();
    app.panel_mut(LEFT).selected = 2;
    tap(&mut app);
    assert!(app.context_menu_is_open());
    tap(&mut app);
    assert!(!app.context_menu_is_open());
    assert_eq!(app.panel(LEFT).selected, 2);
}

#[tokio::test]
async fn a_second_tap_of_option_shuts_the_menu_of_a_search_hit() {
    let mut app = page("search, hits");
    tap(&mut app);
    assert!(app.context_menu_is_open());
    tap(&mut app);
    assert!(!app.context_menu_is_open());
    assert!(app.search_has_keys());
}

#[tokio::test]
async fn rename_from_the_notes_menu_waits_for_the_full_version() {
    use ncrs_store::Entitlement;

    for (entitlement, renames) in [
        (Entitlement::Unrestricted, true),
        (Entitlement::Expired, false),
    ] {
        let mut app = page("notes, tree");
        app.store.set_entitlement(entitlement);
        tap(&mut app);
        assert_eq!(app.notes.key_mode(), KeyMode::Menu);
        press(&mut app, Named::Enter);
        assert_eq!(app.notes.dialog.is_some(), renames);
        assert_eq!(app.store.locked_dialog().is_none(), renames);
    }
}

#[tokio::test]
async fn escape_on_the_filing_plan_goes_to_the_panels_and_keeps_plan_and_cursor() {
    let mut app = page("filing, plan with rows");
    let cursor = app.filing_view.cursor();
    assert!(cursor.is_some());
    press(&mut app, Named::Escape);
    assert_eq!(app.shown_tab, ShownTab::Panels);
    let session = app.filing_view.session.as_ref().unwrap();
    assert_eq!(session.rows.len(), 2);
    assert!(session.planned);
    assert_eq!(app.filing_view.cursor(), cursor);
}

#[tokio::test]
async fn the_keys_of_the_comparison_bar_work_over_the_panels() {
    use ncrs_compare::Direction;

    let mut app = page("panels, comparison");
    let letter = |typed: &str| Key::Character(typed.into());
    for (key, expected) in [
        (
            Key::Named(Named::ArrowLeft),
            CompareMessage::OpenSync(Direction::ToLeft),
        ),
        (
            Key::Named(Named::ArrowRight),
            CompareMessage::OpenSync(Direction::ToRight),
        ),
        (letter("r"), CompareMessage::Again),
        (letter("e"), CompareMessage::ToggleOnlyDifferences),
    ] {
        assert_eq!(command(&mut app, key), [Message::Compare(expected)]);
    }
}

#[tokio::test]
async fn a_key_of_the_user_goes_before_the_comparison_bar() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("config.toml");
    let modifier = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    std::fs::write(&path, format!("[keys]\ncopy = \"{modifier}+r\"\n")).unwrap();
    let mut app = page("panels, comparison").with_config(Ok(config::load(&path).unwrap()));
    assert_eq!(
        command(&mut app, Key::Character("r".into())),
        [Message::Transfer(TransferKind::Copy)]
    );
}

#[tokio::test]
async fn tab_goes_from_field_to_field_in_the_target_dialog() {
    let mut app = App::with_fixed_panels();
    let fields = [NAME_FIELD_ID, FOLDER_FIELD_ID];
    let opened = app.update(Message::Targets(ncrs_hermes_ui::TargetsMessage::Add));
    let in_folder = [FOLDER_FIELD_ID, NAME_FIELD_ID];
    assert_eq!(focused_after(opened, &in_folder).await, [NAME_FIELD_ID]);
    let tab = app.update(tab_with_a_field_focused());
    assert_eq!(focused_after(tab, &fields).await, [FOLDER_FIELD_ID]);
}

#[tokio::test]
async fn tab_goes_from_field_to_field_in_the_mailbox_dialog() {
    let mut app = page("settings, mailbox dialog");
    let tab = app.update(tab_with_a_field_focused());
    let fields = ncrs_settings::accounts::view::FIELD_IDS;
    assert_eq!(focused_after(tab, &fields).await, [fields[1]]);
}

#[tokio::test]
async fn the_menu_goes_with_the_row_that_only_differences_hides() {
    let shown_after_filter = |differs: bool| {
        let mut app = page("panels, comparison");
        app.panel_mut(LEFT).selected = 2;
        let file = app.cursor_path().unwrap();
        let mark = if differs {
            ncrs_core::CompareMark::OnlyHere
        } else {
            ncrs_core::CompareMark::Same
        };
        let run = app.compare.run.as_mut().unwrap();
        let marks = &mut run.result.as_mut().unwrap().left;
        marks.insert(file.file_name().unwrap().to_owned(), mark);
        tap(&mut app);
        assert!(app.context_menu_is_open());
        drop(app.update_compare(CompareMessage::ToggleOnlyDifferences));
        app.context_menu_is_open()
    };
    assert!(shown_after_filter(true), "its row is still there");
    assert!(!shown_after_filter(false), "its row is gone");
}

#[tokio::test]
async fn a_file_opened_from_the_panels_brings_the_viewer_tab_to_the_front() {
    assert_eq!(tab_after_a_late_file(false), ShownTab::Viewer);
}

#[tokio::test]
async fn a_late_answer_to_a_link_leaves_the_tab_the_user_went_to() {
    assert_eq!(tab_after_a_late_file(true), ShownTab::Panels);
}

fn tab_after_a_late_file(by_link: bool) -> ShownTab {
    let mut app = page("viewer, plain");
    app.shown_tab = ShownTab::Panels;
    app.viewer.requested_by_link = by_link;
    let path = PathBuf::from("/home/test/other.txt");
    app.viewer.requested = Some(path.clone());
    let other = Doc {
        path,
        name: "other.txt".to_owned(),
        size: 5,
        modified: None,
        text: "other".to_owned(),
        items: Vec::new(),
        markdown: false,
    };
    let loaded = ncrs_viewer::Message::Loaded(Box::new(Loaded::Doc(other)));
    drop(app.update_viewer(loaded));
    app.shown_tab
}

/// The field sends its message itself and closes the dialog. Neither that press nor its
/// repetitions may reach the area behind.
#[tokio::test]
async fn enter_in_a_git_dialog_does_not_act_on_the_area_behind() {
    let mut app = page("Git, tag dialog");
    let enter = Key::Named(Named::Enter);
    app.publish_key_state();
    let taken = app
        .input
        .lock()
        .handle(&key_event(&enter, Modifiers::empty()), Status::Captured);
    assert_eq!(taken, None);

    let id = app.shown_git_tab().unwrap();
    app.git_tabs.get_mut(id).unwrap().actions.dialog = None;
    let held = route_press(
        &app.prompt_key_state(),
        enter,
        Physical::Unidentified(NativeCode::Unidentified),
        Modifiers::empty(),
        true,
    );
    assert_eq!(held, None);
}

#[tokio::test]
async fn an_empty_page_of_the_app_promises_no_row_to_enter() {
    let promised = |feature| {
        let app = App::with_settings_open(feature, crate::config::Filing::default());
        app.settings_look_keys(app.settings.page.as_ref().unwrap())
    };
    assert_eq!(
        promised(SettingsFeature::Activity),
        Some(settings_ui::LookKeys::NoRows { pages_found: true })
    );
    assert_eq!(promised(SettingsFeature::Updates), None, "it has rows");
}

#[tokio::test]
async fn a_click_into_the_preview_lets_the_mail_filter_go() {
    let mut app = page("mail, filter");
    drop(app.update(Message::Panel(PanelMessage::SwitchPanel)));
    let mode = app.mail.as_ref().unwrap().key_mode();
    assert_eq!(app.panels.active, PanelSide::Right);
    assert_eq!(mode.page, KeyMode::List);
}

#[tokio::test]
async fn no_key_leaves_the_question_about_a_draft_unanswered() {
    let mut app = page("mail, compose, draft question");
    assert_eq!(
        app.menu_state().availability,
        crate::menu::Availability::Form
    );
    for named in [Named::F1, Named::F12] {
        let key = Key::Named(named);
        assert_eq!(pressed(&mut app, key, Modifiers::empty()), []);
    }
    for letter in ["k", ","] {
        assert_eq!(command(&mut app, Key::Character(letter.into())), []);
    }
    assert_eq!(
        command(&mut app, Key::Character("q".into())),
        [Message::Quit]
    );
    press(&mut app, Named::Escape);
    let form = app.mail.as_ref().unwrap().compose().unwrap();
    assert!(form.ask.is_none());
}

#[tokio::test]
async fn a_click_into_the_settings_search_takes_the_keys_from_the_filter_of_the_tags() {
    let mut app = page("settings, tags, filter");
    let click = SettingsMessage::SetFocus(ncrs_settings::focus::Focus::SEARCH);
    drop(app.update(Message::Settings(click)));
    let mode = ncrs_hermes_ui::list_keys(&app.hermes).unwrap().mode;
    assert_eq!(mode, KeyMode::List);
}

#[tokio::test]
async fn a_right_click_on_a_hit_opens_its_menu_and_lets_go_of_the_field() {
    let mut app = App::with_fixed_search_hits();
    let task = app.update(Message::Search(SearchMessage::ContextAt(1)));
    assert!(app.context_menu_is_open());
    assert!(focused_after(task, &["search"]).await.is_empty());
}

/// Choosing a page puts the focus back to its start, so the focus of the step has to come after.
#[tokio::test]
async fn an_arrow_in_the_settings_search_shows_the_next_page_and_keeps_the_field() {
    let mut app = page("settings, look");
    let typed = SettingsMessage::SearchChanged("e".to_owned());
    drop(app.update(Message::Settings(typed)));
    let state = |current: &App| {
        let page = current.settings.page.as_ref().unwrap();
        (page.feature, page.focus)
    };
    let (first, _) = state(&app);
    drop(app.settings_focus_key(FocusKey::Page(PageKey::Move(Step::Down))));
    let (second, focus) = state(&app);
    assert_ne!(second, first);
    assert_eq!(focus, Focus::SEARCH);

    drop(app.settings_focus_key(FocusKey::Page(PageKey::Escape)));
    drop(app.settings_focus_key(FocusKey::Page(PageKey::Escape)));
    assert!(app.settings.page.as_ref().unwrap().query.is_empty());
    assert_eq!(state(&app), (second, Focus::default()));
}

#[tokio::test]
async fn tab_in_a_form_over_the_settings_stays_in_the_form() {
    let mut app = page("settings, tags, keys in the rows");
    let rename = ncrs_hermes_ui::TagsMessage::StartRename("steuer".to_owned());
    drop(app.update(Message::Tags(rename)));
    let focus = |current: &App| current.settings.page.as_ref().map(|page| page.focus);
    let before = focus(&app);
    let tab = app.update(tab_with_a_field_focused());
    assert_eq!(focused_after(tab, &["name", "next"]).await, ["next"]);
    assert_eq!(focus(&app), before);
}

#[tokio::test]
async fn a_group_keeps_its_state_while_the_filter_holds_all_open() {
    use crate::file_list_tags::TagGroup;
    use ncrs_hermes_ui::page_list::Line;
    use ncrs_hermes_ui::ListMessage;
    use ncrs_ui_kit::page::list_page::PageMessage;

    let list = |message| Message::HermesList(ListMessage::Page(message));
    let folded = || list(PageMessage::Folded(Line::TagGroup(TagGroup::Own)));
    let is_open = |app: &App| {
        let head = Line::TagGroup(TagGroup::Own);
        app.hermes.list.list().is_open(&head, true)
    };
    let mut app = page("settings, tags, keys in the rows");
    drop(app.update(list(PageMessage::Typed("steuer".to_owned()))));
    drop(app.update(folded()));
    assert!(is_open(&app));
    drop(app.update(list(PageMessage::Typed(String::new()))));
    drop(app.update(folded()));
    assert!(!is_open(&app));
}

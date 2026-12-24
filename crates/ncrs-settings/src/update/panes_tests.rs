//! The bar between the list of pages and the page: how far it goes, the reset and the saved
//! width in a small window.

use std::sync::Arc;

use iced::Point;
use ncrs_config::config;
use ncrs_config::file_list_tags::FileListTags;
use ncrs_config::keymap::Keymap;
use ncrs_config::panes::PaneSizes;
use ncrs_i18n::Language;
use ncrs_ui_kit::splitter::{Resized, SplitMessage};
use ncrs_ui_kit::theme::size;

use super::update;
use crate::action::Action;
use crate::ctx::{Ctx, Services};
use crate::focus::{Area, Focus};
use crate::message::{Message, SettingChange, SettingsMessage};
use crate::panes::{nav_pane, Split, NAV_MIN, PAGE_MIN};
use crate::settings::SettingsState;
use crate::state::Settings;

fn services() -> Services {
    Services {
        fetch_extension: |_| panic!("no download in this test"),
        install_theme: |_, _| panic!("no download in this test"),
        download_ocr_models: |_, _| panic!("no download in this test"),
        download_ai_model: |_| panic!("no download in this test"),
        check_ai_server: |_| panic!("no request in this test"),
        store_ai_key: |_, _, _| panic!("no keychain in this test"),
        check_mail: |_| panic!("no mail server in this test"),
        sign_in_outlook: |_| panic!("no browser in this test"),
        open_link: |_| panic!("no browser in this test"),
    }
}

pub(in crate::update) struct World {
    keymap: Arc<Keymap>,
    tags: FileListTags,
    pub(in crate::update) settings: Settings,
    /// How much work was started since a test last set it to 0.
    pub(in crate::update) started: usize,
    window_width: f32,
    nav_width: Option<u16>,
}

impl World {
    fn new() -> Self {
        Self::of("")
    }

    pub(in crate::update) fn of(source: &str) -> Self {
        let file = config::from_text(source).unwrap();
        Self {
            keymap: Arc::default(),
            tags: FileListTags::default(),
            settings: Settings {
                page: Some(SettingsState::new(false, Ok(Box::new(file)), false)),
                ..Settings::default()
            },
            started: 0,
            window_width: 1740.0,
            nav_width: None,
        }
    }

    fn send(&mut self, message: SplitMessage<Split>) -> Vec<Action> {
        self.send_message(Message::Settings(SettingsMessage::Split(message)))
    }

    pub(in crate::update) fn send_message(&mut self, message: Message) -> Vec<Action> {
        let ctx = Ctx {
            lang: Language::English,
            keymap: &self.keymap,
            config_path: None,
            home: std::path::Path::new("/home"),
            sandbox_active: false,
            blocking_overlay_open: false,
            dialog_open: false,
            ocr_models_dir: Some("/nowhere/models".into()),
            ai_models_dir: None,
            file_list_tags: &self.tags,
            hermes_on: true,
            usage_log: None,
            git_shortcuts: Vec::new(),
            mail_secrets: Arc::new(ncrs_mail::InMemoryMailSecrets::new()),
            services: services(),
            window_width: self.window_width,
            nav_width: self.nav_width,
        };
        let (task, actions) = update(&mut self.settings, message, &ctx);
        self.started += task.units();
        actions
    }

    fn drag_to(&mut self, x: f32) -> Vec<Action> {
        self.send(SplitMessage::Pressed(Split::Nav));
        self.send(SplitMessage::Moved(Point::new(300.0, 400.0)));
        self.send(SplitMessage::Moved(Point::new(x, 400.0)));
        self.send(SplitMessage::Released)
    }
}

fn resized(pixels: Option<u16>) -> Vec<Action> {
    vec![Action::PaneResized(Resized {
        id: Split::Nav,
        size: pixels,
    })]
}

fn same(actions: &[Action], expected: &[Action]) -> bool {
    format!("{actions:?}") == format!("{expected:?}")
}

#[test]
fn the_list_is_dragged_to_where_the_page_keeps_its_minimum() {
    let mut world = World::new();
    let widest = (1740.0 - size::SPLITTER - PAGE_MIN) as u16;
    let actions = world.drag_to(5000.0);
    assert!(same(&actions, &resized(Some(widest))), "{actions:?}");
    let narrowest = world.drag_to(-5000.0);
    assert!(
        same(&narrowest, &resized(Some(NAV_MIN as u16))),
        "{narrowest:?}"
    );
}

#[test]
fn a_double_click_sets_a_dragged_list_back_and_a_standard_one_has_nothing_to_save() {
    let mut world = World::new();
    assert!(world.send(SplitMessage::Reset(Split::Nav)).is_empty());
    world.nav_width = Some(400);
    let actions = world.send(SplitMessage::Reset(Split::Nav));
    assert!(same(&actions, &resized(None)), "{actions:?}");
}

#[test]
fn a_small_window_clamps_the_shown_width_and_keeps_the_saved_one() {
    let pane = nav_pane(1740.0, Some(700));
    assert_eq!(pane.size(), 700.0);
    let small = nav_pane(800.0, Some(700));
    assert_eq!(small.size(), 800.0 - size::SPLITTER - PAGE_MIN);
    assert_eq!(nav_pane(300.0, Some(700)).size(), NAV_MIN);
}

fn focus_area(world: &World) -> Area {
    world.settings.page.as_ref().unwrap().focus.area
}

#[test]
fn a_click_on_the_page_takes_the_keys_from_the_handle_and_a_drag_of_it_keeps_them() {
    let mut world = World::new();
    world.settings.page.as_mut().unwrap().focus = Focus {
        area: Area::Bar,
        ..Focus::default()
    };
    world.send(SplitMessage::Moved(Point::new(300.0, 400.0)));
    assert_eq!(focus_area(&world), Area::Bar);
    world.send_message(Message::Settings(SettingsMessage::SearchChanged(
        "font".to_owned(),
    )));
    assert_eq!(focus_area(&world), Area::Pages);
}

#[test]
fn a_saved_bar_neither_hides_a_failed_write_nor_counts_as_a_changed_setting() {
    let mut world = World::new();
    world.settings.failure = Some("disk full".to_owned());
    let mut answer = |change: SettingChange| {
        let file = config::from_text("").unwrap();
        world.send_message(Message::Settings(SettingsMessage::Written {
            change,
            result: Ok(Box::new(file)),
        }));
        let page = world.settings.page.as_ref().unwrap();
        (world.settings.failure.is_some(), page.changed)
    };
    assert_eq!(
        answer(SettingChange::Panes(PaneSizes::default())),
        (true, 0)
    );
    assert_eq!(answer(SettingChange::FavouritesBar(false)), (false, 1));
}

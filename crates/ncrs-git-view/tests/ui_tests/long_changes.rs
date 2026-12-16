//! Many changed files in a small window: the list scrolls, with the wheel and after the
//! chosen file, and the commit box stays on the screen.

use super::*;
use iced::advanced::renderer::Headless;
use iced::advanced::widget::operation::{self, Outcome};
use iced::advanced::widget::Operation;
use iced_test::futures::futures::StreamExt as _;
use iced_test::runtime::user_interface::Cache;
use iced_test::runtime::{task, Action, UserInterface};
use iced_test::selector::Text;
use iced_test::Selector;

const SMALL: Size = Size::new(1280.0, 660.0);
const FILES: usize = 179;

type Shown<'a> = iced::Element<'a, Message, iced::Theme, iced::Renderer>;

fn path(index: usize) -> String {
    format!("src/modul_{index:03}.rs")
}

fn many_changes() -> State {
    let mut state = repository();
    let mut local = local_changes();
    local.staged.clear();
    local.unstaged = (0..FILES)
        .map(|index| file(&path(index), ChangeKind::Modified, 1, 1))
        .collect();
    local.selected = Some((ChangeSide::Unstaged, 0));
    local.focus = ncrs_git_view::actions::WipFocus::Unstaged;
    local.diff_open = false;
    local.diff = None;
    state.actions.local = Some(local);
    state.commit_cursor = 0;
    state.area = Area::Detail;
    state
}

fn shown(state: &State) -> Shown<'_> {
    // Leaked once per test step: the view borrows them for as long as it lives.
    let palette: &'static ncrs_ui_kit::palette::Palette =
        Box::leak(Box::new(ThemePreset::Cosmic.palette()));
    let keys: &'static ncrs_git_view::GitKeys = Box::leak(Box::default());
    let keymap: &'static ncrs_config::keymap::Keymap = Box::leak(Box::default());
    view(
        state,
        ViewCtx {
            disk_warning: None,
            space_key: "",
            lang: Language::German,
            palette,
            date_format: DateFormat::Iso,
            window: SMALL,
            columns: CommitColumns::STANDARD,
            panes: SavedPanes::NONE,
            home: Path::new("/Users/marc"),
            keys,
            keymap,
            pull_default: ncrs_git::PullStrategy::FastForwardOnly,
        },
    )
}

/// Wholly inside the window and inside the list it scrolls in.
fn is_wholly_visible(text: &Text) -> bool {
    text.visible_bounds()
        .is_some_and(|visible| (visible.height - text.bounds().height).abs() < 0.5)
        && text.bounds().y >= 0.0
}

#[test]
fn the_wheel_reaches_the_last_file_and_the_commit_box_stays() {
    let state = many_changes();
    let mut simulator = Simulator::with_size(
        iced::Settings {
            default_font: ncrs_ui_kit::APP_FONT,
            ..iced::Settings::default()
        },
        SMALL,
        shown(&state),
    );
    let amend = Language::German.text(ncrs_i18n::Msg::GitViewCommitAmend);
    let tick = simulator.find(amend).unwrap().visible_bounds().unwrap();
    assert!(tick.y + tick.height <= SMALL.height);
    let first = simulator.find(path(0).as_str()).unwrap();
    let below = simulator.find(path(FILES - 1).as_str()).unwrap();
    assert!(below.visible_bounds().is_none(), "the list is longer");
    simulator.point_at(first.bounds().center());
    simulator.simulate([iced::Event::Mouse(iced::mouse::Event::WheelScrolled {
        delta: iced::mouse::ScrollDelta::Pixels { x: 0.0, y: -1.0e6 },
    })]);
    let last = simulator.find(path(FILES - 1).as_str()).unwrap();
    assert!(is_wholly_visible(&last), "{last:?}");
    let matches = simulator
        .snapshot(&iced::Theme::Dark)
        .unwrap()
        .matches_reference_image("tests/snapshots/git-many-changes-cosmic")
        .unwrap();
    assert!(matches, "the picture of the scrolled list differs");
}

fn run(
    shown: &mut UserInterface<'_, Message, iced::Theme, iced::Renderer>,
    renderer: &iced::Renderer,
    mut step: Box<dyn Operation>,
) {
    loop {
        shown.operate(renderer, step.as_mut());
        match step.finish() {
            Outcome::Chain(next) => step = next,
            Outcome::None | Outcome::Some(()) => return,
        }
    }
}

#[tokio::test]
async fn the_list_follows_the_file_the_arrows_choose() {
    let font = ncrs_ui_kit::APP_FONT;
    let mut renderer = <iced::Renderer as Headless>::new(font, iced::Pixels(13.0), None)
        .await
        .unwrap();
    let mut state = many_changes();
    let mut cache = Cache::default();
    let ctx = Ctx::new(Language::German);
    let downwards = (1..=40).map(|index| (Message::Down, index));
    let upwards = (0..40).rev().map(|index| (Message::Up, index));
    for (key, chosen) in downwards.chain(upwards) {
        let (asked, _) = update(&mut state, key, &ctx);
        let mut screen = UserInterface::build(shown(&state), SMALL, cache, &mut renderer);
        let mut actions = task::into_stream(asked).unwrap();
        while let Some(action) = actions.next().await {
            if let Action::Widget(step) = action {
                run(&mut screen, &renderer, step);
            }
        }
        let name = path(chosen);
        let mut search = Selector::find(name.as_str());
        screen.operate(&renderer, &mut operation::black_box(&mut search));
        let Outcome::Some(Some(row)) = search.finish() else {
            panic!("{name} is in the list");
        };
        assert!(is_wholly_visible(&row), "{name}: {row:?}");
        cache = screen.into_cache();
    }
}

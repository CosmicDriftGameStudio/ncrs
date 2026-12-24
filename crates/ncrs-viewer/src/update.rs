//! What a message does to the viewer tab.

use std::path::{Path, PathBuf};

use iced::Task;
use ncrs_i18n::{fill_template, Msg};
use ncrs_ui_kit::format;
use ncrs_ui_kit::markdown_view::{classify, Link};
use ncrs_ui_kit::page::keys::Step;
use ncrs_ui_kit::page_scroll::{scroll_page_by, scroll_page_to_edge};

use crate::action::Action;
use crate::ctx::Ctx;
use crate::load::{load, Loaded, MAX_BYTES};
use crate::message::{Message, Mode};
use crate::state::State;
use crate::view::PAGE_ID;

/// Pixels one arrow press scrolls.
const LINE_PX: f32 = 48.0;
/// A page key scrolls this much of the window height.
const PAGE_SHARE: f32 = 0.9;

/// Reads `path` on a blocking thread; the answer is [`Message::Loaded`].
pub fn open(state: &mut State, path: PathBuf) -> Task<Message> {
    state.requested = Some(path.clone());
    state.requested_by_link = false;
    let fallback = path.clone();
    Task::perform(
        tokio::task::spawn_blocking(move || load(path)),
        move |joined| {
            Message::Loaded(Box::new(joined.unwrap_or_else(|err| Loaded::Failed {
                path: fallback.clone(),
                reason: err.to_string(),
            })))
        },
    )
}

pub fn update(state: &mut State, message: Message, ctx: &Ctx) -> (Task<Message>, Option<Action>) {
    let nothing = (Task::none(), None);
    if matches!(&message, Message::Loaded(loaded) if is_stale(state, loaded)) {
        return nothing;
    }
    state.failure = None;
    match message {
        Message::Loaded(loaded) => loaded_file(state, *loaded, ctx),
        Message::SetMode(mode) => {
            set_mode(state, mode);
            nothing
        }
        Message::ToggleMode => {
            let other = match state.mode {
                Mode::Rendered => Mode::Source,
                Mode::Source => Mode::Rendered,
            };
            set_mode(state, other);
            nothing
        }
        Message::LinkClicked(target) => link_clicked(state, &target),
        Message::OpenExternal => (Task::none(), path_of(state).map(Action::OpenExternal)),
        Message::Edit => (Task::none(), path_of(state).map(Action::Edit)),
        Message::AskWhyDiskFull => (Task::none(), Some(Action::AskWhyDiskFull)),
        Message::Close => {
            state.close();
            (Task::none(), Some(Action::Close))
        }
        Message::Scroll(step) => (scrolled(step, ctx), None),
    }
}

fn path_of(state: &State) -> Option<PathBuf> {
    state.doc.as_ref().map(|doc| doc.path.clone())
}

fn set_mode(state: &mut State, mode: Mode) {
    if state.shows_markdown() {
        state.mode = mode;
    }
}

fn link_clicked(state: &mut State, target: &str) -> (Task<Message>, Option<Action>) {
    let Some(doc) = state.doc.as_ref() else {
        return (Task::none(), None);
    };
    let base = doc.path.parent().unwrap_or(Path::new(""));
    match classify(target, base) {
        Link::Ignore => (Task::none(), None),
        Link::Url(url) => (Task::none(), Some(Action::OpenUrl(url))),
        Link::Markdown(next) => {
            let read = open(state, next);
            state.requested_by_link = true;
            (read, None)
        }
        Link::File(file) => (Task::none(), Some(Action::Reveal(file))),
    }
}

fn is_stale(state: &State, loaded: &Loaded) -> bool {
    let answered = match loaded {
        Loaded::Doc(doc) => &doc.path,
        Loaded::TooLarge { path, .. }
        | Loaded::Failed { path, .. }
        | Loaded::NotRegular { path } => path,
    };
    state.requested.as_ref() != Some(answered)
}

fn loaded_file(state: &mut State, loaded: Loaded, ctx: &Ctx) -> (Task<Message>, Option<Action>) {
    match loaded {
        Loaded::Doc(doc) => {
            state.mode = if doc.markdown {
                Mode::Rendered
            } else {
                Mode::Source
            };
            state.doc = Some(doc);
            (scroll_page_to_edge(PAGE_ID, false), None)
        }
        Loaded::TooLarge { path, .. } => {
            let notice = fill_template(
                ctx.lang.text(Msg::ViewerTooLarge),
                &[
                    ("{name}", &name_of(&path)),
                    ("{limit}", &format::size(MAX_BYTES)),
                ],
            );
            (
                Task::none(),
                Some(Action::OpenSystemInstead { path, notice }),
            )
        }
        Loaded::NotRegular { path } => {
            let text = fill_template(
                ctx.lang.text(Msg::ViewerNotRegular),
                &[("{name}", &name_of(&path))],
            );
            (Task::none(), failed(state, text))
        }
        Loaded::Failed { path, reason } => {
            let text = fill_template(
                ctx.lang.text(Msg::ViewerReadFailed),
                &[("{name}", &name_of(&path)), ("{reason}", &reason)],
            );
            (Task::none(), failed(state, text))
        }
    }
}

/// A link that fails is told in the viewer, whose text hides the status bar of the app. A file
/// opened from the panels is told there, also with a document left open in the tab.
fn failed(state: &mut State, text: String) -> Option<Action> {
    if state.is_open() && state.requested_by_link {
        state.failure = Some(text);
        None
    } else {
        Some(Action::Error(text))
    }
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map_or_else(|| path.to_string_lossy(), |name| name.to_string_lossy())
        .into_owned()
}

fn scrolled(step: Step, ctx: &Ctx) -> Task<Message> {
    let page = ctx.window_size.height * PAGE_SHARE;
    match step {
        Step::Up => scroll_page_by(PAGE_ID, -LINE_PX),
        Step::Down => scroll_page_by(PAGE_ID, LINE_PX),
        Step::PageUp => scroll_page_by(PAGE_ID, -page),
        Step::PageDown => scroll_page_by(PAGE_ID, page),
        Step::First => scroll_page_to_edge(PAGE_ID, false),
        Step::Last => scroll_page_to_edge(PAGE_ID, true),
    }
}

//! What the keyboard and the pointer do in the list of the open page, and what the page does after
//! every change: the cursor keeps its line, a link reaches its row, a question gets the keyboard.

use std::collections::HashSet;
use std::path::Path;

use iced::Task;
use ncrs_config::file_list_tags::FileListTags;
use ncrs_ui_kit::page::keys::{KeyMode, PageKey, Step};
use ncrs_ui_kit::page::list_model::Stop;
use ncrs_ui_kit::page::list_page::{Asked, PageMessage};
use ncrs_ui_kit::page::question::Answer;
use ncrs_ui_kit::row_scroll::{row_into_view, SETTINGS_SCROLL_ID};

use crate::action::Action;
use crate::activity_page::{ActivityPage, ActivityView};
use crate::ctx::Ctx;
use crate::message::{
    ActivityMessage, FilingStatusMessage, HermesPage, ListMessage, Message, TagsMessage,
};
use crate::page_list::{heard, stops, BoardLine, Line};
use crate::question::{self, Asking, OpenQuestion};
use crate::read_errors::{ReadErrorFile, ReadErrorGroup};
use crate::state::Hermes;
use crate::tags_page::{self, TagsPage};
use crate::ui::activity::IN_VIEW_ID;
use crate::ui::filing_status::targets_of;
use crate::view;

pub fn update(
    hermes: &mut Hermes,
    message: ListMessage,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) -> Task<Message> {
    if message.takes_the_keys() {
        // The pointer went elsewhere: an undo nobody sees any more must not keep the keyboard.
        if let Some(page) = hermes.activity.as_mut() {
            page.set_detail_focus(None);
            page.cancel_undo();
        }
        super::sorting::cancel_undo(hermes);
    }
    match message {
        ListMessage::Page(paged) => {
            // Whoever moves the cursor no longer waits for a row that was asked for before.
            if !matches!(paged, PageMessage::MenuMeasured(_) | PageMessage::Sized(_)) {
                hermes.reveal = None;
            }
            page(hermes, paged, ctx, actions)
        }
        ListMessage::Control(line, pressed) => {
            let shut = hermes.list.shut().map(heard);
            hermes.go_to(line);
            Task::batch([shut, send(hermes, *pressed, ctx, actions)])
        }
        ListMessage::Question(key) => answer(hermes, key, ctx, actions),
        ListMessage::ReadAgain => {
            let files = file_at_cursor(hermes, ctx)
                .filter(|listed| listed.group.retry_helps())
                .map(|listed| targets_of(&hermes.filing_status, &hermes.list, &listed.file));
            files.map_or_else(Task::none, |targets| {
                let again = FilingStatusMessage::ProcessFilesAgain(targets);
                send(hermes, Message::FilingStatus(again), ctx, actions)
            })
        }
        ListMessage::CopyReason => {
            let file = file_at_cursor(hermes, ctx).filter(|listed| listed.message.is_some());
            file.map_or_else(Task::none, |listed| {
                let copy = FilingStatusMessage::CopyReason(listed.file);
                send(hermes, Message::FilingStatus(copy), ctx, actions)
            })
        }
        ListMessage::OpenAll => {
            let files = hermes.filing_status.read_error_files();
            let first = hermes.filing_status.first_group(&files);
            for group in ReadErrorGroup::ALL {
                let head = Line::ErrorGroup(group);
                hermes
                    .list
                    .list_mut()
                    .set_open(head, first == Some(group), true);
            }
            Task::none()
        }
    }
}

fn send(
    hermes: &mut Hermes,
    message: Message,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) -> Task<Message> {
    if message == Message::ToggleFileListTags {
        let show = !ctx.file_list_tags.show;
        let tags = ctx.file_list_tags.clone();
        actions.push(Action::ChangeFileListTags(FileListTags { show, ..tags }));
        return Task::none();
    }
    let Some((task, asked)) = super::dispatch(hermes, message, ctx) else {
        return Task::none();
    };
    actions.extend(asked);
    task
}

fn lines_of(hermes: &Hermes, ctx: &Ctx<'_>) -> Vec<BoardLine> {
    view::board(hermes, &ctx.view).map_or_else(Vec::new, |board| board.lines)
}

fn file_at_cursor(hermes: &Hermes, ctx: &Ctx<'_>) -> Option<ReadErrorFile> {
    let stops = stops(&lines_of(hermes, ctx));
    view::error_file_at(hermes, &hermes.list.list().cursor(&stops)?.key)
}

fn page(
    hermes: &mut Hermes,
    message: PageMessage<Line>,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) -> Task<Message> {
    let lines = lines_of(hermes, ctx);
    if let PageMessage::Key(key) = message {
        if let Some(done) = own_key(hermes, key, &lines, ctx, actions) {
            return done;
        }
    }
    if matches!(message, PageMessage::Folded(_)) && shows_all_open(hermes) {
        return Task::none();
    }
    let stops = stops(&lines);
    let line_of = |wanted: &Line| lines.iter().find(|line| line.stop.key == *wanted);
    let (task, asked) = hermes.list.update(message, &stops);
    let then = match asked {
        Asked::Nothing => Task::none(),
        Asked::Open(line) => {
            let enter = line_of(&line).and_then(|found| view::enter_of(hermes, found, &ctx.view));
            match enter.cloned() {
                Some(pressed) => send(hermes, pressed, ctx, actions),
                None => Task::none(),
            }
        }
        Asked::MenuFor(line) => {
            let menu = line_of(&line).map_or_else(Vec::new, |found| found.menu.clone());
            hermes.list.show_menu(menu).map(heard)
        }
        Asked::MarkGroup(Line::TagGroup(group)) => {
            let toggle = Message::Tags(TagsMessage::ToggleGroup(group));
            send(hermes, toggle, ctx, actions)
        }
        Asked::MarkGroup(Line::ErrorGroup(group)) => {
            let files = hermes.filing_status.read_error_files().into_iter();
            let boxes: Vec<_> = files
                .filter(|listed| listed.group == group)
                .map(|listed| Stop::row(Line::ErrorFile(listed.file), 1, Some(false)))
                .collect();
            hermes.list.list_mut().toggle_rows(&boxes);
            Task::none()
        }
        Asked::MarkGroup(_) => Task::none(),
        // Many entries name their row by its number: one the row no longer has is not sent.
        Asked::Send(sent) => {
            let here = hermes.list.list().cursor(&stops);
            let found = here.and_then(|stop| line_of(&stop.key));
            if found.is_some_and(|line| line.offers(&sent)) {
                send(hermes, sent, ctx, actions)
            } else {
                Task::none()
            }
        }
        Asked::Escape => {
            let closed = hermes.tags.as_mut().is_some_and(TagsPage::dismiss_problem);
            if hermes.list.leaves(closed) {
                actions.push(Action::LeaveList);
            }
            Task::none()
        }
    };
    Task::batch([task.map(heard), then])
}

/// While a filter is set every group is drawn open: folding one would only show once it is gone.
fn shows_all_open(hermes: &Hermes) -> bool {
    !hermes.list.filter().trim().is_empty()
}

/// What these pages do with a key before the list gets it.
fn own_key(
    hermes: &mut Hermes,
    key: PageKey,
    lines: &[BoardLine],
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) -> Option<Task<Message>> {
    let mode = hermes.list.mode();
    if mode == KeyMode::Menu {
        return None;
    }
    let line = lines.get(hermes.list.list().index(&stops(lines)));
    if let (Some(at), KeyMode::List) = (detail_focus(hermes), mode) {
        if let Some(done) = detail_key(hermes, key, at, line, ctx, actions) {
            return Some(done);
        }
    }
    if let PageKey::NextStop { back } = key {
        let shut = hermes.list.shut().map(heard);
        return Some(Task::batch([shut, next_stop(hermes, back, ctx, actions)]));
    }
    let focused = line.filter(|_| mode == KeyMode::List)?;
    if focused.is_open_head()
        && shows_all_open(hermes)
        && matches!(key, PageKey::Enter | PageKey::Side { .. })
    {
        return Some(Task::none());
    }
    let is_outer = focused.stop.level == 0;
    let message = match (key, &focused.stop.key) {
        (PageKey::Space, _) => focused.space.clone()?,
        (PageKey::Side { right: true, .. }, Line::Older | Line::MoreTags(_)) => {
            focused.enter.clone()?
        }
        (PageKey::Side { right: false, .. }, _) if is_outer && !focused.is_open_head() => {
            actions.push(Action::LeaveList);
            return Some(Task::none());
        }
        _ => return None,
    };
    hermes.go_to(focused.stop.key.clone());
    Some(send(hermes, message, ctx, actions))
}

fn detail_focus(hermes: &Hermes) -> Option<usize> {
    hermes.activity.as_ref()?.detail_focus()
}

/// A key while the detail pane has the keyboard; `None` when it goes on from there.
fn detail_key(
    hermes: &mut Hermes,
    key: PageKey,
    at: usize,
    line: Option<&BoardLine>,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) -> Option<Task<Message>> {
    let buttons = line.map_or_else(Vec::new, |shown| {
        view::detail_messages(hermes, &shown.stop.key, &ctx.view)
    });
    let last = buttons.len().saturating_sub(1);
    let index = at.min(last);
    let (focus, pressed) = match key {
        PageKey::Move(Step::Up) | PageKey::Side { right: false, .. } => {
            (index.checked_sub(1), None)
        }
        PageKey::Move(Step::Down) | PageKey::Side { right: true, .. } => {
            (Some((index + 1).min(last)), None)
        }
        PageKey::Move(Step::First) => (Some(0), None),
        PageKey::Move(Step::Last) => (Some(last), None),
        PageKey::Enter | PageKey::Space => (None, buttons.into_iter().nth(index)),
        PageKey::Escape | PageKey::NextStop { .. } => (None, None),
        PageKey::Move(Step::PageUp | Step::PageDown)
        | PageKey::Extend(_)
        | PageKey::MarkAll
        | PageKey::Find
        | PageKey::Menu => return Some(Task::none()),
    };
    if let Some(page) = hermes.activity.as_mut() {
        page.set_detail_focus(focus);
    }
    if matches!(key, PageKey::NextStop { .. }) {
        return None;
    }
    let done = pressed.map_or_else(Task::none, |message| send(hermes, message, ctx, actions));
    let in_view = if focus.is_none() && !question::question_is_open(hermes) {
        hermes.list.into_view().map(heard)
    } else {
        row_into_view(SETTINGS_SCROLL_ID, IN_VIEW_ID)
    };
    Some(done.chain(in_view))
}

fn next_stop(
    hermes: &mut Hermes,
    back: bool,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) -> Task<Message> {
    let next = match (hermes.activity.as_ref().map(ActivityPage::view), back) {
        (Some(ActivityView::Journal), false) => ActivityView::Rules,
        (Some(ActivityView::Rules), true) => ActivityView::Journal,
        _ => {
            actions.push(Action::NextArea { back });
            return Task::none();
        }
    };
    let switch = Message::Activity(ActivityMessage::SwitchView(next));
    send(hermes, switch, ctx, actions)
}

/// The other view of the activity starts at its first row; the question on screen goes with the
/// rules, further ones wait until the rules are shown again.
pub fn switch_view(hermes: &mut Hermes, view: ActivityView, ctx: &Ctx<'_>) -> Task<Message> {
    let Some(page) = hermes.activity.as_mut().filter(|page| page.view() != view) else {
        return Task::none();
    };
    page.switch_view(view);
    // Each view filters other things.
    hermes.list.clear_filter();
    match view {
        ActivityView::Journal => {
            let _not_now = hermes.automatic.take_current();
            // A rule still waiting to come into view would turn the page back.
            hermes.reveal.take_if(|line| matches!(line, Line::Stage(_)));
        }
        ActivityView::Rules => {
            page.cancel_undo();
        }
    }
    let lines = lines_of(hermes, ctx);
    if let Some(first) = lines.into_iter().find(|line| line.stop.is_row()) {
        hermes.go_to(first.stop.key);
    }
    hermes.list.into_view().map(heard)
}

fn answer(
    hermes: &mut Hermes,
    key: PageKey,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) -> Task<Message> {
    let Some(asked) = question::asking(hermes) else {
        let put_back = Message::Activity(ActivityMessage::PutBackKey(key));
        return send(hermes, put_back, ctx, actions);
    };
    let mut open = match hermes.question.take() {
        Some(open) if open.asking == asked => open,
        _ => OpenQuestion::new(asked),
    };
    let message = match open.buttons.key(key) {
        Answer::Open => None,
        Answer::Yes => open.asking.answer(true, hermes),
        Answer::No => open.asking.answer(false, hermes),
    };
    let Some(answered) = message else {
        hermes.question = Some(open);
        return Task::none();
    };
    send(hermes, answered, ctx, actions)
}

/// Runs after every message, also after the answer of a job: the rows may be others now.
pub fn follow(hermes: &mut Hermes, ctx: &Ctx<'_>, actions: &[Action]) -> Task<Message> {
    // The page on its way out has nothing to say about the row the next one is to show.
    let leaves = actions
        .iter()
        .any(|action| matches!(action, Action::ShowPage(_)));
    let task = match hermes.open_page() {
        Some(page) if !leaves => follow_page(hermes, page, ctx),
        _ => Task::none(),
    };
    let asked = question::asking(hermes);
    if hermes.question.as_ref().map(|open| &open.asking) != asked.as_ref() {
        hermes.question = asked.map(OpenQuestion::new);
    }
    // Some dialogs open by themselves: what is typed on must not reach the filter behind them.
    let covered = question::question_is_open(hermes) || super::dialog_is_open(hermes);
    if covered && hermes.list.mode() != KeyMode::List {
        return Task::batch([hermes.list.shut().map(heard), task]);
    }
    task
}

fn follow_page(hermes: &mut Hermes, page: HermesPage, ctx: &Ctx<'_>) -> Task<Message> {
    if page == HermesPage::Inspection {
        if let Some(group) = hermes.filing_status.keep_first_group() {
            let head = Line::ErrorGroup(group);
            hermes.list.list_mut().set_open(head, true, true);
        }
        let files = hermes.filing_status.read_error_files();
        // A mark on a file that left the page would have it read without anyone seeing it.
        let listed: HashSet<&Path> = files.iter().map(|listed| listed.file.as_path()).collect();
        hermes.list.list_mut().retain(|line| match line {
            Line::ErrorFile(marked) => listed.contains(marked.as_path()),
            _ => true,
        });
    }
    let shows_rules = hermes
        .activity
        .as_ref()
        .is_some_and(|activity| activity.view() == ActivityView::Rules);
    if let Some(ask) = hermes
        .automatic
        .current()
        .filter(|_| page == HermesPage::Activity && shows_rules)
    {
        // It is asked under its rule: the rule comes into view with it.
        let is_new = !matches!(&hermes.question, Some(OpenQuestion { asking: Asking::Automatic(rule), .. }) if *rule == ask.rule);
        if is_new {
            hermes.reveal = Some(Line::Stage(ask.rule));
        }
    }
    let shown = reveal(hermes, page, ctx);
    let lines = lines_of(hermes, ctx);
    hermes.list.settle(&stops(&lines));
    if hermes.line().is_none() {
        let is_file = |line: &BoardLine| matches!(line.stop.key, Line::ErrorFile(_));
        if let Some(first) = lines.into_iter().find(is_file) {
            hermes.go_to(first.stop.key);
        }
    }
    shown
}

/// The page that shows the line, as far as links lead to it.
pub const fn page_of(line: &Line) -> Option<HermesPage> {
    match line {
        Line::Run(_) | Line::RuleQuestion | Line::Stage(_) => Some(HermesPage::Activity),
        Line::ErrorFile(_) => Some(HermesPage::Inspection),
        Line::TagInUse(_) => Some(HermesPage::Tags),
        _ => None,
    }
}

/// Brings the line a link asked for under the cursor, as soon as the page has read it.
fn reveal(hermes: &mut Hermes, page: HermesPage, ctx: &Ctx<'_>) -> Task<Message> {
    let activity = hermes.activity.as_ref();
    // The rules are read by a job of their own and may arrive after the runs.
    let is_reading = |line: &Line| {
        activity.is_some_and(|shown| {
            shown.is_loading() || matches!(line, Line::Stage(_)) && !shown.has_read_stages()
        })
    };
    let wanted = hermes
        .reveal
        .take_if(|line| page_of(line) == Some(page) && !is_reading(line));
    let Some(line) = wanted else {
        return Task::none();
    };
    if page == HermesPage::Activity {
        let view = if matches!(line, Line::Stage(_)) {
            ActivityView::Rules
        } else {
            ActivityView::Journal
        };
        drop(switch_view(hermes, view, ctx));
    }
    if let Some((head, starts_open)) = head_of(hermes, &line) {
        hermes.list.list_mut().set_open(head, starts_open, true);
    }
    let is_shown = |current: &Hermes| {
        let lines = lines_of(current, ctx);
        lines.iter().any(|shown| shown.stop.key == line)
    };
    if !is_shown(hermes) {
        hermes.list.clear_filter();
    }
    if !is_shown(hermes) {
        if matches!(line, Line::Stage(_)) {
            hermes.automatic.take_current();
        }
        // The files Hermes leaves alone are read after the page opens.
        hermes.reveal = (page == HermesPage::Inspection).then_some(line);
        return Task::none();
    }
    hermes.go_to(line);
    hermes.list.into_view().map(heard)
}

/// The head the line stands under and whether it starts open.
fn head_of(hermes: &Hermes, line: &Line) -> Option<(Line, bool)> {
    match line {
        Line::Run(run) => {
            let page = hermes.activity.as_ref()?;
            let day = page.day_of(page.batch(*run)?.at);
            Some((Line::Day(day), page.default_open_days().contains(&day)))
        }
        Line::ErrorFile(path) => {
            let files = hermes.filing_status.read_error_files();
            let group = files.iter().find(|listed| listed.file == *path)?.group;
            let first = hermes.filing_status.first_group(&files);
            Some((Line::ErrorGroup(group), first == Some(group)))
        }
        Line::TagInUse(_) => {
            let own = ncrs_config::file_list_tags::TagGroup::Own;
            Some((Line::TagGroup(own), tags_page::starts_open(own)))
        }
        _ => None,
    }
}

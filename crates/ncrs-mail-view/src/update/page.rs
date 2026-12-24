//! What the keys and clicks of every page do in the mail tab: in the list, in the mail beside it,
//! in the mail read big and in what lies over them.

use iced::Task;
use ncrs_index::DocumentId;
use ncrs_ui_kit::page::keys::{KeyMode, PageKey, Step};
use ncrs_ui_kit::page::list_page::{Asked, PageMessage};
use ncrs_ui_kit::page::question::Answer;
use ncrs_ui_kit::page_scroll::{scroll_page_by, scroll_page_down_or, scroll_page_to_edge};
use ncrs_ui_kit::row_scroll::{row_into_view, FOCUSED_ROW_ID};

use super::attachments::{ask_save, conflict_side, conflict_toggle_all};
use super::moves::{accept_delete, ask_delete, ask_move, pick_folder, refusal};
use super::{
    apply, ask, filing_ask, nothing, plan_source, quiet, target_pick, targets, Outcome, PREVIEW_ID,
    READ_ID,
};
use crate::action::Action;
use crate::compose;
use crate::ctx::Ctx;
use crate::menu::menu_groups;
use crate::message::{Message, RowEntry};
use crate::source::MailItem;
use crate::state::{Mode, Pane, PickerPurpose, State};

const SCROLL_STEP: f32 = 48.0;

pub(in crate::update) fn previewing(state: &State) -> bool {
    state.mode == Mode::List && state.focus == Pane::Preview
}

/// The filter field or the row menu still has the keys, but a layer that a click or a background
/// answer opened lies over them, or the keys went to another mail view.
pub(in crate::update) fn holds_hidden_keys(state: &State) -> bool {
    let covered = state.compose.is_some()
        || state.confirm.is_some()
        || state.target_pick.is_some()
        || state.filing.is_some()
        || state.move_picker.is_some();
    match state.page.mode() {
        KeyMode::Field => covered || state.mode == Mode::Reading || previewing(state),
        KeyMode::Menu => covered,
        KeyMode::List | KeyMode::Text | KeyMode::Question => false,
    }
}

pub(in crate::update) fn page_message(
    state: &mut State,
    message: PageMessage<DocumentId>,
    ctx: &Ctx,
) -> Outcome {
    if let PageMessage::Key(key) = message {
        return key_pressed(state, key, ctx);
    }
    if message.goes_to_the_list() || message.goes_to_the_filter() {
        state.focus = Pane::List;
    }
    list_message(state, message, ctx)
}

fn key_pressed(state: &mut State, key: PageKey, ctx: &Ctx) -> Outcome {
    if let Some(form) = &state.compose {
        return if form.ask.is_some() {
            compose::ask_key(state, key, ctx)
        } else if key == PageKey::Escape {
            compose::escape(state)
        } else {
            nothing()
        };
    }
    if let Some(confirm) = state.confirm.as_mut() {
        return match confirm.question.key(key) {
            Answer::Yes => accept_delete(state, ctx),
            Answer::No => {
                state.confirm = None;
                nothing()
            }
            Answer::Open => nothing(),
        };
    }
    if state.target_pick.is_some() {
        return target_pick::key(state, key);
    }
    if state.filing.is_some() {
        return filing_ask::key(state, key, ctx);
    }
    if state.move_picker.is_some() {
        return picker_key(state, key, ctx);
    }
    if state.page.mode() == KeyMode::List {
        if state.mode == Mode::Reading {
            return reading_key(state, key, ctx);
        }
        if previewing(state) {
            return preview_key(state, key, ctx);
        }
        if key == PageKey::Enter && state.items.is_empty() && state.page.filter().is_empty() {
            return apply(state, Message::ShowPlan, ctx);
        }
    }
    if matches!(key, PageKey::NextStop { .. }) && state.page.mode() != KeyMode::Menu {
        let shut = state.page.shut().map(Message::Page);
        return (shut, vec![Action::SwitchPanel]);
    }
    list_message(state, PageMessage::Key(key), ctx)
}

/// The menu over the list: folders, mails, or the buttons of the question about a file that is
/// there already.
fn picker_key(state: &mut State, key: PageKey, ctx: &Ctx) -> Outcome {
    let Some(picker) = state.move_picker.as_mut() else {
        return nothing();
    };
    let is_conflict = matches!(picker.purpose, PickerPurpose::SaveConflict(_));
    match key {
        PageKey::Side { right, .. } if is_conflict => conflict_side(state, right),
        PageKey::NextStop { back } if is_conflict => conflict_side(state, !back),
        PageKey::Space if is_conflict => conflict_toggle_all(state),
        PageKey::Move(step) if !is_conflict => {
            let last = picker.folders.len().saturating_sub(1);
            picker.cursor = match step {
                Step::Up => picker.cursor.checked_sub(1).unwrap_or(last),
                Step::Down if picker.cursor >= last => 0,
                Step::Down => picker.cursor + 1,
                Step::First | Step::PageUp => 0,
                Step::Last | Step::PageDown => last,
            };
            nothing()
        }
        PageKey::Enter | PageKey::Space => {
            let chosen = picker
                .folders
                .get(picker.cursor)
                .map(|(folder, _)| folder.clone());
            chosen.map_or_else(nothing, |folder| pick_folder(state, folder, ctx))
        }
        PageKey::Escape | PageKey::Menu => {
            state.move_picker = None;
            nothing()
        }
        _ => nothing(),
    }
}

/// The mail read big: the arrows scroll its text and go on from its end to the earlier mails of
/// the sender; Up from the first of them goes back to the text.
fn reading_key(state: &mut State, key: PageKey, ctx: &Ctx) -> Outcome {
    let earlier = state.body().map_or(0, |body| body.earlier.len());
    match (key, state.earlier_cursor) {
        (PageKey::Move(Step::Down), None) if earlier > 0 => quiet(scroll_page_down_or(
            READ_ID,
            SCROLL_STEP,
            Message::EarlierReached,
        )),
        (PageKey::Move(step @ (Step::Up | Step::Down)), Some(at)) => {
            state.earlier_cursor = at
                .checked_add_signed(step.rows(1))
                .map(|next| next.min(earlier.saturating_sub(1)));
            quiet(row_into_view(READ_ID, FOCUSED_ROW_ID))
        }
        (PageKey::Move(step), _) => {
            state.earlier_cursor = None;
            scroll(READ_ID, step, ctx)
        }
        (PageKey::Enter, Some(at)) => open_earlier(state, at),
        (other, _) => reading_page_key(state, other, ctx),
    }
}

/// The text is at its end: the first earlier mail takes the cursor.
pub(in crate::update) fn earlier_reached(state: &mut State) -> Outcome {
    let has_earlier = state.body().is_some_and(|body| !body.earlier.is_empty());
    if state.mode == Mode::Reading && has_earlier && state.earlier_cursor.is_none() {
        state.earlier_cursor = Some(0);
    }
    quiet(row_into_view(READ_ID, FOCUSED_ROW_ID))
}

fn reading_page_key(state: &mut State, key: PageKey, ctx: &Ctx) -> Outcome {
    match key {
        PageKey::NextStop { .. } => {
            state.show_source = !state.show_source;
            nothing()
        }
        PageKey::Menu => list_message(state, PageMessage::Key(key), ctx),
        PageKey::Escape if state.back_to_list => {
            state.mode = Mode::List;
            state.back_to_list = false;
            nothing()
        }
        PageKey::Escape => ask(Action::Closed),
        _ => nothing(),
    }
}

/// The mail in the other panel has the keys: the arrows walk its attachments, or scroll it.
fn preview_key(state: &mut State, key: PageKey, ctx: &Ctx) -> Outcome {
    let attachments = state.body().map_or(0, |body| body.attachments.len());
    match key {
        PageKey::Move(step @ (Step::Up | Step::Down)) if attachments > 0 => {
            state.attachment_cursor = state
                .attachment_cursor
                .saturating_add_signed(step.rows(1))
                .min(attachments - 1);
            nothing()
        }
        PageKey::Move(step) => scroll(PREVIEW_ID, step, ctx),
        PageKey::Enter => open_big(state),
        PageKey::NextStop { .. } => ask(Action::SwitchPanel),
        PageKey::Menu | PageKey::Escape => list_message(state, PageMessage::Key(key), ctx),
        _ => nothing(),
    }
}

fn scroll(id: &'static str, step: Step, ctx: &Ctx) -> Outcome {
    let page = (ctx.window.height * 0.7).max(SCROLL_STEP);
    quiet(match step {
        Step::Up => scroll_page_by(id, -SCROLL_STEP),
        Step::Down => scroll_page_by(id, SCROLL_STEP),
        Step::PageUp => scroll_page_by(id, -page),
        Step::PageDown => scroll_page_by(id, page),
        Step::First => scroll_page_to_edge(id, false),
        Step::Last => scroll_page_to_edge(id, true),
    })
}

fn list_message(state: &mut State, message: PageMessage<DocumentId>, ctx: &Ctx) -> Outcome {
    let (task, asked) = state.page.update(message, &state.stops);
    let (more, actions) = match asked {
        Asked::Open(_) => open_preview(state),
        Asked::MenuFor(id) => {
            let menu = item_of(state, id).map(|item| row_menu(state, item, ctx));
            menu.map_or_else(nothing, |groups| {
                quiet(state.page.show_menu(groups).map(Message::Page))
            })
        }
        Asked::Send(sent) => apply(state, sent, ctx),
        Asked::Escape => leave(state),
        Asked::Nothing | Asked::MarkGroup(_) => nothing(),
    };
    (Task::batch([task.map(Message::Page), more]), actions)
}

/// Escape in the list: the mail in the other panel closes first, then the filter, then the tab.
fn leave(state: &mut State) -> Outcome {
    let closes_preview = state.preview_open && state.mode == Mode::List;
    if closes_preview {
        state.preview_open = false;
        state.focus = Pane::List;
    }
    if state.page.leaves(closes_preview) {
        ask(Action::Closed)
    } else if closes_preview {
        ask(Action::ClosedPreview)
    } else {
        nothing()
    }
}

/// The mail opens in the other panel, which keeps its folder underneath, and the keys go there.
fn open_preview(state: &mut State) -> Outcome {
    state.preview_open = true;
    state.focus = Pane::Preview;
    state.attachment_cursor = 0;
    ask(Action::OpenedPreview)
}

/// The mail is read big, and Esc comes back to this list on this mail.
pub(in crate::update) fn open_big(state: &mut State) -> Outcome {
    if state.current().is_some() {
        state.mode = Mode::Reading;
        state.back_to_list = true;
        state.focus = Pane::List;
    }
    nothing()
}

/// The earlier mail of the sender at `place` is read in this tab.
pub(in crate::update) fn open_earlier(state: &State, place: usize) -> Outcome {
    state
        .body()
        .and_then(|body| body.earlier.get(place))
        .map_or_else(nothing, |earlier| ask(Action::ShowMail(earlier.id)))
}

fn item_of(state: &State, id: DocumentId) -> Option<&MailItem> {
    state.items.iter().find(|item| item.id == id)
}

fn row_menu(
    state: &State,
    item: &MailItem,
    ctx: &Ctx,
) -> Vec<Vec<ncrs_ui_kit::page::list_page::MenuItem<Message>>> {
    menu_groups(
        item,
        plan_source(state, ctx).is_some(),
        state.mode == Mode::Reading,
        &ctx.keys,
    )
}

/// An entry of the menu of a row: on a marked row it means all marked mails, else this one. The
/// list may have changed while the menu was open, so the entry is looked up again.
pub(in crate::update) fn on_row(
    state: &mut State,
    entry: RowEntry,
    id: DocumentId,
    ctx: &Ctx,
) -> Outcome {
    let Some(item) = item_of(state, id).cloned() else {
        return nothing();
    };
    let picked = Message::OnRow(entry, id);
    let offered = row_menu(state, &item, ctx)
        .into_iter()
        .flatten()
        .any(|offer| offer.message.as_ref() == Some(&picked));
    if !offered {
        state.failure = Some(refusal(state, &item));
        return nothing();
    }
    let mails = if state.is_marked(id) {
        targets(state)
    } else {
        vec![item.clone()]
    };
    match entry {
        RowEntry::Read => {
            state.page.list_mut().move_to(id);
            open_big(state)
        }
        RowEntry::Move => ask_move(state, &mails),
        RowEntry::File => filing_ask::open(state, &mails, ctx),
        RowEntry::Delete => ask_delete(state, &mails),
        RowEntry::SaveAttachments => ask_save(state, &mails, ctx),
        RowEntry::ShowPlan => apply(state, Message::ShowPlan, ctx),
        RowEntry::RuleFromMail => ask(Action::RuleFromMail(item.reference())),
    }
}

//! What the shared page keys do in the search, by what has the keyboard.

use iced::Task;
use ncrs_index::Origin;
use ncrs_ui_kit::focus::release_focus;
use ncrs_ui_kit::page::keys::{PageKey, Step};

use super::{cursor_activation, update_view};
use crate::action::Action;
use crate::ctx::Ctx;
use crate::message::SearchMessage;
use crate::state::Search;
use crate::view_state::SearchField;

type Outcome = (Task<SearchMessage>, Option<Action>);

pub(in crate::update) fn press(search: &mut Search, key: PageKey, ctx: &Ctx) -> Outcome {
    let rows = search.rows;
    let Some(view) = search.view.as_mut() else {
        return (Task::none(), None);
    };
    let on_the_hits = view.focused == SearchField::List;
    match key {
        PageKey::Extend(Step::Up) if on_the_hits => view.tag_and_move(-1, rows),
        PageKey::Extend(Step::Down) if on_the_hits => view.tag_and_move(1, rows),
        PageKey::Move(step) | PageKey::Extend(step) => match step {
            Step::Up => view.move_cursor(-1, rows),
            Step::Down => view.move_cursor(1, rows),
            Step::PageUp => view.page(-1, rows),
            Step::PageDown => view.page(1, rows),
            Step::First => view.first(rows),
            Step::Last => view.last(rows),
        },
        PageKey::Space if on_the_hits => view.tag_and_move(1, rows),
        PageKey::MarkAll if on_the_hits => view.tag_all(),
        PageKey::Space | PageKey::MarkAll => {}
        PageKey::Side { right, .. } => {
            if view.focused == SearchField::Origin {
                view.origin_chosen = true;
                let next = neighbour(view.origin, right);
                return (search.origin_changed(next, ctx), None);
            }
        }
        PageKey::Enter if !on_the_hits => return (to_list(search, ctx), None),
        PageKey::Enter => {
            let Some(fix) = view.empty_fix() else {
                return (Task::none(), view.cursor.map(|_| cursor_activation(view)));
            };
            return update_view(search, fix.message(), ctx);
        }
        PageKey::Escape if !on_the_hits => {
            view.focused = SearchField::List;
            return (release_focus(), None);
        }
        PageKey::Escape if view.escape_folds_more() => {
            view.more_requested = false;
            search.refresh_rows(ctx);
        }
        PageKey::Escape => return (Task::none(), Some(Action::Close)),
        PageKey::Find => {
            view.focused = view.content_field();
            return (search.focus_field(), None);
        }
        PageKey::Menu if !on_the_hits => {}
        PageKey::Menu => {
            let Some(cursor) = view.cursor.filter(|_| view.cursor_target().is_some()) else {
                return (Task::none(), None);
            };
            // The menu is about this file, whatever hits still come in above it.
            view.select_row(cursor, rows);
            return (Task::none(), Some(Action::OpenMenuAtCursor));
        }
        PageKey::NextStop { back } => {
            let Some(stop) = view.next_stop(back, ctx.side_is_remote) else {
                view.focused = SearchField::List;
                return (release_focus(), Some(Action::SwitchPanel));
            };
            view.focused = stop;
            return (search.focus_field(), None);
        }
    }
    (Task::none(), None)
}

/// Enter in a text field. A folder that was missing is looked for once more, and the keys stay in
/// its field while it is still missing.
pub(in crate::update) fn to_list(search: &mut Search, ctx: &Ctx) -> Task<SearchMessage> {
    let missing = search
        .view
        .as_ref()
        .filter(|view| view.focused == SearchField::Folder && view.folder_missing)
        .map(|view| view.folder_text.clone());
    let searched = missing.map_or_else(Task::none, |typed| {
        update_view(search, SearchMessage::FolderChanged(typed), ctx).0
    });
    let Some(view) = search.view.as_mut() else {
        return searched;
    };
    if view.focused == SearchField::Folder && view.folder_missing {
        return searched;
    }
    view.focused = SearchField::List;
    Task::batch([searched, release_focus()])
}

/// The origin beside `chosen`; the first and the last one have only one.
fn neighbour(chosen: Origin, right: bool) -> Origin {
    let at = Origin::CHOICES.iter().position(|origin| *origin == chosen);
    let next = at.and_then(|here| {
        if right {
            here.checked_add(1)
        } else {
            here.checked_sub(1)
        }
    });
    next.and_then(|place| Origin::CHOICES.get(place).copied())
        .unwrap_or(chosen)
}

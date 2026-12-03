use iced::widget::operation;
use iced::Task;
use ncrs_index::Origin;
use ncrs_ui_kit::focus::release_focus;

use crate::action::Action;
use crate::ctx::Ctx;
use crate::filters::{Facet, SearchFilters};
use crate::message::SearchMessage;
use crate::state::Search;
use crate::view::{field_id, NAMES_ID, QUERY_ID};
use crate::view_state::{resolve_folder, SearchField, SearchView};

/// Tagging comes from the keys only, and the keys are the panel's when the
/// other one is active. The toggles are not guarded the same way: a click on
/// one has to work from the other panel and activates this one.
pub fn needs_keys(message: &SearchMessage) -> bool {
    matches!(
        message,
        SearchMessage::ToggleTag
            | SearchMessage::TagMove(_)
            | SearchMessage::TagAll
            | SearchMessage::ClearTags
    )
}

/// Using the view makes its panel the active one; what runs by itself does
/// not.
pub fn activates_panel(message: &SearchMessage) -> bool {
    !matches!(
        message,
        SearchMessage::Events { .. }
            | SearchMessage::IndexRan { .. }
            | SearchMessage::SnippetsLoaded { .. }
            | SearchMessage::MailsRan { .. }
            | SearchMessage::MailRemoved(_)
            | SearchMessage::ProvenanceLoaded(_)
            | SearchMessage::ReportUpdated(_)
            | SearchMessage::Debounced(_)
            | SearchMessage::Close
            | SearchMessage::Scrolled(_)
    )
}

/// Enter or a double click: a mail opens in the mail view, a file is shown.
fn cursor_activation(view: &SearchView) -> Action {
    view.cursor_mail()
        .map_or(Action::ActivateCursor, Action::ShowMail)
}

/// Handles `message`; whatever it moved into view is then looked up for its
/// mail and filing facts, in one batch.
pub fn update(
    search: &mut Search,
    message: SearchMessage,
    ctx: &Ctx,
) -> (Task<SearchMessage>, Option<Action>) {
    let (task, action) = update_view(search, message, ctx);
    if !search.open {
        return (task, action);
    }
    let provenance = search.request_provenance(ctx);
    (Task::batch([task, provenance]), action)
}

fn update_view(
    search: &mut Search,
    message: SearchMessage,
    ctx: &Ctx,
) -> (Task<SearchMessage>, Option<Action>) {
    if !search.open {
        return (Task::none(), None);
    }
    if needs_keys(&message) && !ctx.has_keys {
        return (Task::none(), None);
    }
    let rows = search.rows;
    let Some(view) = search.view.as_mut() else {
        return (Task::none(), None);
    };
    let only = |task| (task, None);
    match message {
        SearchMessage::QueryChanged(text) => {
            view.query = text;
            view.focused = SearchField::Query;
            only(search.schedule())
        }
        SearchMessage::NamesChanged(text) => {
            view.names = text;
            view.focused = SearchField::Names;
            only(search.schedule())
        }
        SearchMessage::ToggleInFiles => {
            view.in_files = !view.in_files;
            view.focused = if view.in_files {
                SearchField::Query
            } else {
                SearchField::Names
            };
            let focus = operation::focus(field_id(view.focused));
            search.refresh_rows(ctx);
            only(Task::batch([search.schedule(), focus]))
        }
        SearchMessage::ExcludeChanged(text) => {
            view.exclude = text;
            view.focused = SearchField::Exclude;
            only(search.schedule())
        }
        // A server's folder is not one this computer can walk or choose.
        SearchMessage::FolderChanged(_)
        | SearchMessage::ChooseFolder
        | SearchMessage::FolderPicked(_)
            if ctx.side_is_remote =>
        {
            only(Task::none())
        }
        SearchMessage::FolderChanged(text) => {
            view.focused = SearchField::Folder;
            match resolve_folder(&text, &view.relative_base, &ctx.home) {
                Some(folder) => {
                    view.root = folder;
                    view.folder_missing = false;
                    view.folder_text = text;
                    only(search.schedule())
                }
                None => {
                    view.folder_text = text;
                    view.folder_missing = true;
                    search.stop_and_clear();
                    only(Task::none())
                }
            }
        }
        SearchMessage::ChooseFolder => (Task::none(), Some(Action::PickFolder(view.root.clone()))),
        SearchMessage::FolderPicked(Some(folder)) => {
            view.set_root(folder);
            only(search.schedule())
        }
        SearchMessage::FolderPicked(None) => only(Task::none()),
        SearchMessage::AppendToQuery(typed) => {
            let id = if view.in_files && view.focused == SearchField::Query {
                view.query.push_str(&typed);
                QUERY_ID
            } else {
                view.names.push_str(&typed);
                view.focused = SearchField::Names;
                NAMES_ID
            };
            let scheduled = search.schedule();
            only(Task::batch([
                scheduled,
                operation::focus(id).chain(operation::move_cursor_to_end(id)),
            ]))
        }
        SearchMessage::ToggleCase | SearchMessage::ToggleWholeWord | SearchMessage::ToggleRegex
            if view.is_filtered() =>
        {
            only(Task::none())
        }
        SearchMessage::ToggleCase => {
            view.case_sensitive = !view.case_sensitive;
            only(search.schedule())
        }
        SearchMessage::ToggleWholeWord => {
            view.whole_word = !view.whole_word;
            only(search.schedule())
        }
        SearchMessage::ToggleRegex => {
            view.regex = !view.regex;
            only(search.schedule())
        }
        SearchMessage::ToggleTag => {
            view.tag_and_move(1, rows);
            only(Task::none())
        }
        SearchMessage::TagMove(delta) => {
            view.tag_and_move(delta, rows);
            only(Task::none())
        }
        SearchMessage::TagAll => {
            view.tag_all();
            only(Task::none())
        }
        SearchMessage::ClearTags => {
            view.tagged.clear();
            only(Task::none())
        }
        SearchMessage::Debounced(generation) => {
            if generation == view.generation {
                only(search.start(generation, ctx))
            } else {
                only(Task::none())
            }
        }
        SearchMessage::Events { generation, events } => {
            if generation == view.generation {
                view.apply_events(events);
                view.ensure_visible(rows);
                if !view.running {
                    search.handle = None;
                }
            }
            only(Task::none())
        }
        SearchMessage::Close => (Task::none(), Some(Action::Close)),
        // A list taken while the search runs would hold only the hits so far.
        SearchMessage::OpenHitList(_) if view.running => only(Task::none()),
        SearchMessage::OpenHitList(side) => (Task::none(), Some(Action::OpenHitList(side))),
        SearchMessage::OpenAccounts => (Task::none(), Some(Action::OpenAccounts)),
        SearchMessage::SetUpIndex => (Task::none(), Some(Action::SetUpIndex)),
        SearchMessage::IndexRan { generation, result } => {
            let Some(filters) = view
                .filters
                .as_mut()
                .filter(|filters| filters.is_current(generation))
            else {
                return only(Task::none());
            };
            match result {
                Ok(hits) => filters.ran(hits),
                Err(detail) => filters.failed(detail),
            }
            if view.is_filtered() {
                let shown_rows = search.rows;
                if let Some(kept) = search.view.as_mut() {
                    kept.mirror_index(shown_rows);
                }
                search.refresh_rows(ctx);
                return only(search.request_snippets(ctx));
            }
            search.refresh_rows(ctx);
            only(Task::none())
        }
        SearchMessage::SnippetsLoaded { generation, result } => {
            if let (Some(filters), Ok(found)) = (
                view.filters
                    .as_mut()
                    .filter(|filters| filters.is_current(generation)),
                result,
            ) {
                filters.add_snippets(found);
                if view.is_filtered() {
                    view.mirror_index(rows);
                }
            }
            only(Task::none())
        }
        SearchMessage::RemoveMailFromIndex(index) => {
            let (Some(id), Some(access)) = (
                view.mail_at(index).map(|found| found.hit.id),
                ctx.index.clone(),
            ) else {
                return only(Task::none());
            };
            only(Task::perform(
                tokio::task::spawn_blocking(move || access.remove_gone_mail(id)),
                |joined| {
                    SearchMessage::MailRemoved(joined.unwrap_or_else(|join| Err(join.to_string())))
                },
            ))
        }
        // A mail that stays (an error, or the server has it again) shows up
        // again in the search that follows.
        SearchMessage::MailRemoved(_) => only(search.restart(ctx)),
        SearchMessage::ProvenanceLoaded(result) => {
            if let Ok(found) = result {
                view.add_provenance(found);
            }
            only(Task::none())
        }
        SearchMessage::MailsRan { generation, result } => {
            if view.mail.is_current(generation) {
                match result {
                    Ok(hits) => view.mail_ran(hits),
                    Err(detail) => view.mail_failed(detail),
                }
                view.ensure_visible(rows);
                search.refresh_rows(ctx);
            }
            only(Task::none())
        }
        SearchMessage::SetOrigin(origin) => {
            view.focused = SearchField::Origin;
            only(Task::batch([
                search.origin_changed(origin, ctx),
                release_focus(),
            ]))
        }
        SearchMessage::OriginStep(step) => {
            if view.focused != SearchField::Origin {
                return only(Task::none());
            }
            let at = Origin::CHOICES
                .iter()
                .position(|origin| *origin == view.origin)
                .unwrap_or_default();
            let next = Origin::CHOICES
                .get(at.saturating_add_signed(step))
                .copied()
                .unwrap_or(view.origin);
            only(search.origin_changed(next, ctx))
        }
        SearchMessage::FocusOrigin => {
            if view.filters.is_none() {
                return only(Task::none());
            }
            view.focused = SearchField::Origin;
            only(search.focus_field())
        }
        SearchMessage::ToggleMailFacet(value) => {
            view.toggle_mail_facet(value);
            view.ensure_visible(rows);
            only(Task::none())
        }
        SearchMessage::ClearMailFacet(facet) => {
            view.clear_mail_facet(facet);
            view.ensure_visible(rows);
            only(Task::none())
        }
        SearchMessage::ToggleFacet(value) => {
            if let Some(filters) = view.filters.as_mut() {
                filters.toggle(value);
            }
            only(search.filters_changed(ctx))
        }
        SearchMessage::ClearFacet(facet) => {
            if let Some(filters) = view.filters.as_mut() {
                filters.clear(facet);
            }
            only(search.filters_changed(ctx))
        }
        SearchMessage::ClearFilters => {
            if let Some(filters) = view.filters.as_mut() {
                for facet in [
                    Facet::Year,
                    Facet::Sender,
                    Facet::Recipient,
                    Facet::Kind,
                    Facet::Tags,
                ] {
                    filters.clear(facet);
                }
            }
            only(search.filters_changed(ctx))
        }
        SearchMessage::SaveAsReport => {
            let unsaved = view
                .filters
                .as_ref()
                .filter(|filters| filters.can_save_as_report())
                .map(SearchFilters::spec);
            if unsaved.is_none() {
                return only(Task::none());
            }
            (
                Task::none(),
                Some(Action::HandToReports {
                    unsaved,
                    report: None,
                }),
            )
        }
        SearchMessage::UpdateReport => {
            let Some((id, spec)) = view
                .filters
                .as_ref()
                .and_then(|filters| Some((filters.report()?, filters.spec())))
            else {
                return only(Task::none());
            };
            let Some(access) = ctx.index.clone() else {
                return only(Task::none());
            };
            only(Task::perform(
                tokio::task::spawn_blocking(move || access.replace_spec(id, &spec)),
                |joined| {
                    let result = joined.unwrap_or_else(|join| Err(join.to_string()));
                    SearchMessage::ReportUpdated(result)
                },
            ))
        }
        SearchMessage::ReportUpdated(result) => match result {
            Ok(()) => {
                let report = view.filters.as_ref().and_then(SearchFilters::report);
                (
                    Task::none(),
                    Some(Action::HandToReports {
                        unsaved: None,
                        report,
                    }),
                )
            }
            Err(detail) => {
                if let Some(filters) = view.filters.as_mut() {
                    filters.failed(detail);
                }
                only(Task::none())
            }
        },
        SearchMessage::Move(delta) => {
            view.move_cursor(delta, rows);
            only(Task::none())
        }
        SearchMessage::Page(direction) => {
            view.page(direction, rows);
            only(Task::none())
        }
        SearchMessage::First => {
            view.first(rows);
            only(Task::none())
        }
        SearchMessage::Last => {
            view.last(rows);
            only(Task::none())
        }
        SearchMessage::Activate => (Task::none(), Some(cursor_activation(view))),
        SearchMessage::RowClicked(index) => {
            view.select_row(index, rows);
            only(release_focus())
        }
        SearchMessage::RowActivated(index) => {
            view.select_row(index, rows);
            (Task::none(), Some(cursor_activation(view)))
        }
        SearchMessage::ToggleTagAt(index) => {
            view.select_row(index, rows);
            view.tag_and_move(0, rows);
            only(release_focus())
        }
        // The menu is the files'; a mail has none yet.
        SearchMessage::ContextAt(index) if view.mail_at(index).is_some() => {
            view.select_row(index, rows);
            only(release_focus())
        }
        SearchMessage::ContextAt(index) => {
            // As in the panel: a click outside the tags drops them, so the
            // menu cannot act on files the user did not point at.
            if !view.is_tagged(index) {
                view.tagged.clear();
            }
            view.select_row(index, rows);
            (Task::none(), Some(Action::OpenContextMenu))
        }
        SearchMessage::Scrolled(delta) => {
            view.scroll(delta, rows);
            only(Task::none())
        }
    }
}

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::path::PathBuf;

use iced::Task;
use ncrs_space::decide::DownloadGroups;
use ncrs_space::{InstalledApp, VersionRelation};
use ncrs_ui_kit::page::list_page::{Asked, MenuItem, PageMessage};

use super::{
    stop_of, stops_of, DecideGroup, DecideGroupKind, DecideItem, DecideKey, DecideNotice,
    DecideReason, DecideState,
};
use crate::action::Action;
use crate::ctx::Ctx;
use crate::message::{Message, Ui};
use crate::tasks;
use crate::update::{nothing, Outcome};

/// Opens the pane for a folder of the overview and reads it off the UI thread. An open pane
/// keeps its lists: they know the room they are drawn in.
pub fn open(
    slot: &mut Option<DecideState>,
    folder: PathBuf,
    is_downloads: bool,
    ctx: &Ctx,
) -> Outcome {
    let mut pane = DecideState::new(folder, is_downloads);
    if let Some(mut earlier) = slot.take() {
        earlier.page.start_over();
        earlier.side.list_mut().move_to(pane.folder.clone());
        pane.page = earlier.page;
        pane.side = earlier.side;
    }
    let task = load(&pane, ctx);
    *slot = Some(pane);
    (task, Vec::new())
}

/// Reads the folder of the pane.
pub fn load(pane: &DecideState, ctx: &Ctx) -> Task<Message> {
    tasks::load_decide(
        pane.folder.clone(),
        pane.is_downloads,
        ctx.home.clone(),
        ctx.settings.never_touch.clone(),
    )
}

/// A key or the pointer in the items.
pub fn list(pane: &mut DecideState, message: PageMessage<DecideKey>) -> Outcome {
    let stops = pane.stops();
    let hidden: Vec<(DecideKey, DecideKey)> = pane
        .groups
        .iter()
        .filter_map(|group| {
            let first = group.items.get(pane.shown_len(group))?;
            let first_key = DecideKey::Item(first.item.path.clone());
            Some((DecideKey::More(group.kind), first_key))
        })
        .collect();
    let (mut task, asked) = pane.page.update(message, &stops);
    match asked {
        Asked::Open(item) => {
            if let Some(stop) = stops.iter().find(|stop| stop.key == item) {
                pane.page.list_mut().toggle_row(stop);
            }
        }
        Asked::MarkGroup(DecideKey::Head(kind)) => {
            if let Some(group) = pane.groups.iter().find(|group| group.kind == kind) {
                pane.page.list_mut().toggle_rows(&stops_of(group));
            }
        }
        Asked::MarkGroup(more) => pane.page.list_mut().flip(more),
        Asked::MenuFor(DecideKey::Item(path)) => {
            let show = MenuItem {
                label: ncrs_i18n::Msg::SpaceShowInPanel.into(),
                key: String::new(),
                message: Some(Message::Ui(Ui::ShowInPanel(path))),
                is_danger: false,
            };
            task = Task::batch([task, pane.page.show_menu(vec![vec![show]])]);
        }
        Asked::Send(Message::Ui(Ui::ShowInPanel(path))) if pane.item(&path).is_some() => {
            return (task.map(Message::Pane), vec![Action::ShowInPanel(path)]);
        }
        Asked::MenuFor(_) | Asked::Send(_) | Asked::Nothing | Asked::Escape => {}
    }
    if let Some((_, first)) = hidden.into_iter().find(|(more, _)| pane.is_open(more)) {
        pane.page.list_mut().move_to(first);
        task = Task::batch([task, pane.page.into_view()]);
    }
    (task.map(Message::Pane), Vec::new())
}

/// Puts the chosen files in the trash.
pub fn trash(pane: &mut DecideState, ctx: &Ctx) -> Outcome {
    let items = pane.chosen_items();
    if items.is_empty() || pane.trashing {
        return nothing();
    }
    // Before `trashing`: a refusal gets no answer that would reset it.
    if !ctx.changes_allowed {
        return (Task::none(), vec![Action::RefusedLocked]);
    }
    pane.trashing = true;
    let action = Action::TrashOwn {
        root: pane.folder.clone(),
        items,
        empty_after: pane.empty_after && ctx.trash_can_purge,
    };
    (Task::none(), vec![action])
}

/// The app put these files in the trash: they leave the list with their ticks.
pub fn trashed(pane: &mut DecideState, paths: &[PathBuf], emptied: bool) {
    pane.trashing = false;
    let mut bytes: u64 = 0;
    for group in &mut pane.groups {
        group.items.retain(|entry| {
            let gone = paths.contains(&entry.item.path);
            if gone {
                bytes = bytes.saturating_add(entry.item.size);
            }
            !gone
        });
    }
    pane.groups.retain(|group| !group.items.is_empty());
    pane.page
        .list_mut()
        .retain(|key| !matches!(key, DecideKey::Item(path) if paths.contains(path)));
    pane.notice = Some(DecideNotice::Trashed {
        count: paths.len(),
        bytes,
        emptied,
    });
}

/// The items of a sorted folder as groups. An item that was in the list before stays as the user
/// left it, also when it is in another group now.
pub fn fill(pane: &mut DecideState, sorted: DownloadGroups) {
    let mut groups = Vec::new();
    let mut add = |kind: DecideGroupKind, items: Vec<DecideItem>| {
        if !items.is_empty() {
            groups.push(DecideGroup { kind, items });
        }
    };
    add(
        DecideGroupKind::Installed,
        sorted
            .installed
            .into_iter()
            .map(|matched| {
                let app = matched.installed.unwrap_or(InstalledApp {
                    path: matched.with,
                    version: None,
                    installer_version: None,
                    relation: VersionRelation::Unknown,
                });
                DecideItem {
                    item: matched.item,
                    reason: DecideReason::Installed(app),
                }
            })
            .collect(),
    );
    add(
        DecideGroupKind::Unpacked,
        sorted
            .unpacked
            .into_iter()
            .map(|matched| DecideItem {
                item: matched.item,
                reason: DecideReason::Unpacked(matched.with),
            })
            .collect(),
    );
    let in_downloads = sorted.duplicates.into_iter().flat_map(|set| {
        let kept = set.keep.path;
        set.extra.into_iter().map(move |item| DecideItem {
            item,
            reason: DecideReason::Duplicate(kept.clone()),
        })
    });
    let elsewhere = sorted.elsewhere.into_iter().map(|matched| DecideItem {
        item: matched.item,
        reason: DecideReason::Duplicate(matched.with),
    });
    add(
        DecideGroupKind::Duplicates,
        in_downloads.chain(elsewhere).collect(),
    );
    add(
        DecideGroupKind::UntouchedYear,
        sorted
            .untouched_year
            .into_iter()
            .map(|item| DecideItem {
                item,
                reason: DecideReason::Untouched,
            })
            .collect(),
    );
    add(
        DecideGroupKind::Rest,
        sorted
            .rest
            .into_iter()
            .map(|item| DecideItem {
                item,
                reason: DecideReason::Rest,
            })
            .collect(),
    );
    let known: HashMap<PathBuf, bool> = pane
        .groups
        .iter()
        .flat_map(|group| group.items.iter().map(move |entry| (group.kind, entry)))
        .map(|(kind, entry)| (entry.item.path.clone(), pane.is_chosen(kind, entry)))
        .collect();
    for group in &groups {
        for entry in &group.items {
            let was_chosen = known.get(&entry.item.path);
            if was_chosen.is_some_and(|was| *was != pane.is_chosen(group.kind, entry)) {
                let stop = stop_of(group.kind, entry);
                pane.page.list_mut().toggle_row(&stop);
            }
        }
    }
    pane.groups = groups;
    pane.loaded = true;
}

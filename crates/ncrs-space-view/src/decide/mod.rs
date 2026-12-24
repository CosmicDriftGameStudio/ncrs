//! The decide pane (#379): the items of Downloads sorted by reason, or the items of a big
//! folder, and the choice of what goes to the trash. Nothing here deletes; the trash run
//! is an action of the app, so undo brings the files back.

mod side;
mod update;

use std::path::PathBuf;

use ncrs_filing::execute::OwnTrashItem;
use ncrs_space::decide::DownloadItem;
use ncrs_ui_kit::kit::Check;
use ncrs_ui_kit::page::list_model::Stop;
use ncrs_ui_kit::page::list_page::ListPage;
use ncrs_ui_kit::theme::size;

use crate::message::Message;

pub use ncrs_space::InstalledApp;

pub use side::{open_row, stops as side_stops, update as side_update};
pub use update::{fill, list, load, open, trash, trashed};

/// The id of the scrollable around the items.
pub const DECIDE_LIST_ID: &str = "space-decide-list";
/// The id of the scrollable around the overview beside the list.
pub const DECIDE_SIDE_ID: &str = "space-decide-side";

/// A group with more rows than this shows only [`ROWS_SHOWN`] of them and a row for the rest.
const ROWS_BEFORE_MORE: usize = 8;
const ROWS_SHOWN: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DecideGroupKind {
    Installed,
    Unpacked,
    Duplicates,
    UntouchedYear,
    Rest,
}

impl DecideGroupKind {
    /// Only what exists somewhere else is chosen from the start.
    pub const fn is_chosen_from_the_start(self) -> bool {
        matches!(self, Self::Installed | Self::Unpacked | Self::Duplicates)
    }
}

/// Why an item is offered; the checks come from facts the scan found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecideReason {
    /// The app the installer is for is installed.
    Installed(InstalledApp),
    /// The archive is unpacked into this folder.
    Unpacked(PathBuf),
    /// The same content lies at this path, which stays.
    Duplicate(PathBuf),
    Untouched,
    Rest,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecideItem {
    pub item: DownloadItem,
    pub reason: DecideReason,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecideGroup {
    pub kind: DecideGroupKind,
    pub items: Vec<DecideItem>,
}

/// The parts of the page the keys can be in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecideArea {
    /// The narrow overview on the left of the decide pane.
    Side,
    List,
}

/// One stop of the keyboard in the list.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum DecideKey {
    Head(DecideGroupKind),
    Item(PathBuf),
    /// The row that opens the rest of a long group.
    More(DecideGroupKind),
}

/// What the pane tells after a trash run or an undo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecideNotice {
    Trashed {
        count: usize,
        bytes: u64,
        /// The trash was emptied right after: the space is free already.
        emptied: bool,
    },
    Undone {
        count: usize,
    },
}

#[derive(Debug)]
pub struct DecideState {
    pub folder: PathBuf,
    pub is_downloads: bool,
    pub groups: Vec<DecideGroup>,
    pub loaded: bool,
    pub page: ListPage<DecideKey, Message>,
    /// The overview beside the list.
    pub side: ListPage<PathBuf, Message>,
    pub empty_after: bool,
    /// A trash run is under way: a second press waits for its answer.
    pub trashing: bool,
    pub notice: Option<DecideNotice>,
}

/// An item as a stop of the list: only what exists somewhere else starts chosen.
fn stop_of(kind: DecideGroupKind, entry: &DecideItem) -> Stop<DecideKey> {
    let key = DecideKey::Item(entry.item.path.clone());
    Stop::row(key, 1, Some(kind.is_chosen_from_the_start()))
}

fn stops_of(group: &DecideGroup) -> Vec<Stop<DecideKey>> {
    let items = group.items.iter();
    items.map(|entry| stop_of(group.kind, entry)).collect()
}

impl DecideState {
    pub fn new(folder: PathBuf, is_downloads: bool) -> Self {
        let mut side = ListPage::new(DECIDE_SIDE_ID, size::ROW);
        side.list_mut().move_to(folder.clone());
        Self {
            folder,
            is_downloads,
            groups: Vec::new(),
            loaded: false,
            page: ListPage::new(DECIDE_LIST_ID, size::ROW_TALL),
            side,
            empty_after: false,
            trashing: false,
            notice: None,
        }
    }

    pub fn folder(&self) -> &std::path::Path {
        &self.folder
    }

    pub const fn is_downloads(&self) -> bool {
        self.is_downloads
    }

    pub const fn is_loaded(&self) -> bool {
        self.loaded
    }

    pub fn groups(&self) -> &[DecideGroup] {
        &self.groups
    }

    pub const fn empty_after(&self) -> bool {
        self.empty_after
    }

    pub const fn notice(&self) -> Option<DecideNotice> {
        self.notice
    }

    pub const fn is_trashing(&self) -> bool {
        self.trashing
    }

    pub fn is_chosen(&self, kind: DecideGroupKind, entry: &DecideItem) -> bool {
        self.page.list().is_on(&stop_of(kind, entry)) == Some(true)
    }

    /// The rest of the folder and the lines for the further items start shut.
    pub fn is_open(&self, head: &DecideKey) -> bool {
        let starts_open = matches!(head, DecideKey::Head(kind) if *kind != DecideGroupKind::Rest);
        self.page.list().is_open(head, starts_open)
    }

    /// How many items of the group show before the "more" row.
    pub fn shown_len(&self, group: &DecideGroup) -> usize {
        if group.items.len() <= ROWS_BEFORE_MORE || self.is_open(&DecideKey::More(group.kind)) {
            group.items.len()
        } else {
            ROWS_SHOWN
        }
    }

    /// The items of the group that are not shown: how many and how big.
    pub fn hidden_of(&self, group: &DecideGroup) -> (usize, u64) {
        let hidden = group.items.get(self.shown_len(group)..).unwrap_or_default();
        let bytes = hidden
            .iter()
            .fold(0, |sum: u64, entry| sum.saturating_add(entry.item.size));
        (hidden.len(), bytes)
    }

    /// The stops of the keyboard: a head per group, the shown items of the open ones and the
    /// "more" row of a long group.
    pub fn stops(&self) -> Vec<Stop<DecideKey>> {
        let mut stops = Vec::new();
        for group in &self.groups {
            let head = DecideKey::Head(group.kind);
            let open = self.is_open(&head);
            stops.push(Stop::head(head, 0, open));
            if !open {
                continue;
            }
            let shown = self.shown_len(group);
            stops.extend(stops_of(group).into_iter().take(shown));
            if shown < group.items.len() {
                stops.push(Stop::head(DecideKey::More(group.kind), 1, false));
            }
        }
        stops
    }

    pub fn cursor(&self) -> Option<DecideKey> {
        let stops = self.stops();
        self.page.list().cursor(&stops).map(|stop| stop.key.clone())
    }

    /// The item under the cursor; none on a head.
    pub fn cursor_item(&self) -> Option<&DecideItem> {
        match self.cursor()? {
            DecideKey::Item(path) => self.item(&path),
            DecideKey::Head(_) | DecideKey::More(_) => None,
        }
    }

    /// The group the cursor is in or on.
    pub fn cursor_group(&self) -> Option<DecideGroupKind> {
        match self.cursor()? {
            DecideKey::Head(kind) | DecideKey::More(kind) => Some(kind),
            DecideKey::Item(path) => self
                .groups
                .iter()
                .find(|group| group.items.iter().any(|entry| entry.item.path == path))
                .map(|group| group.kind),
        }
    }

    /// What "show in panel" opens: the item under the cursor, or the folder.
    pub fn panel_path(&self) -> &std::path::Path {
        self.cursor_item()
            .map_or(self.folder.as_path(), |entry| entry.item.path.as_path())
    }

    pub fn item(&self, path: &std::path::Path) -> Option<&DecideItem> {
        self.groups
            .iter()
            .flat_map(|group| group.items.iter())
            .find(|entry| entry.item.path == path)
    }

    /// The chosen items of all groups, also of the shut ones, in the order of the list.
    fn chosen(&self) -> impl Iterator<Item = &DecideItem> {
        self.groups.iter().flat_map(move |group| {
            let items = group.items.iter();
            items.filter(move |entry| self.is_chosen(group.kind, entry))
        })
    }

    pub fn chosen_count(&self) -> usize {
        self.chosen().count()
    }

    pub fn chosen_bytes(&self) -> u64 {
        self.chosen()
            .fold(0, |sum: u64, entry| sum.saturating_add(entry.item.size))
    }

    pub fn total_bytes(&self) -> u64 {
        self.groups
            .iter()
            .flat_map(|group| group.items.iter())
            .fold(0, |sum: u64, entry| sum.saturating_add(entry.item.size))
    }

    pub fn group_bytes(group: &DecideGroup) -> u64 {
        group
            .items
            .iter()
            .fold(0, |sum: u64, entry| sum.saturating_add(entry.item.size))
    }

    /// How many groups have something chosen, all or some of it.
    pub fn groups_chosen(&self) -> usize {
        self.groups
            .iter()
            .filter(|group| self.group_check(group) != Check::Off)
            .count()
    }

    /// Whether all, some or none of the group is chosen.
    pub fn group_check(&self, group: &DecideGroup) -> Check {
        self.page.list().check(&stops_of(group))
    }

    /// The chosen items as the trash run takes them.
    pub fn chosen_items(&self) -> Vec<OwnTrashItem> {
        self.chosen()
            .map(|entry| OwnTrashItem {
                path: entry.item.path.clone(),
                size: entry.item.size,
                modified: entry.item.modified,
            })
            .collect()
    }
}

//! The Platz page: when the drive counts as full, which folders ncrs may
//! delete as safe, which it never touches, and how deep it measures. Each
//! part is a card with its label in a column of its own.

use std::path::{Path, PathBuf};

use iced::widget::{row, Space};
use iced::Element;
use ncrs_config::space::{cloud_folders, Depth, SpaceSettings, DEPTH_CHOICES};
use ncrs_space::{CatalogId, Os};
use ncrs_ui_kit::kit::Check;
use ncrs_ui_kit::setting_rows::{button_row, card_title, pressable, status_text, RowLayout};
use ncrs_ui_kit::theme::spacing;

use super::*;
use crate::folders::AddAs;
use crate::message::DriveRow;

const WARN_FIELD_ID: &str = "space-warn-from";

/// What the safe-places list shows: one entry for one tool or a family of
/// them, switched together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Item {
    RustBuild,
    Sccache,
    PackageCaches,
    DerivedData,
    Simulators,
    Gradle,
    NodeModules,
    WindowsTemp,
}

const ITEMS: [Item; 8] = [
    Item::RustBuild,
    Item::Sccache,
    Item::PackageCaches,
    Item::DerivedData,
    Item::Simulators,
    Item::Gradle,
    Item::NodeModules,
    Item::WindowsTemp,
];

impl Item {
    fn members(self) -> &'static [CatalogId] {
        match self {
            Self::RustBuild => &[CatalogId::CargoTarget, CatalogId::CargoTargetHome],
            Self::Sccache => &[CatalogId::Sccache],
            Self::PackageCaches => &[
                CatalogId::CargoRegistryCache,
                CatalogId::Yarn,
                CatalogId::Npm,
                CatalogId::Bun,
                CatalogId::Pnpm,
                CatalogId::Pip,
                CatalogId::Homebrew,
            ],
            Self::DerivedData => &[CatalogId::DerivedData],
            Self::Simulators => &[CatalogId::UnavailableSimulators],
            Self::Gradle => &[CatalogId::Gradle],
            Self::NodeModules => &[CatalogId::NodeModulesStale],
            Self::WindowsTemp => &[CatalogId::WinTempOld],
        }
    }

    /// The entry stands on the line of the one before it.
    fn joined(self) -> bool {
        matches!(self, Self::Sccache | Self::Simulators)
    }

    fn texts(self) -> (Msg, Msg) {
        match self {
            Self::RustBuild => (
                Msg::SettingsSpaceItemRustBuild,
                Msg::SettingsSpaceItemRustBuildHint,
            ),
            Self::Sccache => (
                Msg::SettingsSpaceItemSccache,
                Msg::SettingsSpaceHintNextBuild,
            ),
            Self::PackageCaches => (
                Msg::SettingsSpaceItemPackages,
                Msg::SettingsSpaceHintNextInstall,
            ),
            Self::DerivedData => (
                Msg::SettingsSpaceItemDerivedData,
                Msg::SettingsSpaceHintNextBuild,
            ),
            Self::Simulators => (
                Msg::SettingsSpaceItemSimulators,
                Msg::SettingsSpaceItemSimulatorsHint,
            ),
            Self::Gradle => (
                Msg::SettingsSpaceItemGradle,
                Msg::SettingsSpaceHintNextBuild,
            ),
            Self::NodeModules => (
                Msg::SettingsSpaceItemNodeModules,
                Msg::SettingsSpaceHintNextInstall,
            ),
            Self::WindowsTemp => (Msg::SpaceCatalogWinTempOld, Msg::SpaceCatalogWinTempOldWhy),
        }
    }

    /// The entries of the catalog this system has and the build may touch.
    fn present(self, catalog: &[CatalogId]) -> Vec<CatalogId> {
        self.members()
            .iter()
            .copied()
            .filter(|id| catalog.contains(id))
            .collect()
    }
}

/// The entries of the list on this system, in the order they are shown.
fn listed_items(os: Os, sandboxed: bool) -> Vec<Item> {
    let catalog = listed_catalog(os, sandboxed);
    ITEMS
        .into_iter()
        .filter(|item| !item.present(&catalog).is_empty())
        .collect()
}

fn item_is_on(item: Item, catalog: &[CatalogId], current: &SpaceSettings) -> bool {
    item.present(catalog)
        .iter()
        .all(|id| !current.catalog_off.iter().any(|off| off == id.name()))
}

pub fn space_groups<'a>(view: &SettingsView<'a>) -> Vec<Group<'a>> {
    let lang = view.lang;
    let current = view
        .state
        .config()
        .map(|config| config.space.clone())
        .unwrap_or_default();
    let catalog = listed_catalog(Os::current(), view.state.sandboxed);
    let items = listed_items(Os::current(), view.state.sandboxed);
    let on = items
        .iter()
        .filter(|item| item_is_on(**item, &catalog, &current))
        .count();
    let safe_title = card_title(
        lang.text(Msg::SettingsSpaceSafeGroup),
        &fill_template(
            lang.text(Msg::SettingsSpaceSafeCount),
            &[
                ("{on}", &on.to_string()),
                ("{total}", &items.len().to_string()),
            ],
        ),
    );
    let protected = protected_entries(&current.never_touch, view.home);
    let never_title = card_title(
        lang.text(Msg::SettingsSpaceNeverGroup),
        &protected.len().to_string(),
    );
    let mut warning_rows = vec![warn_row(view)];
    warning_rows.extend(drive_rows(&current, view));
    let mut groups = vec![Group {
        intro: None,
        title: lang.text(Msg::SettingsSpaceWarningGroup).to_owned(),
        rows: warning_rows,
    }];
    let mut safe_rows = vec![SettingRow {
        layout: RowLayout::CardHead,
        ..SettingRow::text(
            lang.text(Msg::SettingsSpaceRegenerable).to_owned(),
            Some(lang.text(Msg::SettingsSpaceRegenerableIntro).to_owned()),
            Space::new().into(),
        )
    }];
    safe_rows.extend(
        items
            .iter()
            .map(|item| item_row(*item, &catalog, &current, view)),
    );
    let own_labels = current
        .own_regenerable
        .iter()
        .map(|folder| shown_path(folder, view.home))
        .collect();
    safe_rows.extend(folder_rows(
        own_labels,
        AddAs::SpaceRegenerable,
        lang.text(Msg::SettingsSpaceOwnRegenerable),
        true,
        view,
    ));
    let mut never_rows = vec![SettingRow {
        layout: RowLayout::CardHead,
        ..SettingRow::text(
            lang.text(Msg::SettingsSpaceProtected).to_owned(),
            None,
            Space::new().into(),
        )
    }];
    let protected_labels = protected
        .iter()
        .filter_map(|entry| match entry {
            Protected::Folder(position) => current
                .never_touch
                .get(*position)
                .map(|folder| format!("\u{2717} {}", shown_path(folder, view.home))),
            Protected::Cloud(_) => Some(format!(
                "\u{2717} {}",
                lang.text(Msg::SettingsSpaceCloudFolders)
            )),
        })
        .collect();
    never_rows.extend(folder_rows(
        protected_labels,
        AddAs::SpaceNeverTouch,
        lang.text(Msg::SettingsSpaceProtectedIntro),
        false,
        view,
    ));
    groups.extend([
        Group {
            intro: None,
            title: safe_title,
            rows: safe_rows,
        },
        Group {
            intro: None,
            title: never_title,
            rows: never_rows,
        },
    ]);
    if !view.state.sandboxed {
        let show_worktrees = changed(&current, |next| {
            next.show_worktrees = !current.show_worktrees
        });
        groups.push(Group {
            intro: None,
            title: lang.text(Msg::SettingsSpaceWorktreesGroup).to_owned(),
            rows: vec![
                SettingRow {
                    layout: RowLayout::Card,
                    ..SettingRow::text(
                        lang.text(Msg::SettingsSpaceWorktreesLabel).to_owned(),
                        None,
                        ticked(
                            current.show_worktrees,
                            show_worktrees.clone(),
                            lang.text(Msg::SettingsSpaceShowWorktrees).to_owned(),
                            view,
                        ),
                    )
                    .keyed(RowKey::Press(change(show_worktrees)))
                },
                SettingRow {
                    layout: RowLayout::Card,
                    ..SettingRow::text(
                        String::new(),
                        None,
                        status_text(
                            lang.text(Msg::SettingsSpaceWorktreesNote).to_owned(),
                            view.palette.dim_text,
                        ),
                    )
                },
            ],
        });
    }
    groups.push(Group {
        intro: None,
        title: lang.text(Msg::SettingsSpaceMeasureGroup).to_owned(),
        rows: vec![depth_row(&current, view), {
            let other_drives = changed(&current, |next| next.other_drives = !current.other_drives);
            SettingRow {
                layout: RowLayout::Card,
                ..SettingRow::text(
                    lang.text(Msg::SettingsSpaceDrives).to_owned(),
                    None,
                    ticked(
                        skips_other_drives(&current),
                        other_drives.clone(),
                        lang.text(Msg::SettingsSpaceOtherDrives).to_owned(),
                        view,
                    ),
                )
                .keyed(RowKey::Press(change(other_drives)))
            }
        }],
    });
    if view.state.sandboxed {
        groups.push(Group {
            intro: None,
            title: String::new(),
            rows: vec![store_note_row(view)],
        });
    }
    groups
}

/// The note of the App Store build with the button that grants the home folder at its right.
fn store_note_row<'a>(view: &SettingsView<'a>) -> SettingRow<'a> {
    let lang = view.lang;
    let buttons = vec![RowButton::new(
        lang.text(Msg::SettingsSpaceGrantHome),
        Some(SettingsMessage::AddFolder(AddAs::SpaceHome)),
        Tone::Secondary,
    )
    .with_key(kit::ENTER_KEY)];
    let build = |marked| button_row(None, &buttons, marked, view.palette);
    SettingRow {
        layout: RowLayout::Note,
        ..SettingRow::text(
            String::new(),
            Some(lang.text(Msg::SettingsSpaceStoreNote).to_owned()),
            build(None),
        )
        .with_buttons(pressable(&buttons), build)
    }
}

/// The tick box says "do not measure other drives", the stored setting says the opposite.
fn skips_other_drives(current: &SpaceSettings) -> bool {
    !current.other_drives
}

/// A tick box that switches `setting`, with its label after it.
fn ticked<'a>(
    on: bool,
    setting: SettingChange,
    label: String,
    view: &SettingsView<'a>,
) -> Element<'a, Message> {
    row![
        tick(on, setting, view),
        status_text(label, view.palette.text)
    ]
    .spacing(spacing::M)
    .align_y(iced::alignment::Vertical::Center)
    .into()
}

fn tick<'a>(on: bool, setting: SettingChange, view: &SettingsView<'a>) -> Element<'a, Message> {
    kit::checkbox(
        if on { Check::On } else { Check::Off },
        Some(change(setting)),
        view.palette,
    )
}

fn item_row<'a>(
    item: Item,
    catalog: &[CatalogId],
    current: &SpaceSettings,
    view: &SettingsView<'a>,
) -> SettingRow<'a> {
    let (name, hint) = item.texts();
    let on = item_is_on(item, catalog, current);
    let setting = SettingChange::Space(with_item_toggled(current, item, catalog));
    SettingRow {
        layout: if item.joined() {
            RowLayout::CardItemJoined
        } else {
            RowLayout::CardItem
        },
        ..SettingRow::text(
            view.lang.text(name).to_owned(),
            Some(view.lang.text(hint).to_owned()),
            tick(on, setting.clone(), view),
        )
        .keyed(RowKey::Press(change(setting)))
    }
}

/// `current` with every entry of `item` off when they were all on, else all on.
fn with_item_toggled(current: &SpaceSettings, item: Item, catalog: &[CatalogId]) -> SpaceSettings {
    let turn_off = item_is_on(item, catalog, current);
    let mut next = current.clone();
    for id in item.present(catalog) {
        let name = id.name();
        next.catalog_off.retain(|off| off != name);
        if turn_off {
            next.catalog_off.push(name.to_owned());
        }
    }
    next
}

/// One drive of the warning list: its name, whether the warning is on for it, and what is known of it.
struct DriveEntry<'d> {
    name: String,
    on: bool,
    measured: Option<&'d DriveRow>,
}

/// The drives the warning is for: the listed ones, or the drive of the home folder when none is listed.
fn warned_drives(current: &SpaceSettings, drives: &[DriveRow]) -> Vec<String> {
    match &current.warn_drives {
        None => drives
            .iter()
            .filter(|drive| drive.is_home)
            .map(|drive| drive.name.clone())
            .collect(),
        Some(listed) => listed.clone(),
    }
}

/// The connected drives, then the known and listed ones that are not connected.
fn drive_entries<'d>(current: &SpaceSettings, drives: &'d [DriveRow]) -> Vec<DriveEntry<'d>> {
    let warned = warned_drives(current, drives);
    let mut entries: Vec<DriveEntry<'d>> = drives
        .iter()
        .map(|drive| DriveEntry {
            on: warned.contains(&drive.name),
            name: drive.name.clone(),
            measured: Some(drive),
        })
        .collect();
    let mut absent: Vec<&String> = Vec::new();
    for name in current
        .known_drives
        .iter()
        .chain(current.warn_drives.iter().flatten())
    {
        if !drives.iter().any(|drive| &drive.name == name) && !absent.contains(&name) {
            absent.push(name);
        }
    }
    entries.extend(absent.into_iter().map(|name| DriveEntry {
        name: name.clone(),
        on: warned.contains(name),
        measured: None,
    }));
    entries
}

fn with_drive_toggled(current: &SpaceSettings, drives: &[DriveRow], name: &str) -> SpaceSettings {
    let mut listed = warned_drives(current, drives);
    if listed.iter().any(|known| known == name) {
        listed.retain(|known| known != name);
    } else {
        listed.push(name.to_owned());
    }
    let mut next = current.clone();
    next.warn_drives = Some(listed);
    next
}

fn drive_rows<'a>(current: &SpaceSettings, view: &SettingsView<'a>) -> Vec<SettingRow<'a>> {
    let lang = view.lang;
    drive_entries(current, &view.state.space_drives)
        .into_iter()
        .enumerate()
        .map(|(position, entry)| {
            let note = match entry.measured {
                Some(drive) => fill_template(
                    lang.text(Msg::SettingsSpaceDriveRow),
                    &[
                        (
                            "{total}",
                            &ncrs_ui_kit::format::size_compact(drive.total, lang),
                        ),
                        (
                            "{used}",
                            &ncrs_ui_kit::format::size_compact(drive.used, lang),
                        ),
                    ],
                ),
                None => lang.text(Msg::SettingsSpaceDriveAbsent).to_owned(),
            };
            let setting = SettingChange::Space(with_drive_toggled(
                current,
                &view.state.space_drives,
                &entry.name,
            ));
            let control = row![
                tick(entry.on, setting.clone(), view),
                status_text(entry.name.clone(), view.palette.text),
                status_text(note, view.palette.dim_text),
            ]
            .spacing(spacing::M)
            .align_y(iced::alignment::Vertical::Center)
            .into();
            let label = if position == 0 {
                lang.text(Msg::SettingsSpaceDrives).to_owned()
            } else {
                String::new()
            };
            SettingRow {
                layout: RowLayout::Card,
                ..SettingRow::text(label, None, control).keyed(RowKey::Press(change(setting)))
            }
        })
        .collect()
}

/// The folder list a key of the Platz page works on, and the folder under the cursor in it.
#[derive(Debug, PartialEq, Eq)]
pub struct ListTarget {
    pub kind: AddAs,
    pub folder: Option<usize>,
}

/// Which list the row `row` (counted among the rows with a key) belongs to. The rows are keyed in
/// the order `space_groups` builds them: warning field, drives, safe places, own folders (each,
/// then the add button), protected folders (the same).
pub fn space_list_target(
    row: usize,
    current: &SpaceSettings,
    drives: &[DriveRow],
    sandboxed: bool,
    home: &Path,
) -> Option<ListTarget> {
    let own_start =
        1 + drive_entries(current, drives).len() + listed_items(Os::current(), sandboxed).len();
    let never_start = own_start + current.own_regenerable.len() + 1;
    let never_len = protected_entries(&current.never_touch, home).len();
    let inside = |start: usize, len: usize, kind: AddAs| {
        (start..=start + len).contains(&row).then(|| ListTarget {
            kind,
            folder: (row < start + len).then(|| row - start),
        })
    };
    inside(
        own_start,
        current.own_regenerable.len(),
        AddAs::SpaceRegenerable,
    )
    .or_else(|| inside(never_start, never_len, AddAs::SpaceNeverTouch))
}

/// The catalog entries the page switches on and off: the ones this system
/// has a place for, and that the build may touch.
pub fn listed_catalog(os: Os, sandboxed: bool) -> Vec<CatalogId> {
    let mut listed = vec![
        CatalogId::CargoTarget,
        CatalogId::CargoTargetHome,
        CatalogId::Sccache,
        CatalogId::CargoRegistryCache,
        CatalogId::Yarn,
        CatalogId::Npm,
        CatalogId::Bun,
        CatalogId::Pnpm,
        CatalogId::Pip,
        CatalogId::NodeModulesStale,
    ];
    if os == Os::MacOs {
        listed.extend([CatalogId::Homebrew, CatalogId::DerivedData]);
        if !sandboxed {
            listed.push(CatalogId::UnavailableSimulators);
        }
    }
    listed.push(CatalogId::Gradle);
    if os == Os::Windows {
        listed.push(CatalogId::WinTempOld);
    }
    listed
}

fn changed(current: &SpaceSettings, edit: impl FnOnce(&mut SpaceSettings)) -> SettingChange {
    let mut next = current.clone();
    edit(&mut next);
    SettingChange::Space(next)
}

fn warn_row<'a>(view: &SettingsView<'a>) -> SettingRow<'a> {
    let lang = view.lang;
    let field = SettingField::SpaceWarnFrom;
    SettingRow {
        key: Some(RowKey::Text(WARN_FIELD_ID)),
        problem: field_problem(field, view),
        layout: RowLayout::Card,
        ..SettingRow::text(
            lang.text(Msg::SettingsSpaceWarnFrom).to_owned(),
            Some(lang.text(Msg::SettingsSpaceWarnSuffix).to_owned()),
            kit::number_field(
                lang.text(Msg::SettingsSpaceWarnUnit),
                &view.state.field_text(field),
                WARN_FIELD_ID,
                Some(move |text| SettingsMessage::Edit { field, text }),
                SettingsMessage::Submit(field),
                view.palette,
            ),
        )
    }
}

fn depth_row<'a>(current: &SpaceSettings, view: &SettingsView<'a>) -> SettingRow<'a> {
    let lang = view.lang;
    let names: Vec<String> = DEPTH_CHOICES.iter().map(u8::to_string).collect();
    let depths: Vec<Depth> = std::iter::once(Depth::Auto)
        .chain(DEPTH_CHOICES.iter().copied().map(Depth::Levels))
        .collect();
    let labels: Vec<&str> = std::iter::once(lang.text(Msg::SettingsSpaceDepthAuto))
        .chain(names.iter().map(String::as_str))
        .collect();
    let options: Vec<(&str, Message)> = labels
        .into_iter()
        .zip(&depths)
        .map(|(label, depth)| (label, change(changed(current, |next| next.depth = *depth))))
        .collect();
    let at = depths
        .iter()
        .position(|depth| *depth == current.depth)
        .unwrap_or_default();
    let keys = options.iter().map(|(_, message)| message.clone()).collect();
    SettingRow {
        layout: RowLayout::Card,
        ..SettingRow::text(
            lang.text(Msg::SettingsSpaceDepth).to_owned(),
            Some(lang.text(Msg::SettingsSpaceDepthNote).to_owned()),
            kit::segmented(&options, at, true, view.palette),
        )
        .keyed_maybe(choice_key(keys, at))
    }
}

/// The remove key as it is drawn on the button.
const REMOVE_KEY: &str = "\u{232b}";

/// The add key as the platform writes it.
const ADD_KEY: &str = if cfg!(target_os = "macos") {
    "\u{2318}N"
} else {
    "Ctrl+N"
};

/// What the protected list shows: a folder, or all the cloud folders as one entry.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Protected {
    Folder(usize),
    Cloud(Vec<usize>),
}

impl Protected {
    /// The places in `never_touch` the entry stands for.
    fn places(&self) -> &[usize] {
        match self {
            Self::Folder(position) => std::slice::from_ref(position),
            Self::Cloud(positions) => positions,
        }
    }
}

/// The entries of the protected list: the cloud folders stand together where the first of them is.
fn protected_entries(never_touch: &[PathBuf], home: &Path) -> Vec<Protected> {
    let cloud = cloud_folders(home);
    let in_cloud: Vec<usize> = never_touch
        .iter()
        .enumerate()
        .filter(|(_, folder)| cloud.contains(folder))
        .map(|(position, _)| position)
        .collect();
    let mut entries = Vec::new();
    let mut cloud_listed = false;
    for position in 0..never_touch.len() {
        if !in_cloud.contains(&position) {
            entries.push(Protected::Folder(position));
        } else if !cloud_listed {
            entries.push(Protected::Cloud(in_cloud.clone()));
            cloud_listed = true;
        }
    }
    entries
}

/// `current` without the entry at `position` of the list `kind`; a protected entry that stands for
/// the cloud folders takes all of them.
pub fn space_without(
    current: &SpaceSettings,
    kind: AddAs,
    position: usize,
    home: &Path,
) -> SpaceSettings {
    let mut next = current.clone();
    match kind {
        AddAs::SpaceRegenerable if position < next.own_regenerable.len() => {
            next.own_regenerable.remove(position);
        }
        AddAs::SpaceNeverTouch => {
            if let Some(entry) = protected_entries(&current.never_touch, home).get(position) {
                next.never_touch = current
                    .never_touch
                    .iter()
                    .enumerate()
                    .filter(|(place, _)| !entry.places().contains(place))
                    .map(|(_, folder)| folder.clone())
                    .collect();
            }
        }
        _ => {}
    }
    next
}

/// The entries of one list as items of its bordered box, then the add and remove buttons with
/// `hint` beside them.
fn folder_rows<'a>(
    labels: Vec<String>,
    add_as: AddAs,
    hint: &str,
    removable: bool,
    view: &SettingsView<'a>,
) -> Vec<SettingRow<'a>> {
    let mut buttons = vec![RowButton::new(
        view.lang.text(Msg::SettingsSpaceAddFolder),
        Some(SettingsMessage::AddFolder(add_as)),
        Tone::Secondary,
    )
    .with_key(ADD_KEY)];
    if removable {
        buttons.push(
            RowButton::new(
                view.lang.text(Msg::SettingsSpaceRemove),
                Some(SettingsMessage::RemoveSelectedSpaceFolder(add_as)),
                Tone::Secondary,
            )
            .with_key(REMOVE_KEY),
        );
    }
    let mut rows: Vec<SettingRow<'a>> = labels
        .into_iter()
        .enumerate()
        .map(|(position, label)| SettingRow {
            layout: RowLayout::CardListed,
            ..SettingRow::text(label, None, Space::new().into()).keyed(RowKey::Press(
                SettingsMessage::SelectSpaceFolder {
                    kind: add_as,
                    position,
                },
            ))
        })
        .collect();
    rows.push(SettingRow {
        layout: RowLayout::CardAdd,
        ..SettingRow::adding_buttons(
            Some(hint.to_owned()),
            view.state.folder_note.clone(),
            buttons,
            view.palette,
        )
    });
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switching_an_item_twice_gives_the_settings_back() {
        let catalog = listed_catalog(Os::MacOs, false);
        let on = SpaceSettings::default();
        let off = with_item_toggled(&on, Item::PackageCaches, &catalog);
        for id in Item::PackageCaches.present(&catalog) {
            assert!(off.catalog_off.iter().any(|name| name == id.name()));
        }
        assert!(!item_is_on(Item::PackageCaches, &catalog, &off));
        assert_eq!(with_item_toggled(&off, Item::PackageCaches, &catalog), on);
    }

    #[test]
    fn an_item_with_one_member_off_counts_as_off_and_comes_on_whole() {
        let catalog = listed_catalog(Os::MacOs, false);
        let one_off = with_item_toggled(&SpaceSettings::default(), Item::Sccache, &catalog);
        let mut partly = SpaceSettings::default();
        partly.catalog_off.push(CatalogId::Yarn.name().to_owned());
        assert!(!item_is_on(Item::PackageCaches, &catalog, &partly));
        let whole = with_item_toggled(&partly, Item::PackageCaches, &catalog);
        assert!(item_is_on(Item::PackageCaches, &catalog, &whole));
        assert!(!item_is_on(Item::Sccache, &catalog, &one_off));
    }

    #[test]
    fn only_entries_of_this_system_and_build_are_listed() {
        let mac = listed_catalog(Os::MacOs, false);
        assert!(mac.contains(&CatalogId::UnavailableSimulators));
        assert!(!listed_catalog(Os::MacOs, true).contains(&CatalogId::UnavailableSimulators));
        assert!(!listed_catalog(Os::Linux, false).contains(&CatalogId::DerivedData));
        assert!(listed_catalog(Os::Windows, false).contains(&CatalogId::WinTempOld));
        assert!(!mac.contains(&CatalogId::WinTempOld));
        assert!(listed_items(Os::MacOs, false).contains(&Item::Simulators));
        assert!(!listed_items(Os::Linux, false).contains(&Item::DerivedData));
        assert!(!listed_items(Os::MacOs, false).contains(&Item::WindowsTemp));
    }

    #[test]
    fn every_catalog_entry_belongs_to_one_item() {
        for os in [Os::MacOs, Os::Linux, Os::Windows] {
            for id in listed_catalog(os, false) {
                let owners = ITEMS
                    .iter()
                    .filter(|item| item.members().contains(&id))
                    .count();
                assert_eq!(owners, 1, "{}", id.name());
            }
        }
    }

    #[test]
    fn the_keys_of_the_lists_find_their_folder() {
        let current = SpaceSettings {
            own_regenerable: vec!["/a".into(), "/b".into()],
            never_touch: vec!["/c".into()],
            ..SpaceSettings::default()
        };
        let drives = vec![DriveRow {
            name: "Macintosh HD".into(),
            total: 10,
            used: 5,
            is_home: true,
        }];
        let own_start = 1 + 1 + listed_items(Os::current(), false).len();
        let target = |row| space_list_target(row, &current, &drives, false, Path::new("/home/u"));
        assert_eq!(target(own_start - 1), None);
        assert_eq!(
            target(own_start + 1),
            Some(ListTarget {
                kind: AddAs::SpaceRegenerable,
                folder: Some(1)
            })
        );
        assert_eq!(
            target(own_start + 2),
            Some(ListTarget {
                kind: AddAs::SpaceRegenerable,
                folder: None
            })
        );
        assert_eq!(
            target(own_start + 3),
            Some(ListTarget {
                kind: AddAs::SpaceNeverTouch,
                folder: Some(0)
            })
        );
        assert_eq!(target(own_start + 5), None);
    }

    fn with_cloud() -> (SpaceSettings, &'static Path) {
        let home = Path::new("/home/u");
        let never_touch = vec![
            home.join("Backups"),
            home.join("Dropbox"),
            home.join("Documents"),
            home.join("OneDrive"),
        ];
        (
            SpaceSettings {
                never_touch,
                ..SpaceSettings::default()
            },
            home,
        )
    }

    #[test]
    fn the_cloud_folders_are_one_entry_where_the_first_of_them_is() {
        let (current, home) = with_cloud();
        assert_eq!(
            protected_entries(&current.never_touch, home),
            vec![
                Protected::Folder(0),
                Protected::Cloud(vec![1, 3]),
                Protected::Folder(2)
            ]
        );
    }

    #[test]
    fn removing_the_cloud_entry_removes_all_cloud_folders() {
        let (current, home) = with_cloud();
        let next = space_without(&current, AddAs::SpaceNeverTouch, 1, home);
        assert_eq!(
            next.never_touch,
            vec![home.join("Backups"), home.join("Documents")]
        );
    }

    #[test]
    fn removing_another_entry_removes_only_it() {
        let (current, home) = with_cloud();
        let without_documents = space_without(&current, AddAs::SpaceNeverTouch, 2, home);
        assert_eq!(
            without_documents.never_touch,
            vec![
                home.join("Backups"),
                home.join("Dropbox"),
                home.join("OneDrive")
            ]
        );
        let own = SpaceSettings {
            own_regenerable: vec!["/a".into(), "/b".into()],
            ..current
        };
        let without_first = space_without(&own, AddAs::SpaceRegenerable, 0, home);
        assert_eq!(without_first.own_regenerable, vec![PathBuf::from("/b")]);
    }

    #[test]
    fn the_list_keys_count_the_cloud_entry_once() {
        let (current, home) = with_cloud();
        let start = 1 + listed_items(Os::current(), false).len();
        let target = |row| space_list_target(row, &current, &[], false, home);
        let never = |folder| {
            Some(ListTarget {
                kind: AddAs::SpaceNeverTouch,
                folder,
            })
        };
        assert_eq!(target(start + 1 + 2), never(Some(2)));
        assert_eq!(target(start + 1 + 3), never(None));
        assert_eq!(target(start + 1 + 4), None);
    }

    #[test]
    fn the_skip_box_is_ticked_while_other_drives_are_not_measured() {
        let mut current = SpaceSettings {
            other_drives: false,
            ..SpaceSettings::default()
        };
        assert!(skips_other_drives(&current));
        current.other_drives = true;
        assert!(!skips_other_drives(&current));
    }

    #[test]
    fn the_home_drive_can_be_turned_off_and_stays_off() {
        let home = DriveRow {
            is_home: true,
            name: "Macintosh HD".into(),
            total: 100,
            used: 50,
        };
        let drives = [home];
        let current = SpaceSettings::default();
        assert!(drive_entries(&current, &drives)[0].on);
        let off = with_drive_toggled(&current, &drives, "Macintosh HD");
        assert_eq!(off.warn_drives, Some(Vec::new()));
        assert!(!drive_entries(&off, &drives)[0].on);
    }

    #[test]
    fn a_known_drive_that_is_not_connected_is_listed_unticked_until_ticked() {
        let current = SpaceSettings {
            known_drives: vec!["Archiv".into()],
            warn_drives: Some(vec!["Macintosh HD".into()]),
            ..SpaceSettings::default()
        };
        let entries = drive_entries(&current, &[]);
        let names: Vec<&str> = entries.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, ["Archiv", "Macintosh HD"]);
        assert!(!entries[0].on && entries[0].measured.is_none());
        let ticked = with_drive_toggled(&current, &[], "Archiv");
        assert!(drive_entries(&ticked, &[])[0].on);
        let unticked = with_drive_toggled(&ticked, &[], "Archiv");
        assert!(!drive_entries(&unticked, &[])[0].on);
        assert_eq!(unticked.known_drives, current.known_drives);
    }

    #[test]
    fn a_drive_that_is_not_connected_stays_listed() {
        let current = SpaceSettings {
            warn_drives: Some(vec!["Archiv".into()]),
            ..SpaceSettings::default()
        };
        let entries = drive_entries(&current, &[]);
        assert_eq!(entries.len(), 1);
        assert!(entries[0].on && entries[0].measured.is_none());
    }
}

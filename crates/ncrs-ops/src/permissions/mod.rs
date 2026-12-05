//! The permissions dialog: what the entries have now, what the user has
//! touched, and the plan that comes out of it.

mod summary;
pub mod view;

#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use ncrs_core::FileEntry;
use ncrs_fs::permissions::{ForFiles, ForFolders, PermissionEdit, PermissionPlan, WorkCount};
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::format::permission_string;
use ncrs_ui_kit::kit::Check;

/// The nine rights in the order of the grid: owner, group, others, each read,
/// write, execute. Then setuid, setgid and sticky.
const MASKS: [u32; 12] = [
    0o400, 0o200, 0o100, 0o040, 0o020, 0o010, 0o004, 0o002, 0o001, 0o4000, 0o2000, 0o1000,
];
pub const SETUID: usize = 9;
pub const SETGID: usize = 10;
pub const STICKY: usize = 11;
/// The read-only attribute, the one box on Windows.
pub const READ_ONLY: usize = MASKS.len();

/// What the dialog needs to know of one entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionTarget {
    pub path: PathBuf,
    pub is_dir: bool,
    pub mode: Option<u32>,
    pub owner: Option<String>,
    pub group: Option<String>,
    pub read_only: Option<bool>,
    /// The user the app runs as owns it.
    pub owned_by_me: bool,
}

impl PermissionTarget {
    pub fn of(entry: &FileEntry) -> Self {
        Self {
            path: entry.path.clone(),
            is_dir: entry.is_dir,
            mode: entry.details.mode,
            owner: entry.details.owner.clone(),
            group: entry.details.group.clone(),
            read_only: entry.details.windows.map(|windows| windows.read_only),
            owned_by_me: ncrs_fs::permissions::is_owned_by_me(&entry.path),
        }
    }
}

/// The targets of the entries, without the `..` row.
pub fn targets_of(entries: &[FileEntry]) -> Vec<PermissionTarget> {
    entries
        .iter()
        .filter(|entry| !entry.is_parent)
        .map(PermissionTarget::of)
        .collect()
}

/// One box: what the entries had, what it shows now, whether the user
/// clicked it. Only a clicked box goes into the plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Cell {
    start: Check,
    now: Check,
    touched: bool,
}

impl Cell {
    fn new(start: Check) -> Self {
        Self {
            start,
            now: start,
            touched: false,
        }
    }

    /// A box that was mixed goes round: mixed, on, off, mixed. Back on mixed
    /// it is no longer touched, so it stays as it is on each entry.
    fn click(&mut self) {
        self.now = match (self.start, self.now) {
            (Check::Mixed, Check::Mixed) => Check::On,
            (Check::Mixed, Check::On) => Check::Off,
            (Check::Mixed, Check::Off) => Check::Mixed,
            (_, Check::On) => Check::Off,
            (_, Check::Off | Check::Mixed) => Check::On,
        };
        self.touched = self.now != Check::Mixed;
    }

    fn set(&mut self, on: bool) {
        self.now = if on { Check::On } else { Check::Off };
        self.touched = true;
    }
}

/// Owner or group over all entries.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Who {
    Unknown,
    Same(String),
    Mixed,
}

fn who_of(names: impl Iterator<Item = Option<String>>) -> Who {
    let mut known = names.flatten();
    let Some(first) = known.next() else {
        return Who::Unknown;
    };
    if known.all(|name| name == first) {
        Who::Same(first)
    } else {
        Who::Mixed
    }
}

fn aggregate(values: impl Iterator<Item = bool>) -> Check {
    let (mut on, mut off) = (false, false);
    for value in values {
        on |= value;
        off |= !value;
    }
    match (on, off) {
        (true, true) => Check::Mixed,
        (true, false) => Check::On,
        (false, _) => Check::Off,
    }
}

/// Three or four octal digits, nothing else.
fn parse_octal(text: &str) -> Option<u32> {
    let trimmed = text.trim();
    let digits_only = trimmed.chars().all(|digit| ('0'..='7').contains(&digit));
    if !(3..=4).contains(&trimmed.len()) || !digits_only {
        return None;
    }
    u32::from_str_radix(trimmed, 8).ok()
}

/// Where the count of a change into folders stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Counting {
    /// The change does not go into folders, or its number is not valid.
    Idle,
    Running,
    Done(WorkCount),
}

/// Tells a running count that nobody waits for it any more.
#[derive(Debug, Clone, Default)]
struct CountStop(Arc<AtomicBool>);

impl PartialEq for CountStop {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for CountStop {}

/// What the background count needs.
#[derive(Debug)]
pub struct CountJob {
    pub generation: u64,
    pub paths: Vec<PathBuf>,
    pub plan: PermissionPlan,
    pub stopped: Arc<AtomicBool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionsDialog {
    targets: Vec<PermissionTarget>,
    cells: Vec<Cell>,
    owner: Who,
    group: Who,
    /// What stands in the octal field while the user types; the boxes
    /// replace it as soon as one is clicked.
    typed: Option<String>,
    windows: bool,
    advanced: bool,
    contents: bool,
    for_files: ForFiles,
    for_folders: ForFolders,
    owner_is_me: bool,
    foreign_open: bool,
    counting: Counting,
    count_generation: u64,
    count_seen: usize,
    count_stop: CountStop,
}

impl PermissionsDialog {
    pub fn new(targets: Vec<PermissionTarget>, windows: bool) -> Self {
        let mut cells: Vec<Cell> = MASKS
            .iter()
            .map(|mask| {
                Cell::new(aggregate(
                    targets
                        .iter()
                        .filter_map(|target| target.mode)
                        .map(|mode| mode & mask != 0),
                ))
            })
            .collect();
        cells.push(Cell::new(aggregate(
            targets.iter().filter_map(|target| target.read_only),
        )));
        let advanced = cells
            .get(SETUID..=STICKY)
            .is_some_and(|special| special.iter().any(|cell| cell.start != Check::Off));
        let owner_is_me = !targets.is_empty() && targets.iter().all(|target| target.owned_by_me);
        Self {
            owner: who_of(targets.iter().map(|target| target.owner.clone())),
            group: who_of(targets.iter().map(|target| target.group.clone())),
            targets,
            cells,
            typed: None,
            windows,
            advanced,
            contents: false,
            for_files: ForFiles::AsAbove,
            for_folders: ForFolders::AsAbove,
            owner_is_me,
            foreign_open: false,
            counting: Counting::Idle,
            count_generation: 0,
            count_seen: 0,
            count_stop: CountStop::default(),
        }
    }

    pub fn paths(&self) -> Vec<PathBuf> {
        self.targets
            .iter()
            .map(|target| target.path.clone())
            .collect()
    }

    pub fn has_folder(&self) -> bool {
        self.targets.iter().any(|target| target.is_dir)
    }

    /// More than one file or a folder: the change runs as a background job.
    pub fn runs_in_background(&self) -> bool {
        self.targets.len() > 1 || self.has_folder()
    }

    /// The octal field shows the boxes, not something the user typed.
    pub fn is_untyped(&self) -> bool {
        self.typed.is_none()
    }

    pub fn has_mixed_box(&self) -> bool {
        self.cells
            .iter()
            .any(|cell| matches!(cell.now, Check::Mixed))
    }

    pub fn is_windows(&self) -> bool {
        self.windows
    }

    pub fn advanced_open(&self) -> bool {
        self.advanced
    }

    pub fn contents(&self) -> bool {
        self.contents
    }

    pub fn for_files(&self) -> ForFiles {
        self.for_files
    }

    pub fn for_folders(&self) -> ForFolders {
        self.for_folders
    }

    /// The state of box `index`: 0 to 8 the grid by rows, then setuid,
    /// setgid, sticky, then [`READ_ONLY`].
    pub fn state(&self, index: usize) -> Check {
        self.cells.get(index).map_or(Check::Off, |cell| cell.now)
    }

    pub fn click(&mut self, index: usize) {
        if let Some(cell) = self.cells.get_mut(index) {
            cell.click();
            self.typed = None;
        }
    }

    pub fn toggle_advanced(&mut self) {
        self.advanced = !self.advanced;
    }

    pub fn toggle_contents(&mut self) {
        self.contents = !self.contents;
    }

    pub fn set_for_files(&mut self, choice: ForFiles) {
        self.for_files = choice;
    }

    pub fn set_for_folders(&mut self, choice: ForFolders) {
        self.for_folders = choice;
    }

    /// The number as the user types it. A valid one sets every box and
    /// counts them all as touched; an invalid one stays in the field only.
    pub fn type_octal(&mut self, text: String) {
        if let Some(value) = parse_octal(&text) {
            for (cell, mask) in self.cells.iter_mut().zip(MASKS) {
                cell.set(value & mask != 0);
            }
            if value & 0o7000 != 0 {
                self.advanced = true;
            }
        }
        self.typed = Some(text);
    }

    /// The rights as a number, `None` while a box is mixed.
    fn value(&self) -> Option<u32> {
        let mut value = 0;
        for (cell, mask) in self.cells.iter().zip(MASKS) {
            match cell.now {
                Check::Mixed => return None,
                Check::On => value |= mask,
                Check::Off => {}
            }
        }
        Some(value)
    }

    /// The octal field: what is typed, else the number of the boxes (four
    /// digits with a special bit), else empty while the files differ.
    pub fn octal_text(&self) -> String {
        if let Some(typed) = &self.typed {
            return typed.clone();
        }
        match self.value() {
            Some(value) if value & 0o7000 != 0 => format!("{value:04o}"),
            Some(value) => format!("{value:03o}"),
            None => String::new(),
        }
    }

    /// The rights spelled like `ls -l`; `None` while a box is mixed or the
    /// typed number is not valid.
    pub fn symbolic(&self) -> Option<String> {
        let value = match &self.typed {
            Some(typed) => parse_octal(typed)?,
            None => self.value()?,
        };
        let mut text = permission_string(value, '-');
        text.remove(0);
        Some(text)
    }

    pub fn title(&self, lang: Language) -> String {
        if let [only] = self.targets.as_slice() {
            let name = only
                .path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            return fill_template(lang.text(Msg::PermissionsTitleOne), &[("{name}", &name)]);
        }
        let folder_count = self.targets.iter().filter(|target| target.is_dir).count();
        let file_count = self.targets.len() - folder_count;
        let counted = |count: usize, one: Msg, many: Msg| match count {
            0 => None,
            1 => Some(lang.text(one).to_owned()),
            _ => Some(fill_template(
                lang.text(many),
                &[("{count}", &count.to_string())],
            )),
        };
        let files_text = counted(
            file_count,
            Msg::PermissionsTitleFileOne,
            Msg::PermissionsTitleFiles,
        );
        let folders_text = counted(
            folder_count,
            Msg::PermissionsTitleFolderOne,
            Msg::PermissionsTitleFolders,
        );
        let parts = match (files_text, folders_text) {
            (Some(files), Some(folders)) => fill_template(
                lang.text(Msg::PermissionsTitlePartsJoined),
                &[("{files}", &files), ("{folders}", &folders)],
            ),
            (Some(only), None) | (None, Some(only)) => only,
            (None, None) => String::new(),
        };
        fill_template(lang.text(Msg::PermissionsTitleMany), &[("{parts}", &parts)])
    }

    /// The dimmed line under the Owner row: the name, and that it is the user.
    pub fn owner_hint(&self, lang: Language) -> String {
        match &self.owner {
            Who::Unknown => String::new(),
            Who::Mixed => lang.text(Msg::PermissionsMixed).to_owned(),
            Who::Same(name) if self.owner_is_me => {
                fill_template(lang.text(Msg::PermissionsOwnerHint), &[("{name}", name)])
            }
            Who::Same(name) => name.clone(),
        }
    }

    /// The dimmed line under the Group row.
    pub fn group_hint(&self, lang: Language) -> String {
        match &self.group {
            Who::Unknown => String::new(),
            Who::Mixed => lang.text(Msg::PermissionsMixed).to_owned(),
            Who::Same(name) => name.clone(),
        }
    }

    pub fn all_folders(&self) -> bool {
        !self.targets.is_empty() && self.targets.iter().all(|target| target.is_dir)
    }

    /// The ready-made choices: the words and the number each sets. Files and
    /// folders need different ones, so a mixed selection has none.
    pub fn presets(&self) -> &'static [(Msg, u32)] {
        const FILES: [(Msg, u32); 3] = [
            (Msg::PermissionsPresetOnlyMe, 0o600),
            (Msg::PermissionsPresetAllRead, 0o644),
            (Msg::PermissionsPresetAllRun, 0o755),
        ];
        const FOLDERS: [(Msg, u32); 3] = [
            (Msg::PermissionsPresetOnlyMe, 0o700),
            (Msg::PermissionsPresetAllRead, 0o755),
            (Msg::PermissionsPresetGroupWrites, 0o775),
        ];
        if self.all_folders() {
            &FOLDERS
        } else if self.has_folder() {
            &[]
        } else {
            &FILES
        }
    }

    pub fn apply_preset(&mut self, mode: u32) {
        self.type_octal(format!("{mode:03o}"));
    }

    pub fn foreign_open(&self) -> bool {
        self.foreign_open
    }

    pub fn toggle_foreign(&mut self) {
        self.foreign_open = !self.foreign_open;
    }

    /// The change goes into the folders, so the entries there are counted.
    pub fn is_recursive(&self) -> bool {
        self.contents && self.has_folder()
    }

    pub fn counting(&self) -> &Counting {
        &self.counting
    }

    /// Stops a count in flight, if any.
    pub fn stop_count(&mut self) {
        self.count_stop.0.store(true, Ordering::Relaxed);
    }

    /// Starts counting anew for the boxes as they are now; `None` when the
    /// change does not go into folders or its number is not valid.
    pub fn begin_count(&mut self) -> Option<CountJob> {
        self.stop_count();
        let wanted = self.plan().filter(|_| self.is_recursive());
        let Some(plan) = wanted else {
            self.counting = Counting::Idle;
            return None;
        };
        self.count_generation += 1;
        self.count_stop = CountStop::default();
        self.counting = Counting::Running;
        self.count_seen = 0;
        Some(CountJob {
            generation: self.count_generation,
            paths: self.paths(),
            plan,
            stopped: Arc::clone(&self.count_stop.0),
        })
    }

    /// How far the running count is; one of an earlier state is dropped.
    pub fn note_count_progress(&mut self, generation: u64, seen: usize) {
        if generation == self.count_generation {
            self.count_seen = seen;
        }
    }

    /// Entries the running count has seen so far.
    pub fn count_seen(&self) -> usize {
        self.count_seen
    }

    /// A count came back; one that belongs to an earlier state is dropped.
    pub fn finish_count(&mut self, generation: u64, counted: Option<WorkCount>) {
        if generation == self.count_generation && self.counting == Counting::Running {
            if let Some(count) = counted {
                self.counting = Counting::Done(count);
            }
        }
    }

    fn touched_bits(&self, state: Check) -> u32 {
        self.cells
            .iter()
            .zip(MASKS)
            .filter(|(cell, _)| cell.touched && cell.now == state)
            .fold(0, |bits, (_, mask)| bits | mask)
    }

    /// False while the octal field holds a number that is not valid: Apply
    /// then does nothing, the boxes still show the last valid one.
    pub fn octal_is_valid(&self) -> bool {
        self.typed
            .as_deref()
            .is_none_or(|typed| parse_octal(typed).is_some())
    }

    /// What Apply does; `None` when nothing was touched and nothing goes
    /// into the folders, so Apply only closes.
    pub fn plan(&self) -> Option<PermissionPlan> {
        if !self.octal_is_valid() {
            return None;
        }
        let edit = PermissionEdit {
            set: self.touched_bits(Check::On),
            clear: self.touched_bits(Check::Off),
            read_only: self
                .cells
                .get(READ_ONLY)
                .filter(|cell| cell.touched)
                .map(|cell| cell.now == Check::On),
        };
        let recurse =
            (self.contents && self.has_folder()).then_some((self.for_files, self.for_folders));
        (edit != PermissionEdit::default() || recurse.is_some())
            .then_some(PermissionPlan { edit, recurse })
    }
}

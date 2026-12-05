//! The read errors page: the files that could not be read, sorted by reason, and the files the
//! user excluded from Hermes. What is folded open and what is marked is state of the page.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use ncrs_pipeline::FailureKind;

use crate::filing_status::FilingStatus;

/// The reasons the page sorts by, in the order it lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReadErrorGroup {
    Crashed,
    NoText,
    PasswordProtected,
    NoIndex,
    CannotBeChecked,
    NoDocument,
    Stopped,
    Other,
    /// Not an error: what the user (or the automatic filing) left out of Hermes.
    Excluded,
}

impl ReadErrorGroup {
    pub const ALL: [Self; 9] = [
        Self::Crashed,
        Self::NoText,
        Self::PasswordProtected,
        Self::NoIndex,
        Self::CannotBeChecked,
        Self::NoDocument,
        Self::Stopped,
        Self::Other,
        Self::Excluded,
    ];

    pub fn of_message(message: &str) -> Self {
        match FailureKind::of_message(message) {
            Some(FailureKind::Crashed) => Self::Crashed,
            Some(FailureKind::NoText) => Self::NoText,
            Some(FailureKind::PasswordProtected) => Self::PasswordProtected,
            Some(FailureKind::NoIndex) => Self::NoIndex,
            Some(FailureKind::CannotBeChecked) => Self::CannotBeChecked,
            Some(FailureKind::NoDocument) => Self::NoDocument,
            Some(FailureKind::Stopped) => Self::Stopped,
            None => Self::Other,
        }
    }

    /// Whether a new try often solves it, so the page offers one for the whole group.
    pub fn retry_helps(self) -> bool {
        !matches!(
            self,
            Self::NoDocument | Self::PasswordProtected | Self::Excluded
        )
    }

    /// Whether the button at the top of the page reads the group again too: a file that crashed
    /// the reader waits until the user asks for it by name or by its group.
    pub fn is_in_read_all(self) -> bool {
        matches!(
            self,
            Self::NoIndex | Self::CannotBeChecked | Self::Stopped | Self::Other
        )
    }

    /// A file that was read without a result, a missing entry and an exclusion cannot be fixed
    /// by reading again; the group offers to leave the files out instead.
    pub fn offers_exclusion(self) -> bool {
        matches!(self, Self::NoDocument | Self::PasswordProtected)
    }
}

/// One file of the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadErrorFile {
    pub file: PathBuf,
    pub group: ReadErrorGroup,
    /// What the pipeline reported, without the path in front of it; none for an excluded file.
    pub message: Option<String>,
    pub at: Option<SystemTime>,
    pub attempts: usize,
    /// The size on disk, measured once when the file came to the page; none when it is not there.
    pub size: Option<u64>,
}

/// What is folded open and marked on the page.
#[derive(Debug, Default)]
pub struct ReadErrorsPage {
    open: HashSet<ReadErrorGroup>,
    /// Until the user folds a group, the page opens the first one so a file is in sight.
    folded_by_user: bool,
    marked: HashSet<PathBuf>,
    /// The size of every file the page has seen, measured once.
    sizes: HashMap<PathBuf, Option<u64>>,
    /// The technical message in the pane is folded away.
    technical_folded: bool,
}

impl ReadErrorsPage {
    pub fn size_of(&self, file: &Path) -> Option<u64> {
        self.sizes.get(file).copied().flatten()
    }

    /// Measures the files the page has not seen before.
    pub fn measure_new<'a>(&mut self, files: impl IntoIterator<Item = &'a Path>) {
        for file in files {
            self.sizes
                .entry(file.to_path_buf())
                .or_insert_with(|| std::fs::metadata(file).ok().map(|found| found.len()));
        }
    }

    /// Sets the size of a file without asking the disk.
    pub fn set_size(&mut self, file: PathBuf, bytes: u64) {
        self.sizes.insert(file, Some(bytes));
    }

    pub fn technical_folded(&self) -> bool {
        self.technical_folded
    }

    pub fn toggle_technical(&mut self) {
        self.technical_folded = !self.technical_folded;
    }

    pub fn is_open(&self, group: ReadErrorGroup) -> bool {
        self.open.contains(&group)
    }

    pub fn folded_by_user(&self) -> bool {
        self.folded_by_user
    }

    pub fn set_open(&mut self, group: ReadErrorGroup, open: bool) {
        self.folded_by_user = true;
        if open {
            self.open.insert(group);
        } else {
            self.open.remove(&group);
        }
    }

    pub fn toggle(&mut self, group: ReadErrorGroup) {
        self.set_open(group, !self.is_open(group));
    }

    pub fn open_all(&mut self) {
        self.folded_by_user = true;
        self.open.extend(ReadErrorGroup::ALL);
    }

    pub fn is_marked(&self, file: &Path) -> bool {
        self.marked.contains(file)
    }

    pub fn toggle_mark(&mut self, file: PathBuf) {
        if !self.marked.remove(&file) {
            self.marked.insert(file);
        }
    }

    pub fn marked(&self) -> &HashSet<PathBuf> {
        &self.marked
    }
}

pub fn reason_without_path<'a>(file: &Path, message: &'a str) -> &'a str {
    message
        .strip_prefix(&format!("{}: ", file.display()))
        .unwrap_or(message)
}

impl FilingStatus {
    /// Makes the group the page showed open by default a real choice, before the user changes
    /// any group.
    pub fn keep_default_group_open(&mut self) {
        if self.read_errors().folded_by_user() {
            return;
        }
        if let Some(first) = self.read_error_files().first().map(|listed| listed.group) {
            self.read_errors_mut().set_open(first, true);
        }
    }

    /// Every file of the page by group in the order of [`ReadErrorGroup::ALL`], newest first
    /// within a group; a file that failed again is listed once, with the number of its tries.
    /// An excluded file is only in its own group.
    pub fn read_error_files(&self) -> Vec<ReadErrorFile> {
        let excluded: HashSet<&Path> = self.excluded().iter().map(PathBuf::as_path).collect();
        let mut seen = HashSet::new();
        let mut files: Vec<ReadErrorFile> = self
            .errors_newest_first()
            .filter(|error| !excluded.contains(error.file.as_path()))
            .filter(|error| seen.insert(error.file.clone()))
            .map(|error| {
                let reason = reason_without_path(&error.file, &error.message);
                ReadErrorFile {
                    file: error.file.clone(),
                    group: ReadErrorGroup::of_message(reason),
                    message: Some(reason.to_owned()),
                    at: Some(error.at),
                    attempts: self.snapshot().attempts_of(&error.file),
                    size: self.read_errors().size_of(&error.file),
                }
            })
            .collect();
        files.extend(self.excluded().iter().map(|file| ReadErrorFile {
            file: file.clone(),
            group: ReadErrorGroup::Excluded,
            message: None,
            at: None,
            attempts: 0,
            size: self.read_errors().size_of(file),
        }));
        files.sort_by_key(|file| {
            ReadErrorGroup::ALL
                .iter()
                .position(|group| *group == file.group)
        });
        files
    }

    /// Opens the group the file is in, so the cursor can be put on it.
    pub fn reveal_read_error(&mut self, file: &Path) {
        let found = self
            .read_error_files()
            .into_iter()
            .find(|listed| listed.file == file);
        if let Some(listed) = found {
            self.read_errors_mut().set_open(listed.group, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use ncrs_pipeline::{ErrorEntry, Snapshot, Task, NO_TEXT};

    use super::*;

    fn error(file: &str, message: &str, seconds: u64) -> ErrorEntry {
        ErrorEntry {
            file: PathBuf::from(file),
            task: Task::Scan,
            message: message.to_owned(),
            at: SystemTime::UNIX_EPOCH + Duration::from_secs(seconds),
            sequence: 1,
        }
    }

    fn status(errors: Vec<ErrorEntry>, excluded: Vec<&str>) -> FilingStatus {
        let mut snapshot = Snapshot::off();
        snapshot.errors = errors;
        let mut status = FilingStatus::default();
        status.set_snapshot(snapshot, SystemTime::UNIX_EPOCH);
        status.excluded_arrived(Ok(excluded.into_iter().map(PathBuf::from).collect()));
        status
    }

    #[test]
    fn files_are_sorted_by_reason_and_listed_once_with_their_tries() {
        let status = status(
            vec![
                error("/a.pdf", NO_TEXT, 1),
                error("/b.pdf", "disk full", 2),
                error("/a.pdf", NO_TEXT, 3),
            ],
            vec!["/x.pdf"],
        );
        let files = status.read_error_files();
        let listed: Vec<_> = files
            .iter()
            .map(|file| (file.file.to_str().unwrap(), file.group, file.attempts))
            .collect();
        assert_eq!(
            listed,
            [
                ("/a.pdf", ReadErrorGroup::NoText, 2),
                ("/b.pdf", ReadErrorGroup::Other, 1),
                ("/x.pdf", ReadErrorGroup::Excluded, 0),
            ]
        );
    }

    #[test]
    fn an_excluded_file_is_no_read_error_any_more() {
        let status = status(vec![error("/a.pdf", NO_TEXT, 1)], vec!["/a.pdf"]);
        let groups: Vec<_> = status.read_error_files().iter().map(|f| f.group).collect();
        assert_eq!(groups, [ReadErrorGroup::Excluded]);
    }

    #[test]
    fn the_button_at_the_top_leaves_out_what_crashed_and_what_cannot_change() {
        assert!(ReadErrorGroup::NoIndex.is_in_read_all());
        assert!(!ReadErrorGroup::Crashed.is_in_read_all());
        assert!(!ReadErrorGroup::NoDocument.retry_helps());
        assert!(ReadErrorGroup::Crashed.retry_helps());
    }

    #[test]
    fn a_page_folds_groups_and_marks_files() {
        let mut page = ReadErrorsPage::default();
        assert!(!page.is_open(ReadErrorGroup::NoText));
        page.toggle(ReadErrorGroup::NoText);
        assert!(page.is_open(ReadErrorGroup::NoText));
        page.open_all();
        assert!(page.is_open(ReadErrorGroup::Excluded));
        page.toggle_mark(PathBuf::from("/a.pdf"));
        assert!(page.is_marked(Path::new("/a.pdf")));
        page.toggle_mark(PathBuf::from("/a.pdf"));
        assert!(!page.is_marked(Path::new("/a.pdf")));
    }

    #[test]
    fn revealing_a_file_opens_only_its_group() {
        let mut status = status(
            vec![error("/a.pdf", NO_TEXT, 1), error("/b.pdf", "disk full", 2)],
            vec![],
        );
        status.reveal_read_error(Path::new("/a.pdf"));
        assert!(status.read_errors().is_open(ReadErrorGroup::NoText));
        assert!(!status.read_errors().is_open(ReadErrorGroup::Other));
    }
}

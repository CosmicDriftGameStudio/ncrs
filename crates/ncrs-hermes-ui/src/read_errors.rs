//! The read errors page: the files that could not be read, sorted by reason, and the files the
//! user excluded from Hermes.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use ncrs_pipeline::FailureKind;

use crate::filing_status::FilingStatus;

/// The reasons the page sorts by, in the order it lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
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

/// What the page remembers between two looks at the pipeline.
#[derive(Debug, Default)]
pub struct ReadErrorsPage {
    /// The group that starts open, so that a file is in sight.
    first: Option<ReadErrorGroup>,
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
}

pub fn reason_without_path<'a>(file: &Path, message: &'a str) -> &'a str {
    message
        .strip_prefix(&format!("{}: ", file.display()))
        .unwrap_or(message)
}

impl FilingStatus {
    /// The group that starts open: the first one there was, as long as it has files. A group that
    /// comes above it later does not shut the one in use.
    pub fn first_group(&self, files: &[ReadErrorFile]) -> Option<ReadErrorGroup> {
        let kept = self.read_errors().first.filter(|first| {
            let mut groups = files.iter().map(|listed| listed.group);
            groups.any(|group| group == *first)
        });
        kept.or_else(|| files.first().map(|listed| listed.group))
    }

    /// Remembers the group that starts open; returns it when it is another one than before.
    pub fn keep_first_group(&mut self) -> Option<ReadErrorGroup> {
        let first = self.first_group(&self.read_error_files())?;
        (self.read_errors_mut().first.replace(first) != Some(first)).then_some(first)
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
    fn a_group_that_comes_above_does_not_shut_the_one_that_is_open() {
        let mut status = status(vec![error("/b.pdf", "disk full", 2)], vec![]);
        assert_eq!(status.keep_first_group(), Some(ReadErrorGroup::Other));

        let mut snapshot = Snapshot::off();
        snapshot.errors = vec![error("/b.pdf", "disk full", 2), error("/a.pdf", NO_TEXT, 3)];
        status.set_snapshot(snapshot, SystemTime::UNIX_EPOCH);

        assert_eq!(status.keep_first_group(), None);
        let files = status.read_error_files();
        assert_eq!(files[0].group, ReadErrorGroup::NoText);
        assert_eq!(status.first_group(&files), Some(ReadErrorGroup::Other));
    }
}

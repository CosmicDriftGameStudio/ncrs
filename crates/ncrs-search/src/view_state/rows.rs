//! The one list the search shows: the files and the mails in a single row
//! model. The cursor, the scroll offset, the marks and every click are row
//! numbers of this list.

use std::path::PathBuf;
use std::time::SystemTime;

use ncrs_index::{DocumentId, FileProvenance, MailHit};

use super::{FileResult, SearchView};
use crate::filters::{FoundMail, MailFacet, MailFacetValue, MailFilters};

/// What a row of the list shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowRef {
    /// Index in `results`.
    File(usize),
    /// Place in the mails shown.
    Mail(usize),
}

/// What a row is, independent of where it sits, so the cursor can follow it
/// when the list is rebuilt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::view_state) enum RowKey {
    File(PathBuf),
    Mail(DocumentId),
}

impl SearchView {
    /// Builds the list from the results and the mails of the origin. With
    /// mails in it the rows run by date, newest first, files and mails mixed;
    /// without, the files stay in the order of the results.
    pub fn rebuild_rows(&mut self) {
        let mails = self.mail_count();
        let files = if self.origin.includes_files() {
            self.results.len()
        } else {
            0
        };
        let mut rows: Vec<RowRef> = (0..files)
            .map(RowRef::File)
            .chain((0..mails).map(RowRef::Mail))
            .collect();
        if mails > 0 {
            rows.sort_by_cached_key(|row| std::cmp::Reverse(self.date_of(*row)));
        }
        self.rows = rows;
    }

    fn date_of(&self, row: RowRef) -> Option<SystemTime> {
        match row {
            RowRef::File(index) => self.results.get(index)?.modified,
            RowRef::Mail(place) => self.mail.shown_at(place)?.hit.sent_at.map(SystemTime::from),
        }
    }

    pub fn row_at(&self, index: usize) -> Option<RowRef> {
        self.rows.get(index).copied()
    }

    /// The file of the row at `index`, when it is a file row.
    pub fn file_at(&self, index: usize) -> Option<&FileResult> {
        match self.row_at(index)? {
            RowRef::File(file) => self.results.get(file),
            RowRef::Mail(_) => None,
        }
    }

    /// The mail of the row at `index`, when it is a mail row.
    pub fn mail_at(&self, index: usize) -> Option<&FoundMail> {
        match self.row_at(index)? {
            RowRef::Mail(place) => self.mail.shown_at(place),
            RowRef::File(_) => None,
        }
    }

    pub(in crate::view_state) fn cursor_key(&self) -> Option<RowKey> {
        let index = self.cursor?;
        match self.row_at(index)? {
            RowRef::File(file) => Some(RowKey::File(self.results.get(file)?.path.clone())),
            RowRef::Mail(place) => Some(RowKey::Mail(self.mail.shown_at(place)?.hit.id)),
        }
    }

    /// Where the row `key` stands now.
    pub(in crate::view_state) fn position_of(&self, wanted: Option<&RowKey>) -> Option<usize> {
        let key = wanted?;
        self.rows.iter().position(|row| match (row, key) {
            (RowRef::File(file), RowKey::File(path)) => self
                .results
                .get(*file)
                .is_some_and(|result| &result.path == path),
            (RowRef::Mail(place), RowKey::Mail(id)) => self
                .mail
                .shown_at(*place)
                .is_some_and(|found| found.hit.id == *id),
            _ => false,
        })
    }

    /// Row `index`, or the last one when the list is shorter; `None` without rows.
    pub(in crate::view_state) fn nearest_row(&self, index: usize) -> Option<usize> {
        self.row_count().checked_sub(1).map(|last| index.min(last))
    }

    /// The user put the cursor on `row`: it does not go back to a place kept before.
    pub(in crate::view_state) fn put_cursor(&mut self, row: usize) {
        self.cursor = Some(row);
        self.cursor_moved_by_user = true;
        self.place_kept = None;
    }

    /// The item and the row number the cursor keeps while the list is rebuilt: its own when it
    /// `holds` its place, else the first row.
    pub(in crate::view_state) fn cursor_place(&self, holds: bool) -> (Option<RowKey>, usize) {
        let row = self.cursor.filter(|_| holds);
        (row.and_then(|_| self.cursor_key()), row.unwrap_or(0))
    }

    /// Puts the cursor on the item of `place`, or on its row number when the item is gone.
    pub(in crate::view_state) fn put_back(&mut self, place: &(Option<RowKey>, usize)) {
        self.cursor = self
            .position_of(place.0.as_ref())
            .or_else(|| self.nearest_row(place.1));
    }

    /// The same question is asked again: the cursor comes back to its row.
    pub fn remember_place(&mut self) {
        if !self.cursor_moved_by_user {
            return;
        }
        if let Some(place) = self.cursor_key().zip(self.cursor) {
            self.place_kept = Some(place);
        }
    }

    /// Another question: it starts at the top.
    pub fn forget_place(&mut self) {
        self.place_kept = None;
        self.cursor_moved_by_user = false;
    }

    /// Puts the cursor back on the item it was on, or on its old row number while the item is
    /// not listed. Once it is found or the search is over, the cursor stays where it stands.
    pub fn settle_place(&mut self) {
        let Some((key, row)) = self.place_kept.take() else {
            return;
        };
        let found = self.position_of(Some(&key));
        self.cursor = found.or_else(|| self.nearest_row(row));
        if found.is_none() && self.running {
            self.place_kept = Some((key, row));
        } else {
            self.cursor_moved_by_user = self.cursor.is_some();
        }
    }

    /// Changes the mails and rebuilds the list. A cursor the user moved stays on its row, or on
    /// its row number when the row is gone; else it is on the first one.
    fn change_mails(&mut self, change: impl FnOnce(&mut MailFilters)) {
        let place = self.cursor_place(self.cursor_moved_by_user || self.place_kept.is_some());
        change(&mut self.mail);
        self.rebuild_rows();
        self.put_back(&place);
    }

    /// The index answered the mails of the words.
    pub fn mail_ran(&mut self, hits: Vec<MailHit>) {
        self.change_mails(|mail| mail.ran(hits));
    }

    pub fn mail_failed(&mut self, detail: String) {
        self.change_mails(|mail| mail.failed(detail));
    }

    pub fn toggle_mail_facet(&mut self, value: MailFacetValue) {
        self.change_mails(|mail| mail.toggle(value));
    }

    pub fn clear_mail_facet(&mut self, facet: MailFacet) {
        self.change_mails(|mail| mail.clear(facet));
    }

    /// For a search that has no index to ask.
    pub fn clear_mail_answer(&mut self) {
        self.change_mails(MailFilters::clear_answer);
    }

    /// The file rows in view whose provenance was not asked yet, marked as
    /// asked: the caller looks them all up in one go.
    pub fn provenance_to_ask(&mut self, visible_rows: usize) -> Vec<PathBuf> {
        let end = (self.scroll_offset + visible_rows).min(self.rows.len());
        let mut wanted = Vec::new();
        for index in self.scroll_offset..end {
            let Some(result) = self.file_at(index) else {
                continue;
            };
            if !result.is_dir && !self.provenance_asked.contains(&result.path) {
                wanted.push(result.path.clone());
            }
        }
        self.provenance_asked.extend(wanted.iter().cloned());
        wanted
    }

    pub fn add_provenance(&mut self, found: Vec<FileProvenance>) {
        for item in found {
            self.provenance.insert(item.path.clone(), item);
        }
    }

    pub fn provenance_of(&self, path: &std::path::Path) -> Option<&FileProvenance> {
        self.provenance.get(path)
    }
}

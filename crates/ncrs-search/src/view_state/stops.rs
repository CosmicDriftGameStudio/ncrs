//! What of the search has the keyboard, and where the keys lead from there.

use ncrs_ui_kit::page::keys::KeyMode;

use super::SearchView;

/// What can have the keyboard: the four text fields, the choice of the origin and the hits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchField {
    /// The name pattern at the top.
    Names,
    /// The folder the search looks in, right below the names.
    Folder,
    /// The text to find in the files; there while `in_files` is on.
    Query,
    /// The choice between files, mails and both; it takes the arrow keys.
    Origin,
    Exclude,
    /// The hits, or the box that stands in their place.
    List,
}

impl SearchField {
    /// From top to bottom, as on the screen.
    const IN_ORDER: [Self; 6] = [
        Self::Names,
        Self::Folder,
        Self::Query,
        Self::Origin,
        Self::Exclude,
        Self::List,
    ];
}

impl SearchView {
    /// Field while a text field has the keyboard, else List.
    pub fn key_mode(&self) -> KeyMode {
        match self.focused {
            SearchField::Names
            | SearchField::Folder
            | SearchField::Query
            | SearchField::Exclude => KeyMode::Field,
            SearchField::Origin | SearchField::List => KeyMode::List,
        }
    }

    /// Whether `stop` is on the screen now.
    pub fn shows(&self, stop: SearchField) -> bool {
        match stop {
            SearchField::Names | SearchField::Folder | SearchField::List => true,
            SearchField::Query => self.in_files,
            SearchField::Origin => self.filters.is_some(),
            SearchField::Exclude => self.filters.is_none() || self.more_is_open(),
        }
    }

    /// The stop after the focused one, or before it; `None` past either end. The folder of a
    /// server is plain text: there is no field to type in.
    pub fn next_stop(&self, back: bool, side_is_remote: bool) -> Option<SearchField> {
        let order = SearchField::IN_ORDER;
        let at = order.iter().position(|stop| *stop == self.focused)?;
        let shown = |stop: &&SearchField| {
            self.shows(**stop) && !(side_is_remote && **stop == SearchField::Folder)
        };
        if back {
            order.iter().take(at).rev().find(shown).copied()
        } else {
            order.iter().skip(at + 1).find(shown).copied()
        }
    }

    /// The text field the content is typed into: the content field while it is asked, else
    /// the names.
    pub fn content_field(&self) -> SearchField {
        if self.in_files {
            SearchField::Query
        } else {
            SearchField::Names
        }
    }

    /// Escape on the hits folds the part that was opened; a value in exclude keeps it open, and
    /// then Escape leaves the search as everywhere.
    pub fn escape_folds_more(&self) -> bool {
        self.more_requested && self.exclude.trim().is_empty() && self.filters.is_some()
    }
}

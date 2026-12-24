//! Opening the search and changing its fields from outside the view.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ncrs_core::PanelSide;
use ncrs_i18n::Language;
use ncrs_index::{KindCatalog, QuerySpec, SavedQueryId};
use ncrs_ui_kit::page::keys::KeyMode;

use crate::filters::SearchFilters;
use crate::state::Search;
use crate::view_state::{SearchField, SearchView};

impl Search {
    /// The search view, while it is up and its panel is the active one.
    pub fn open_view(&self, has_keys: bool) -> Option<&SearchView> {
        self.view.as_ref().filter(|_| has_keys)
    }

    /// The next field takes the focus: the key that opened the search was
    /// pressed again.
    pub fn focus_next_field(&mut self, side_is_remote: bool) {
        if let Some(view) = self.view.as_mut() {
            view.focused = view
                .next_stop(false, side_is_remote)
                .unwrap_or(SearchField::Names);
        }
    }

    /// Shows the search in place of the panel on `side`, below `root`. A view
    /// kept from before keeps its fields and options, and opens in a text field
    /// that is on show. The filters exist when the index can answer.
    pub fn show(&mut self, side: PanelSide, root: PathBuf, indexed: bool, kinds: Arc<KindCatalog>) {
        self.side = side;
        self.open = true;
        let view = self
            .view
            .get_or_insert_with(|| SearchView::new(root.clone()));
        if view.root != root {
            view.forget_place();
        }
        view.set_root(root);
        view.filters = if indexed {
            view.filters
                .take()
                .or_else(|| Some(SearchFilters::new(kinds)))
        } else {
            None
        };
        if view.key_mode() == KeyMode::List || !view.shows(view.focused) {
            view.focused = view.content_field();
        }
    }

    /// The words typed in the box that asked, or the words of a report: they
    /// are searched in the files. Without words only the names are searched.
    pub fn set_query(&mut self, text: String) {
        if let Some(view) = self.view.as_mut() {
            view.in_files = !text.is_empty();
            view.focused = view.content_field();
            view.query = text;
            view.forget_place();
        }
    }

    /// The query and the filters of a report's criteria. With a `report` the
    /// search changes that one.
    pub fn start_from(&mut self, spec: &QuerySpec, report: Option<SavedQueryId>) {
        self.set_query(spec.full_text.clone().unwrap_or_default());
        if let Some(filters) = self.view.as_mut().and_then(|view| view.filters.as_mut()) {
            match report {
                Some(id) => filters.edit_report(id, spec),
                None => filters.start_from(spec),
            }
        }
    }

    /// The folder and the name of the file under the cursor, for showing it
    /// in its folder.
    pub fn cursor_location(&self, has_keys: bool) -> Option<(PathBuf, OsString)> {
        let (path, _) = self.open_view(has_keys)?.cursor_target()?;
        let directory = path.parent()?.to_path_buf();
        let name = path.file_name()?.to_os_string();
        Some((directory, name))
    }

    /// What the status bar shows instead of the panel's entry while the
    /// search has the keys: the cursor's file below the root. Empty without a
    /// cursor, so the panel's entry does not pose as the search's.
    pub fn status(&self, has_keys: bool) -> Option<String> {
        if !has_keys {
            return None;
        }
        let view = self.view.as_ref()?;
        let Some((path, _)) = view.cursor_target() else {
            return Some(String::new());
        };
        let relative = path.strip_prefix(&view.root).unwrap_or(&path);
        Some(relative.display().to_string())
    }

    /// The path of the hit under the cursor with what the Hermes column marks for it, for the
    /// status bar. Empty without a cursor, as in `status`.
    pub fn status_with_hermes(&self, has_keys: bool, lang: Language) -> Option<String> {
        let path = self.status(has_keys)?;
        let hermes = self
            .view
            .as_ref()
            .and_then(|view| crate::view::cursor_hermes_note(view, lang));
        Some(match hermes {
            Some(note) if path.is_empty() => note,
            Some(note) => format!("{path}  \u{b7}  {note}"),
            None => path,
        })
    }

    /// "Suche in ~ · Stadtwerke Nord · Abschlag": where the search looks, the sender it is
    /// narrowed to and the words it asks for, for the status bar while no file is under the cursor.
    pub fn summary_line(&self, home: &Path, lang: Language) -> Option<String> {
        let view = self.view.as_ref()?;
        let sender = view
            .filters
            .as_ref()
            .and_then(|filters| filters.selection().sender.clone());
        let words = view.query.trim();
        let parts = std::iter::once(crate::view::title_without_theme(view, lang, home))
            .chain(sender)
            .chain((!words.is_empty()).then(|| words.to_owned()));
        Some(parts.collect::<Vec<_>>().join(" \u{b7} "))
    }
}

#[cfg(test)]
mod tests {
    use iced::Size;

    use super::*;

    fn search_with_view() -> Search {
        let mut search = Search::new(Size::new(1200.0, 800.0));
        search.view = Some(SearchView::new(PathBuf::from("/root")));
        search
    }

    #[test]
    fn the_text_of_an_old_report_becomes_the_text_in_files() {
        let mut search = search_with_view();
        let spec = QuerySpec {
            full_text: Some("invoice".to_owned()),
            ..QuerySpec::default()
        };
        search.start_from(&spec, None);
        let view = search.view.unwrap();
        assert_eq!(view.query, "invoice");
        assert!(view.in_files);
        assert_eq!(view.focused, SearchField::Query);
        assert_eq!(view.content_text(), "invoice");
    }

    #[test]
    fn a_kept_search_opens_in_a_text_field_that_is_on_show() {
        let mut search = search_with_view();
        let mut opened_from = |focused, indexed| {
            search.view.as_mut().unwrap().focused = focused;
            search.show(
                PanelSide::Left,
                PathBuf::from("/root"),
                indexed,
                Arc::default(),
            );
            search.view.as_ref().unwrap().focused
        };

        assert_eq!(opened_from(SearchField::List, true), SearchField::Names);
        assert_eq!(opened_from(SearchField::Origin, true), SearchField::Names);
        assert_eq!(opened_from(SearchField::Folder, true), SearchField::Folder);
        assert_eq!(
            opened_from(SearchField::Exclude, false),
            SearchField::Exclude
        );
        assert_eq!(
            opened_from(SearchField::Exclude, true),
            SearchField::Names,
            "with filters the field is folded away"
        );
    }

    #[test]
    fn the_search_key_pressed_again_goes_round_and_leaves_out_the_folder_of_a_server() {
        let round = |side_is_remote| {
            let mut search = search_with_view();
            [(); 4].map(|()| {
                search.focus_next_field(side_is_remote);
                search.view.as_ref().unwrap().focused
            })
        };
        use SearchField as F;
        assert_eq!(round(false), [F::Folder, F::Exclude, F::List, F::Names]);
        assert_eq!(round(true), [F::Exclude, F::List, F::Names, F::Exclude]);
    }

    #[test]
    fn a_report_without_text_searches_names_only() {
        let mut search = search_with_view();
        if let Some(view) = search.view.as_mut() {
            view.in_files = true;
        }
        search.start_from(&QuerySpec::default(), None);
        let view = search.view.unwrap();
        assert!(!view.in_files);
        assert_eq!(view.focused, SearchField::Names);
    }

    #[test]
    fn words_typed_in_the_box_are_searched_in_the_files() {
        let mut search = search_with_view();
        search.set_query("words".to_owned());
        let view = search.view.unwrap();
        assert!(view.in_files);
        assert_eq!(view.query, "words");
    }
}

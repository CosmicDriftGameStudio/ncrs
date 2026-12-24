//! Showing the hits of a search in a panel, and leaving that list again.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use iced::Task;
use ncrs_core::PanelSide;
use ncrs_i18n::{fill_template, Language, Msg};

use crate::hit_list::{read_hit_files, HitList, HitListMessage};
use crate::state::Panels;

/// What a hit list message asks of the app, which the panels cannot do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitListAsk {
    /// Escape: leave the list of the active panel and go back to the search.
    BackToSearch,
    /// Leave the list of this panel, nothing else.
    Leave(PanelSide),
    ShowOnOtherSide,
}

/// The hits a search hands to a panel.
#[derive(Debug)]
pub struct Hits {
    pub paths: Vec<PathBuf>,
    pub query: String,
    /// The folder the search ran in.
    pub scope: PathBuf,
}

/// The folder a hit lies in and its file name.
pub fn folder_and_name(hit: &Path) -> Option<(PathBuf, OsString)> {
    Some((
        hit.parent().map(PathBuf::from)?,
        hit.file_name().map(OsString::from)?,
    ))
}

impl Panels {
    /// Lists `hits` in the panel on `target`. The files are read on the blocking
    /// pool; the panel shows itself loading meanwhile.
    pub fn list_hits(&mut self, target: PanelSide, hits: Hits) -> Task<HitListMessage> {
        let panel = self.panel_mut(target);
        let return_to = panel
            .hit_list
            .as_ref()
            .map_or_else(|| panel.path.clone(), |list| list.return_to.clone());
        let request_id = panel.begin_hit_list(HitList {
            query: hits.query,
            scope: hits.scope,
            return_to,
        });
        self.active = target;
        read_hit_files(target, request_id, hits.paths)
    }

    /// Reads the files of the list again: the rows that vanished drop out.
    pub fn refresh_hit_list(&mut self, side: PanelSide) -> Task<HitListMessage> {
        let panel = self.panel_mut(side);
        let paths: Vec<PathBuf> = panel
            .entries
            .iter()
            .map(|entry| entry.path.clone())
            .collect();
        let request_id = panel.begin_load();
        read_hit_files(side, request_id, paths)
    }

    pub fn update_hit_list(
        &mut self,
        message: HitListMessage,
        visible_rows: usize,
    ) -> Option<HitListAsk> {
        match message {
            HitListMessage::Read {
                side,
                request_id,
                entries,
            } => {
                let panel = self.panel_mut(side);
                if panel.request_id == request_id && panel.is_hit_list() {
                    let cursor_before = panel.selected_entry().map(|entry| entry.path.clone());
                    let tags_before = panel.selection.clone();
                    panel.apply_hit_entries(entries, visible_rows);
                    let cursor_now = panel.selected_entry().map(|entry| &entry.path);
                    if cursor_now != cursor_before.as_ref() || panel.selection != tags_before {
                        self.close_menu_of_reloaded(side);
                    }
                }
                None
            }
            HitListMessage::BackToSearch => Some(HitListAsk::BackToSearch),
            HitListMessage::Close(side) => Some(HitListAsk::Leave(side)),
            HitListMessage::ShowOnOtherSide => Some(HitListAsk::ShowOnOtherSide),
            HitListMessage::RemoveFromList => {
                let panel = self.active_panel_mut();
                if !panel.is_hit_list() {
                    return None;
                }
                let mut paths: Vec<PathBuf> = panel
                    .entries
                    .iter()
                    .filter(|entry| panel.selection.is_tagged(&entry.path))
                    .map(|entry| entry.path.clone())
                    .collect();
                if paths.is_empty() {
                    paths.extend(panel.selected_entry().map(|entry| entry.path.clone()));
                }
                panel.remove_hits(&paths, visible_rows);
                None
            }
        }
    }

    /// Drops the list of `side`; the folder it came from is what to show next.
    pub fn leave_hit_list(&mut self, side: PanelSide) -> Option<PathBuf> {
        let list = self.panel_mut(side).drop_hit_list()?;
        self.context_menu = None;
        Some(list.return_to)
    }

    /// The panel `other` shows a folder next, so its hit list is gone.
    pub fn leave_hit_list_for_hit(&mut self, other: PanelSide) {
        self.panel_mut(other).drop_hit_list();
        self.active = other;
    }
}

/// The path bar of a hit list: what was searched for, where, and how many
/// files and folders it found. `scope_label` is the searched folder as the
/// path tabs write it.
pub fn hit_line_text(
    lang: Language,
    list: &HitList,
    (files, folders): (usize, usize),
    scope_label: &str,
) -> String {
    fill_template(
        lang.text(Msg::HitListPathBar),
        &[
            ("{query}", &list.query),
            ("{scope}", scope_label),
            ("{files}", &ncrs_ui_kit::format::files_counted(files, lang)),
            (
                "{folders}",
                &ncrs_ui_kit::format::folders_counted(folders, lang),
            ),
        ],
    )
}

#[cfg(test)]
mod tests {
    use iced::{Point, Size};
    use ncrs_core::{EntryDetails, FileEntry};

    use super::*;
    use crate::context_menu_flow::MenuFacts;
    use crate::panel::PanelState;

    const ROWS: usize = 20;

    fn hit(name: &str) -> FileEntry {
        FileEntry {
            name: OsString::from(name),
            path: PathBuf::from("/work").join(name),
            is_dir: false,
            is_symlink: false,
            is_parent: false,
            size: 0,
            modified: None,
            folder_size: None,
            details: EntryDetails::default(),
        }
    }

    /// The list is read (again) and holds `names`.
    fn read(panels: &mut Panels, names: &[&str]) {
        let request_id = panels.left.begin_load();
        let entries = names.iter().copied().map(hit).collect();
        let asked = panels.update_hit_list(
            HitListMessage::Read {
                side: PanelSide::Left,
                request_id,
                entries,
            },
            ROWS,
        );
        assert_eq!(asked, None);
    }

    /// The menu is open on `b` of the hits `a`, `b` and `c`.
    fn menu_on_b() -> Panels {
        let mut panels = Panels::new(
            PanelState::new(PathBuf::from("/work")),
            PanelState::new(PathBuf::from("/work")),
            PanelSide::Left,
        );
        panels.left.begin_hit_list(HitList {
            query: "x".to_owned(),
            scope: PathBuf::from("/work"),
            return_to: PathBuf::from("/work"),
        });
        read(&mut panels, &["a", "b", "c"]);
        panels.left.select(1, ROWS);
        panels.show_context_menu(
            PanelSide::Left,
            Point::ORIGIN,
            Size::new(1740.0, 1130.0),
            &MenuFacts::default(),
        );
        assert!(panels.context_menu.is_some());
        panels
    }

    #[test]
    fn the_menu_of_a_hit_closes_when_its_file_is_gone() {
        let mut panels = menu_on_b();
        read(&mut panels, &["a", "c"]);
        assert!(panels.context_menu.is_none());
    }

    #[test]
    fn the_menu_of_a_hit_stays_while_its_file_is_there() {
        let mut panels = menu_on_b();
        read(&mut panels, &["b", "c"]);
        assert!(panels.context_menu.is_some());
        assert_eq!(panels.left.selected_entry().unwrap().name, "b");
    }

    #[test]
    fn the_menu_of_a_hit_closes_when_a_marked_file_is_gone() {
        let mut panels = menu_on_b();
        panels.left.selection.toggle(Path::new("/work/c"));
        read(&mut panels, &["a", "b"]);
        assert!(panels.context_menu.is_none());
    }
}

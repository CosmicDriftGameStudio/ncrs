//! State of the tags page: every tag with the documents that have it, in
//! groups that fold, which of them the file list shows, and the steps of
//! renaming and deleting an own tag. No widgets and no tasks; the Hermes UI state owns it and
//! changes it from `update`, the view is `ui::tags`.

use ncrs_index::{tag_name, Kinds, RuleId, RuleSpec};

use ncrs_config::file_list_tags::{FileListTags, TagGroup};
use ncrs_filing::tags_work::{TagsFailure, TagsLoaded};
use ncrs_ui_kit::kit::Check;

/// A group with more tags than this shows [`SHOWN_OF_LONG_GROUP`] of them and
/// a link for the rest.
const SHORT_GROUP: usize = 3;
const SHOWN_OF_LONG_GROUP: usize = 2;

/// The groups in the order of the page.
pub const PAGE_GROUPS: [TagGroup; 5] = [
    TagGroup::Own,
    TagGroup::Kind,
    TagGroup::Sender,
    TagGroup::Recipient,
    TagGroup::Year,
];

const GROUPS_CLOSED_AT_FIRST: [TagGroup; 3] =
    [TagGroup::Sender, TagGroup::Recipient, TagGroup::Year];

/// One row of the table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TagRow {
    Group(TagGroup),
    Tag {
        group: TagGroup,
        /// As the index spells it; what the exceptions are keyed by.
        tag: String,
        documents: u64,
    },
    /// The link behind a long group.
    More {
        group: TagGroup,
        rest: usize,
    },
}

/// The step that waits for the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TagStep {
    Rename {
        tag: String,
        text: String,
    },
    ConfirmDelete(String),
    /// The question before the tag is taken out of the rules that ask for it
    /// and removed.
    ConfirmRelease(String),
}

/// What the menu of the row of an own tag offers, in the order it lists it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowMenuEntry {
    Rename,
    Remove,
}

pub const ROW_MENU_ENTRIES: [RowMenuEntry; 2] = [RowMenuEntry::Rename, RowMenuEntry::Remove];

/// The menu of the row of an own tag: the tag and the entry the cursor is on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowMenu {
    pub tag: String,
    pub cursor: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TagsProblem {
    /// Rules ask for this tag, so it stays.
    InUse {
        tag: String,
        rules: Vec<(RuleId, RuleSpec)>,
    },
    /// The work on the index failed; the technical detail stays English.
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct TagsPage {
    loaded: Option<TagsLoaded>,
    closed: Vec<TagGroup>,
    unfolded: Vec<TagGroup>,
    search: String,
    step: Option<TagStep>,
    row_menu: Option<RowMenu>,
    /// The tag whose deletion is running.
    deleting: Option<String>,
    problem: Option<TagsProblem>,
    /// A change is running; the page takes no new one.
    busy: bool,
    kinds: Kinds,
}

impl TagsPage {
    pub fn new(kinds: Kinds) -> Self {
        Self {
            loaded: None,
            closed: GROUPS_CLOSED_AT_FIRST.to_vec(),
            unfolded: Vec::new(),
            search: String::new(),
            step: None,
            row_menu: None,
            deleting: None,
            problem: None,
            busy: true,
            kinds,
        }
    }

    pub fn set_kinds(&mut self, kinds: Kinds) {
        self.kinds = kinds;
    }

    pub fn kinds(&self) -> &Kinds {
        &self.kinds
    }

    pub fn is_loaded(&self) -> bool {
        self.loaded.is_some()
    }

    pub fn has_tags(&self) -> bool {
        PAGE_GROUPS
            .into_iter()
            .any(|group| !self.tags_of(group).is_empty())
    }

    pub fn is_busy(&self) -> bool {
        self.busy
    }

    pub fn begin_change(&mut self) {
        self.busy = true;
    }

    pub fn search(&self) -> &str {
        &self.search
    }

    pub fn step(&self) -> Option<&TagStep> {
        self.step.as_ref()
    }

    pub fn problem(&self) -> Option<&TagsProblem> {
        self.problem.as_ref()
    }

    pub fn is_open(&self, group: TagGroup) -> bool {
        !self.closed.contains(&group)
    }

    /// Typing in the fields takes the keys: the search and the new name.
    pub fn is_editing(&self) -> bool {
        matches!(self.step, Some(TagStep::Rename { .. }))
    }

    fn tags_of(&self, group: TagGroup) -> &[(String, u64)] {
        let Some(loaded) = &self.loaded else {
            return &[];
        };
        match group {
            TagGroup::Own => &loaded.tally.own,
            TagGroup::Kind => &loaded.tally.kind,
            TagGroup::Sender => &loaded.tally.sender,
            TagGroup::Recipient => &loaded.tally.recipient,
            TagGroup::Year => &loaded.tally.year,
        }
    }

    /// How many documents carry the tag; 0 for a tag the tally does not know.
    pub fn documents_of(&self, group: TagGroup, tag: &str) -> u64 {
        self.tags_of(group)
            .iter()
            .find(|(listed, _)| listed == tag)
            .map_or(0, |(_, documents)| *documents)
    }

    /// How many tags the group has.
    pub fn tag_count(&self, group: TagGroup) -> usize {
        self.tags_of(group).len()
    }

    /// The tag as the page and the file list word it.
    pub fn label(&self, group: TagGroup, tag: &str) -> String {
        match group {
            TagGroup::Kind => self.kinds.kind_tag_word(tag),
            TagGroup::Own | TagGroup::Sender | TagGroup::Recipient | TagGroup::Year => {
                tag.to_owned()
            }
        }
    }

    fn matches_search(&self, group: TagGroup, tag: &str) -> bool {
        let wanted = self.search.trim().to_lowercase();
        wanted.is_empty()
            || tag.contains(&wanted)
            || self.label(group, tag).to_lowercase().contains(&wanted)
    }

    fn is_searching(&self) -> bool {
        !self.search.trim().is_empty()
    }

    /// What the table shows now: the groups, and below the open ones their
    /// tags. A search shows the tags it finds in every group.
    pub fn rows(&self) -> Vec<TagRow> {
        let searching = self.is_searching();
        let mut rows = Vec::new();
        for group in PAGE_GROUPS {
            let tags: Vec<&(String, u64)> = self
                .tags_of(group)
                .iter()
                .filter(|(tag, _)| self.matches_search(group, tag))
                .collect();
            if searching && tags.is_empty() {
                continue;
            }
            rows.push(TagRow::Group(group));
            if !searching && !self.is_open(group) {
                continue;
            }
            let all = searching
                || group == TagGroup::Own
                || self.unfolded.contains(&group)
                || tags.len() <= SHORT_GROUP;
            let shown = if all { tags.len() } else { SHOWN_OF_LONG_GROUP };
            rows.extend(tags.iter().take(shown).map(|(tag, documents)| TagRow::Tag {
                group,
                tag: tag.clone(),
                documents: *documents,
            }));
            if !all {
                rows.push(TagRow::More {
                    group,
                    rest: tags.len().saturating_sub(shown),
                });
            }
        }
        rows
    }

    /// Whether the file list shows the tag: its exception, else its group.
    pub fn tag_check(&self, setting: &FileListTags, group: TagGroup, tag: &str) -> Check {
        let shown = self
            .loaded
            .as_ref()
            .and_then(|loaded| loaded.exceptions.get(&(group, tag.to_owned())).copied())
            .unwrap_or_else(|| setting.has_group(group));
        if shown {
            Check::On
        } else {
            Check::Off
        }
    }

    /// The default of the group; mixed when tags of it are exceptions.
    pub fn group_check(&self, setting: &FileListTags, group: TagGroup) -> Check {
        let has_exception = self.loaded.as_ref().is_some_and(|loaded| {
            self.tags_of(group)
                .iter()
                .any(|(tag, _)| loaded.exceptions.contains_key(&(group, tag.clone())))
        });
        if has_exception {
            Check::Mixed
        } else if setting.has_group(group) {
            Check::On
        } else {
            Check::Off
        }
    }

    /// The exception to store when the tag is switched: none when the new
    /// state is the default of its group.
    pub fn exception_after_toggle(
        &self,
        setting: &FileListTags,
        group: TagGroup,
        tag: &str,
    ) -> Option<bool> {
        let now = self.tag_check(setting, group, tag) == Check::On;
        let default = setting.has_group(group);
        (!now != default).then_some(!now)
    }

    /// The tags of the group that have an exception.
    pub fn exceptional_tags(&self, group: TagGroup) -> Vec<String> {
        let Some(loaded) = &self.loaded else {
            return Vec::new();
        };
        self.tags_of(group)
            .iter()
            .filter(|(tag, _)| loaded.exceptions.contains_key(&(group, tag.clone())))
            .map(|(tag, _)| tag.clone())
            .collect()
    }

    /// The group is switched on unless it is on whole already.
    pub fn group_will_be_on(&self, setting: &FileListTags, group: TagGroup) -> bool {
        self.group_check(setting, group) != Check::On
    }

    /// What the work returned; a step that was up is over.
    pub fn loaded(&mut self, loaded: TagsLoaded) {
        self.loaded = Some(loaded);
        self.busy = false;
        self.step = None;
        self.deleting = None;
        self.problem = None;
    }

    pub fn failed(&mut self, failure: TagsFailure) {
        self.busy = false;
        self.step = None;
        self.problem = Some(match failure {
            TagsFailure::InUse(rules) => TagsProblem::InUse {
                tag: self.deleting.take().unwrap_or_default(),
                rules,
            },
            TagsFailure::Other(detail) => TagsProblem::Failed(detail),
        });
    }

    pub fn toggle_open(&mut self, group: TagGroup) {
        if let Some(position) = self.closed.iter().position(|known| *known == group) {
            self.closed.remove(position);
        } else {
            self.closed.push(group);
        }
    }

    pub fn unfold(&mut self, group: TagGroup) {
        if !self.unfolded.contains(&group) {
            self.unfolded.push(group);
        }
    }

    pub fn set_search(&mut self, text: String) {
        self.search = text;
    }

    pub fn start_rename(&mut self, tag: String) {
        if self.busy {
            return;
        }
        self.problem = None;
        self.step = Some(TagStep::Rename {
            text: tag.clone(),
            tag,
        });
    }

    pub fn set_rename_text(&mut self, typed: String) {
        if let Some(TagStep::Rename { text, .. }) = &mut self.step {
            *text = typed;
        }
    }

    /// Enter in the field: the tag and the name to make of it, unless the name
    /// stays or is empty.
    pub fn begin_rename(&mut self) -> Option<(String, String)> {
        let Some(TagStep::Rename { tag, text }) = &self.step else {
            return None;
        };
        let (old_name, new_name) = (tag.clone(), tag_name(text));
        if self.busy || new_name.is_empty() || new_name == old_name {
            self.step = None;
            return None;
        }
        self.busy = true;
        Some((old_name, new_name))
    }

    pub fn ask_delete(&mut self, tag: String) {
        if self.busy {
            return;
        }
        self.problem = None;
        self.step = Some(TagStep::ConfirmDelete(tag));
    }

    pub fn begin_delete(&mut self) -> Option<String> {
        let Some(TagStep::ConfirmDelete(tag)) = &self.step else {
            return None;
        };
        let name = tag.clone();
        if self.busy {
            return None;
        }
        self.busy = true;
        self.deleting = Some(name.clone());
        Some(name)
    }

    /// "Take out of the rules and remove …": the question opens; the box about
    /// the rules stays under it.
    pub fn ask_release(&mut self, tag: String) {
        if self.busy {
            return;
        }
        self.step = Some(TagStep::ConfirmRelease(tag));
    }

    pub fn begin_release(&mut self) -> Option<String> {
        let Some(TagStep::ConfirmRelease(tag)) = &self.step else {
            return None;
        };
        let name = tag.clone();
        if self.busy {
            return None;
        }
        self.busy = true;
        self.deleting = Some(name.clone());
        Some(name)
    }

    /// Closes the box about a tag that rules use; whether there was one.
    pub fn dismiss_problem(&mut self) -> bool {
        self.problem.take().is_some()
    }

    /// The box about a tag in use is up.
    pub fn shows_in_use(&self) -> bool {
        matches!(self.problem, Some(TagsProblem::InUse { .. }))
    }

    pub fn row_menu(&self) -> Option<&RowMenu> {
        self.row_menu.as_ref()
    }

    /// Opens the menu of an own tag; nothing for another name, while a change
    /// runs or while a question is up.
    pub fn open_row_menu(&mut self, tag: &str) {
        let is_own = self
            .loaded
            .as_ref()
            .is_some_and(|loaded| loaded.tally.own.iter().any(|(name, _)| name == tag));
        if is_own && !self.busy && self.step.is_none() {
            self.row_menu = Some(RowMenu {
                tag: tag.to_owned(),
                cursor: 0,
            });
        }
    }

    /// The cursor steps through the entries and wraps around.
    pub fn step_row_menu(&mut self, delta: isize) {
        if let Some(menu) = &mut self.row_menu {
            let count = ROW_MENU_ENTRIES.len() as isize;
            menu.cursor = (menu.cursor as isize + delta).rem_euclid(count) as usize;
        }
    }

    pub fn set_row_menu_cursor(&mut self, cursor: usize) {
        if let Some(menu) = self
            .row_menu
            .as_mut()
            .filter(|_| cursor < ROW_MENU_ENTRIES.len())
        {
            menu.cursor = cursor;
        }
    }

    /// Closes the menu; whether there was one.
    pub fn close_row_menu(&mut self) -> bool {
        self.row_menu.take().is_some()
    }

    /// Closes the menu and returns what the cursor was on, with the tag.
    pub fn take_row_menu_choice(&mut self) -> Option<(RowMenuEntry, String)> {
        let menu = self.row_menu.take()?;
        let entry = *ROW_MENU_ENTRIES.get(menu.cursor)?;
        Some((entry, menu.tag))
    }

    /// The rename or the delete question is up.
    pub fn dialog_is_open(&self) -> bool {
        self.step.is_some()
    }

    /// Escape backs out of the step that is up first. Whether there was one.
    pub fn cancel_step(&mut self) -> bool {
        self.step.take().is_some()
    }
}

#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: a failing assertion is the signal"
)]
#[cfg(any(test, feature = "test-support"))]
pub mod fixtures {
    use super::*;
    use ncrs_config::file_list_tags::TagExceptions;
    use ncrs_index::{KindLanguage, TagTally};

    pub fn tags(names: &[&str]) -> Vec<(String, u64)> {
        names.iter().map(|name| ((*name).to_owned(), 3)).collect()
    }

    pub fn loaded_page() -> TagsPage {
        let mut page = TagsPage::new(Kinds::built_in(KindLanguage::English));
        page.loaded(TagsLoaded {
            tally: TagTally {
                own: tags(&["steuer", "offen", "privat"]),
                kind: tags(&["invoice", "contract", "decision"]),
                sender: tags(&["telekom", "stadtwerke", "bank", "versicherung"]),
                recipient: tags(&["firma-a-gmbh"]),
                year: tags(&["2026", "2025"]),
            },
            exceptions: TagExceptions::from([((TagGroup::Kind, "decision".to_owned()), false)]),
        });
        page
    }

    pub fn groups_and_tags(page: &TagsPage) -> Vec<String> {
        page.rows()
            .into_iter()
            .map(|row| match row {
                TagRow::Group(group) => format!("group {}", group.name()),
                TagRow::Tag { tag, .. } => tag,
                TagRow::More { rest, .. } => format!("{rest} more"),
            })
            .collect()
    }
}

#[cfg(test)]
// A failing assertion in a test is the signal, so `unwrap` belongs here; the
// lint is meant for the production paths.
mod tests {
    use super::fixtures::{groups_and_tags, loaded_page};
    use super::*;

    #[test]
    fn the_first_groups_are_open_and_the_others_folded() {
        assert_eq!(
            groups_and_tags(&loaded_page()),
            [
                "group own",
                "steuer",
                "offen",
                "privat",
                "group kind",
                "invoice",
                "contract",
                "decision",
                "group sender",
                "group recipient",
                "group year",
            ]
        );
    }

    #[test]
    fn a_long_group_shows_two_tags_and_the_rest_behind_a_link() {
        let mut page = loaded_page();
        page.toggle_open(TagGroup::Sender);

        let rows = groups_and_tags(&page);
        assert!(rows
            .windows(4)
            .any(|part| part == ["group sender", "telekom", "stadtwerke", "2 more"]));

        page.unfold(TagGroup::Sender);
        assert!(groups_and_tags(&page).contains(&"versicherung".to_owned()));
    }

    #[test]
    fn a_search_lists_the_matches_of_every_group_even_in_folded_ones() {
        let mut page = loaded_page();
        page.set_search("tele".to_owned());
        assert_eq!(groups_and_tags(&page), ["group sender", "telekom"]);

        page.set_search("invoice".to_owned());
        assert_eq!(groups_and_tags(&page), ["group kind", "invoice"]);
    }

    #[test]
    fn an_exception_makes_the_group_mixed_and_flips_only_its_tag() {
        let page = loaded_page();
        let setting = FileListTags::default();

        assert_eq!(page.group_check(&setting, TagGroup::Kind), Check::Mixed);
        assert_eq!(page.group_check(&setting, TagGroup::Own), Check::On);
        assert_eq!(page.group_check(&setting, TagGroup::Sender), Check::Off);
        assert_eq!(
            page.tag_check(&setting, TagGroup::Kind, "decision"),
            Check::Off
        );
        assert_eq!(
            page.tag_check(&setting, TagGroup::Kind, "invoice"),
            Check::On
        );
    }

    #[test]
    fn switching_a_tag_back_to_its_group_default_removes_the_exception() {
        let page = loaded_page();
        let setting = FileListTags::default();

        assert_eq!(
            page.exception_after_toggle(&setting, TagGroup::Kind, "decision"),
            None
        );
        assert_eq!(
            page.exception_after_toggle(&setting, TagGroup::Kind, "invoice"),
            Some(false)
        );
        assert_eq!(
            page.exception_after_toggle(&setting, TagGroup::Sender, "telekom"),
            Some(true)
        );
    }

    #[test]
    fn renaming_keeps_the_page_still_when_the_name_stays_or_is_empty() {
        let mut page = loaded_page();
        page.start_rename("steuer".to_owned());
        assert!(page.is_editing());
        assert_eq!(page.begin_rename(), None);
        assert!(!page.is_editing());

        page.start_rename("steuer".to_owned());
        page.set_rename_text("Steuer 2026".to_owned());
        assert_eq!(
            page.begin_rename(),
            Some(("steuer".to_owned(), "steuer-2026".to_owned()))
        );
        assert!(page.is_busy());
    }

    #[test]
    fn escape_backs_out_of_a_step_and_a_failure_shows_in_the_page() {
        let mut page = loaded_page();
        page.ask_delete("steuer".to_owned());
        assert!(page.cancel_step());
        assert!(!page.cancel_step());

        page.failed(TagsFailure::Other("disk".to_owned()));
        assert_eq!(
            page.problem(),
            Some(&TagsProblem::Failed("disk".to_owned()))
        );
    }

    fn refused(page: &mut TagsPage) {
        page.ask_delete("steuer".to_owned());
        assert_eq!(page.begin_delete().as_deref(), Some("steuer"));
        page.failed(TagsFailure::InUse(Vec::new()));
    }

    #[test]
    fn the_release_question_opens_only_for_a_page_that_is_not_busy_and_runs_once() {
        let mut page = loaded_page();
        refused(&mut page);
        assert!(page.shows_in_use());

        page.ask_release("steuer".to_owned());
        assert_eq!(
            page.step(),
            Some(&TagStep::ConfirmRelease("steuer".to_owned()))
        );
        assert_eq!(page.begin_release().as_deref(), Some("steuer"));
        assert!(page.is_busy());
        assert_eq!(page.begin_release(), None, "a second answer while it runs");

        let mut running = loaded_page();
        running.begin_change();
        running.ask_release("steuer".to_owned());
        assert_eq!(running.step(), None);
    }

    #[test]
    fn dismissing_the_box_says_whether_there_was_one() {
        let mut page = loaded_page();
        assert!(!page.dismiss_problem());
        refused(&mut page);
        assert!(page.dismiss_problem());
        assert!(!page.shows_in_use());
    }

    #[test]
    fn the_menu_of_a_row_opens_for_an_own_tag_only_and_hands_out_the_entry_chosen() {
        let mut page = loaded_page();
        page.open_row_menu("telekom");
        assert_eq!(page.row_menu(), None, "a tag Hermes names");

        page.open_row_menu("steuer");
        page.step_row_menu(1);
        assert_eq!(
            page.take_row_menu_choice(),
            Some((RowMenuEntry::Remove, "steuer".to_owned()))
        );
        assert_eq!(page.row_menu(), None);

        page.open_row_menu("steuer");
        page.step_row_menu(-1);
        assert_eq!(
            page.row_menu().map(|menu| menu.cursor),
            Some(ROW_MENU_ENTRIES.len() - 1),
            "up from the first entry wraps"
        );
        assert!(page.close_row_menu());
        assert!(!page.close_row_menu());
    }
}

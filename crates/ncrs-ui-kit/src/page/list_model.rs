//! The cursor, the marks and the folded heads of a list. All of it is known by key and not by
//! place, so a list that is read again, sorted or filtered keeps it.

use std::collections::{BTreeMap, BTreeSet};

use crate::kit::Check;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopKind {
    /// The head of a group, or the line that stands for its small rows.
    Head { open: bool },
    Row {
        /// The mark the row has until the user says otherwise; `None` has no box.
        starts_marked: Option<bool>,
        /// Only Space or a click on the row itself ticks it.
        by_hand: bool,
    },
}

/// One stop of the keyboard in a list, top to bottom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stop<K> {
    pub key: K,
    /// How deep it stands; the rows of a head are deeper than the head.
    pub level: u8,
    pub kind: StopKind,
}

impl<K> Stop<K> {
    pub const fn head(key: K, level: u8, open: bool) -> Self {
        let kind = StopKind::Head { open };
        Self { key, level, kind }
    }

    pub const fn row(key: K, level: u8, starts_marked: Option<bool>) -> Self {
        let kind = StopKind::Row {
            starts_marked,
            by_hand: false,
        };
        Self { key, level, kind }
    }

    /// A row the user has to tick itself, because what is done to it cannot be taken back.
    pub const fn row_by_hand(key: K, level: u8) -> Self {
        let kind = StopKind::Row {
            starts_marked: Some(false),
            by_hand: true,
        };
        Self { key, level, kind }
    }

    pub const fn is_row(&self) -> bool {
        matches!(self.kind, StopKind::Row { .. })
    }

    const fn by_hand(&self) -> bool {
        matches!(self.kind, StopKind::Row { by_hand: true, .. })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Mark {
    on: bool,
    /// The row was one to tick by hand when it was marked.
    by_hand: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListModel<K> {
    cursor: Option<K>,
    /// Where the cursor was last: the place it keeps when its row goes.
    at: usize,
    /// Where the run of Shift began.
    anchor: Option<K>,
    /// Only what the user said against `starts_marked`.
    marks: BTreeMap<K, Mark>,
    /// The heads that are not as the page starts them.
    flipped: BTreeSet<K>,
}

impl<K> Default for ListModel<K> {
    fn default() -> Self {
        Self {
            cursor: None,
            at: 0,
            anchor: None,
            marks: BTreeMap::new(),
            flipped: BTreeSet::new(),
        }
    }
}

impl<K: Ord + Clone> ListModel<K> {
    /// The place of the cursor: the first row until it was moved, and the old place when its row
    /// is gone.
    pub fn index(&self, stops: &[Stop<K>]) -> usize {
        match &self.cursor {
            None => stops.iter().position(Stop::is_row).unwrap_or(0),
            Some(key) => {
                let last = stops.len().saturating_sub(1);
                place_of(key, stops).unwrap_or_else(|| self.at.min(last))
            }
        }
    }

    /// The row or head the cursor was put on; `None` while it was never moved. Cheap: asks no stops.
    pub const fn key(&self) -> Option<&K> {
        self.cursor.as_ref()
    }

    pub fn cursor<'a>(&self, stops: &'a [Stop<K>]) -> Option<&'a Stop<K>> {
        stops.get(self.index(stops))
    }

    /// A cursor whose row is gone takes the row at its place; `true` when it had to. A list that is
    /// empty for a moment, while it is read again, changes nothing.
    pub(in crate::page) fn settle(&mut self, stops: &[Stop<K>]) -> bool {
        let at = self.index(stops);
        let Some(stop) = stops.get(at) else {
            return false;
        };
        self.at = at;
        let row_is_gone = self.cursor.as_ref().is_some_and(|key| *key != stop.key);
        if row_is_gone {
            self.cursor = Some(stop.key.clone());
        }
        row_is_gone
    }

    pub fn move_to(&mut self, key: K) {
        self.anchor = None;
        self.cursor = Some(key);
    }

    /// Moves by `delta` stops and holds at the ends.
    pub fn move_by(&mut self, delta: isize, stops: &[Stop<K>]) {
        self.anchor = None;
        self.step(delta, stops);
    }

    fn step(&mut self, delta: isize, stops: &[Stop<K>]) {
        let Some(last) = stops.len().checked_sub(1) else {
            return;
        };
        self.at = self.index(stops).saturating_add_signed(delta).min(last);
        self.cursor = stops.get(self.at).map(|stop| stop.key.clone());
    }

    /// Shift with a movement: marks from where the run began to the cursor, and unmarks what the
    /// cursor left behind. Only rows the cursor passes now change: others between the two may have
    /// been hidden, or elsewhere, until the list was filtered or sorted anew.
    pub fn extend_by(&mut self, delta: isize, stops: &[Stop<K>]) {
        if stops.is_empty() {
            return;
        }
        let from = self.index(stops);
        let begun_at = self.anchor.as_ref().and_then(|key| place_of(key, stops));
        let anchor = begun_at.unwrap_or(from);
        self.step(delta, stops);
        let to = self.at;
        let within = |at: usize, end: usize| at >= anchor.min(end) && at <= anchor.max(end);
        for (at, stop) in stops.iter().enumerate() {
            let was_within = begun_at.is_some() && within(at, from);
            if !stop.by_hand() && within(at, to) != was_within {
                self.set_mark(stop, !was_within);
            }
        }
        self.anchor = stops.get(anchor).map(|stop| stop.key.clone());
    }

    /// Whether the box of `stop` is ticked, to draw it and to act on it; `None` without a box. A row
    /// that was marked with others and has to be ticked by hand since is not: it would be deleted
    /// without the user having said so.
    pub fn is_on(&self, stop: &Stop<K>) -> Option<bool> {
        let StopKind::Row {
            starts_marked: Some(start),
            by_hand,
        } = stop.kind
        else {
            return None;
        };
        let counts = |mark: &&Mark| !mark.on || mark.by_hand || !by_hand;
        let said = self.marks.get(&stop.key).filter(counts);
        Some(said.map_or(start, |mark| mark.on))
    }

    fn set_mark(&mut self, stop: &Stop<K>, on: bool) {
        let StopKind::Row {
            starts_marked: Some(start),
            ..
        } = stop.kind
        else {
            return;
        };
        if start == on {
            self.marks.remove(&stop.key);
        } else {
            let by_hand = stop.by_hand();
            self.marks.insert(stop.key.clone(), Mark { on, by_hand });
        }
    }

    /// Space or a click on the box of this one row.
    pub fn toggle_row(&mut self, row: &Stop<K>) {
        self.anchor = None;
        if let Some(on) = self.is_on(row) {
            self.set_mark(row, !on);
        }
    }

    /// The box of a group or of the whole list: marks its rows, or unmarks them when all were. A
    /// row by hand is never ticked here, but it is unticked with the others: a box that shows
    /// nothing marked must not hide one that still is.
    pub fn toggle_rows(&mut self, rows: &[Stop<K>]) {
        let all_on = rows
            .iter()
            .filter(|row| !row.by_hand())
            .filter_map(|row| self.is_on(row))
            .all(|on| on);
        if all_on {
            self.anchor = None;
            for row in rows {
                self.set_mark(row, false);
            }
        } else {
            self.mark_all(rows);
        }
    }

    pub fn mark_all(&mut self, rows: &[Stop<K>]) {
        self.anchor = None;
        for row in rows.iter().filter(|row| !row.by_hand()) {
            self.set_mark(row, true);
        }
    }

    /// What the page acts on: the ticked rows of `rows`, the whole list, also where the filter or a
    /// shut head hides one. A mark whose row is gone counts for nothing.
    pub fn ticked<'a>(&self, rows: &'a [Stop<K>]) -> impl Iterator<Item = &'a K> + use<'a, '_, K> {
        let on = rows.iter().filter(|row| self.is_on(row) == Some(true));
        on.map(|row| &row.key)
    }

    /// The box of the head of `rows`: a row without a box says nothing.
    pub fn check(&self, rows: &[Stop<K>]) -> Check {
        let is_on = |row| self.is_on(row);
        match (
            rows.iter().filter_map(is_on).any(|on| on),
            rows.iter().filter_map(is_on).all(|on| on),
        ) {
            (false, _) => Check::Off,
            (true, true) => Check::On,
            (true, false) => Check::Mixed,
        }
    }

    /// Drops the marks of rows that are gone for good, not only filtered or folded away.
    pub fn retain(&mut self, keep: impl Fn(&K) -> bool) {
        self.marks.retain(|key, _| keep(key));
    }

    pub fn is_open(&self, head: &K, starts_open: bool) -> bool {
        starts_open != self.flipped.contains(head)
    }

    /// Opens a shut head or shuts an open one; the cursor goes to it.
    pub fn flip(&mut self, head: K) {
        if !self.flipped.remove(&head) {
            self.flipped.insert(head.clone());
        }
        self.move_to(head);
    }

    /// Opens or shuts `head` and leaves the cursor where it is (`flip` moves it onto the head).
    pub fn set_open(&mut self, head: K, starts_open: bool, open: bool) {
        if starts_open == open {
            self.flipped.remove(&head);
        } else {
            self.flipped.insert(head);
        }
    }

    /// Left (`open` is false) shuts the open head, else goes to the head above; Right opens the
    /// shut head.
    pub fn fold(&mut self, open: bool, stops: &[Stop<K>]) {
        let here = self.index(stops);
        let Some(stop) = stops.get(here) else {
            return;
        };
        if stop.kind == (StopKind::Head { open: !open }) {
            self.flip(stop.key.clone());
        } else if !open {
            let mut above = stops.iter().take(here).rev();
            if let Some(head) = above.find(|head| !head.is_row() && head.level < stop.level) {
                self.move_to(head.key.clone());
            }
        }
    }
}

fn place_of<K: PartialEq>(key: &K, stops: &[Stop<K>]) -> Option<usize> {
    stops.iter().position(|stop| stop.key == *key)
}

#[cfg(test)]
mod tests {
    use super::*;

    type List = ListModel<&'static str>;

    /// Two groups; the second starts with its rows marked and holds a shut line of small rows.
    fn stops(list: &List) -> Vec<Stop<&'static str>> {
        let mut out = vec![Stop::head("clean", 0, list.is_open(&"clean", true))];
        if list.is_open(&"clean", true) {
            out.extend(["a", "b", "c"].map(|key| Stop::row(key, 1, Some(false))));
            out.push(Stop::row("no box", 1, None));
        }
        out.push(Stop::head("old", 0, list.is_open(&"old", true)));
        if list.is_open(&"old", true) {
            out.push(Stop::row("safe", 1, Some(true)));
            out.push(Stop::head("small", 1, list.is_open(&"small", false)));
            if list.is_open(&"small", false) {
                out.push(Stop::row("tiny", 2, Some(true)));
            }
        }
        out
    }

    fn rows(keys: &[&'static str]) -> Vec<Stop<&'static str>> {
        keys.iter()
            .map(|key| Stop::row(*key, 0, Some(false)))
            .collect()
    }

    fn at(list: &List, stops: &[Stop<&'static str>]) -> &'static str {
        list.cursor(stops).unwrap().key
    }

    fn marked(list: &List) -> Vec<&'static str> {
        let on = list.marks.iter().filter(|(_, mark)| mark.on);
        on.map(|(key, _)| *key).collect()
    }

    fn ticked(list: &List, rows: &[Stop<&'static str>]) -> Vec<&'static str> {
        list.ticked(rows).copied().collect()
    }

    #[test]
    fn the_first_cursor_is_the_first_row_and_not_its_head() {
        let list = List::default();
        assert_eq!(at(&list, &stops(&list)), "a");
        assert_eq!(at(&list, &[Stop::head("only", 0, false)]), "only");
    }

    #[test]
    fn the_key_of_the_cursor_is_known_once_it_was_moved() {
        let mut list = List::default();
        assert_eq!(list.key(), None);
        list.move_by(1, &rows(&["a", "b"]));
        assert_eq!(list.key(), Some(&"b"));
    }

    #[test]
    fn a_head_set_open_or_shut_is_so_however_it_starts_and_keeps_the_cursor() {
        for starts_open in [false, true] {
            let mut list = List::default();
            list.move_to("b");
            for open in [false, true, true, false] {
                list.set_open("head", starts_open, open);
                assert_eq!(list.is_open(&"head", starts_open), open);
            }
            assert_eq!(list.key(), Some(&"b"));
            list.set_open("head", starts_open, starts_open);
            assert_eq!(list.flipped.len(), 0);
        }
    }

    #[test]
    fn the_cursor_follows_its_row_when_the_list_changes_around_it() {
        let mut list = List::default();
        list.move_to("b");
        let changed = rows(&["new", "a", "b"]);
        list.settle(&changed);
        assert_eq!(at(&list, &changed), "b");
    }

    #[test]
    fn a_cursor_whose_row_is_gone_stays_at_its_place_and_not_at_the_top() {
        let mut list = List::default();
        list.move_to("c");
        list.settle(&rows(&["a", "b", "c", "d"]));
        list.settle(&rows(&["a", "b", "d"]));
        assert_eq!(at(&list, &rows(&["a", "b", "d"])), "d");
        list.settle(&rows(&["a", "b"]));
        assert_eq!(at(&list, &rows(&["a", "b"])), "b");
    }

    #[test]
    fn a_list_that_is_empty_for_a_moment_keeps_its_cursor() {
        let mut list = List::default();
        let before = rows(&["a", "b", "c"]);
        list.move_to("c");
        list.settle(&before);
        list.settle(&[]);
        list.move_by(-1, &[]);
        list.extend_by(-1, &[]);
        list.settle(&before);
        assert_eq!(at(&list, &before), "c");
        assert!(list.cursor(&[]).is_none());
    }

    #[test]
    fn moving_holds_at_the_ends() {
        let mut list = List::default();
        let stops = rows(&["a", "b", "c"]);
        list.move_by(isize::MAX, &stops);
        list.move_by(1, &stops);
        assert_eq!(at(&list, &stops), "c");
        list.move_by(isize::MIN, &stops);
        list.move_by(-1, &stops);
        assert_eq!(at(&list, &stops), "a");
    }

    #[test]
    fn a_mark_is_what_the_user_said_against_how_the_row_starts() {
        let mut list = List::default();
        let safe = Stop::row("safe", 1, Some(true));
        list.toggle_row(&safe);
        assert_eq!(list.is_on(&safe), Some(false));
        assert_eq!(
            list.is_on(&Stop::row("safe", 1, Some(false))),
            Some(false),
            "unmarked also in a group that starts unmarked"
        );
        list.toggle_row(&safe);
        assert_eq!(
            list,
            List::default(),
            "nothing is left of a mark taken back"
        );
    }

    #[test]
    fn shift_marks_from_where_the_run_began_and_takes_back_what_it_left() {
        let mut list = List::default();
        let stops = stops(&list);
        list.move_to("b");
        list.extend_by(1, &stops);
        assert_eq!(marked(&list), ["b", "c"]);
        list.extend_by(-1, &stops);
        assert_eq!(marked(&list), ["b"]);
        list.extend_by(-1, &stops);
        assert_eq!(marked(&list), ["a", "b"]);
    }

    #[test]
    fn a_new_run_of_shift_begins_where_the_cursor_was_moved_to() {
        let mut list = List::default();
        let stops = rows(&["a", "b", "c", "d"]);
        list.extend_by(1, &stops);
        list.move_by(1, &stops);
        list.extend_by(1, &stops);
        assert_eq!(marked(&list), ["a", "b", "c", "d"]);
        list.extend_by(-1, &stops);
        assert_eq!(marked(&list), ["a", "b", "c"]);
    }

    #[test]
    fn shift_with_a_filter_on_marks_only_the_rows_it_shows() {
        let mut list = List::default();
        let shown = rows(&["a", "c", "e"]);
        list.extend_by(2, &shown);
        assert_eq!(marked(&list), ["a", "c", "e"]);
    }

    #[test]
    fn a_run_marks_no_row_that_was_hidden_while_it_passed() {
        let mut list = List::default();
        list.extend_by(1, &rows(&["a1", "a2"]));
        let unfiltered = rows(&["a1", "b", "a2", "c"]);
        list.settle(&unfiltered);
        list.extend_by(1, &unfiltered);
        assert_eq!(marked(&list), ["a1", "a2", "c"]);
    }

    #[test]
    fn a_run_in_a_list_that_was_sorted_anew_marks_only_where_the_cursor_goes() {
        let mut list = List::default();
        list.extend_by(1, &rows(&["a", "b", "c", "d", "e"]));
        let sorted = rows(&["c", "b", "d", "e", "a"]);
        list.settle(&sorted);
        list.extend_by(-1, &sorted);
        assert_eq!(marked(&list), ["a", "b", "c"]);
    }

    #[test]
    fn a_row_marked_with_others_is_unmarked_when_it_has_to_be_ticked_by_hand() {
        let mut list = List::default();
        list.mark_all(&rows(&["a", "b"]));
        let read_again = [Stop::row("a", 0, Some(false)), Stop::row_by_hand("b", 0)];
        assert_eq!(ticked(&list, &read_again), ["a"]);
        list.toggle_row(&read_again[1]);
        assert_eq!(ticked(&list, &read_again), ["a", "b"]);
    }

    #[test]
    fn a_row_that_loses_its_box_loses_its_mark() {
        let mut list = List::default();
        list.mark_all(&rows(&["a", "b"]));
        let read_again = [Stop::row("a", 0, Some(false)), Stop::row("b", 0, None)];
        assert_eq!(ticked(&list, &read_again), ["a"]);
    }

    #[test]
    fn the_ticked_rows_start_with_the_marked_ones_and_leave_out_what_is_gone() {
        let mut list = List::default();
        list.mark_all(&rows(&["a", "gone"]));
        let now = [
            Stop::row("a", 0, Some(false)),
            Stop::row("safe", 0, Some(true)),
        ];
        assert_eq!(ticked(&list, &now), ["a", "safe"]);
    }

    #[test]
    fn a_row_without_a_box_is_never_marked() {
        let mut list = List::default();
        let no_box = Stop::row("no box", 1, None);
        list.toggle_row(&no_box);
        list.mark_all(std::slice::from_ref(&no_box));
        list.extend_by(1, &[no_box, Stop::head("head", 0, true)]);
        assert_eq!(marked(&list), [""; 0]);
    }

    #[test]
    fn mark_all_a_run_and_the_box_of_a_group_pass_a_row_by_hand() {
        type Way = fn(&mut List, &[Stop<&'static str>]);
        let stops = [
            Stop::row("a", 0, Some(false)),
            Stop::row_by_hand("kept", 0),
            Stop::row("b", 0, Some(false)),
        ];
        let ways: [Way; 3] = [
            |list, shown| list.mark_all(shown),
            |list, shown| list.extend_by(2, shown),
            |list, shown| list.toggle_rows(shown),
        ];
        for way in ways {
            let mut list = List::default();
            way(&mut list, &stops);
            assert_eq!(marked(&list), ["a", "b"]);
        }
    }

    #[test]
    fn only_its_own_toggle_ticks_a_row_by_hand_and_a_run_leaves_it_ticked() {
        let stops = [Stop::row("a", 0, Some(false)), Stop::row_by_hand("kept", 0)];
        let mut list = List::default();
        list.toggle_row(&stops[1]);
        list.extend_by(1, &stops);
        list.extend_by(-1, &stops);
        assert_eq!(marked(&list), ["a", "kept"]);
    }

    #[test]
    fn unmarking_a_group_also_unticks_its_rows_by_hand() {
        let stops = [Stop::row("a", 0, Some(false)), Stop::row_by_hand("kept", 0)];
        let mut list = List::default();
        list.toggle_row(&stops[1]);
        list.toggle_rows(&stops);
        assert_eq!(marked(&list), ["a", "kept"]);
        list.toggle_rows(&stops);
        assert_eq!(marked(&list), [""; 0]);
    }

    #[test]
    fn a_group_marks_the_rest_first_and_unmarks_once_all_are_on() {
        let mut list = List::default();
        let group = rows(&["a", "b"]);
        list.toggle_row(&group[0]);
        list.toggle_rows(&group);
        assert_eq!(marked(&list), ["a", "b"]);
        list.toggle_rows(&group);
        assert_eq!(marked(&list), [""; 0]);
    }

    #[test]
    fn marks_outlive_a_hidden_row_and_go_with_one_that_is_gone_for_good() {
        let mut list = List::default();
        list.mark_all(&rows(&["a", "b"]));
        list.settle(&rows(&["a"]));
        assert_eq!(marked(&list), ["a", "b"]);
        list.retain(|key| *key == "a");
        assert_eq!(marked(&list), ["a"]);
    }

    #[test]
    fn left_shuts_an_open_head_and_else_goes_to_the_head_above() {
        let mut list = List::default();
        list.flip("small");
        list.move_to("tiny");
        let mut seen = Vec::new();
        for _ in 0..5 {
            list.fold(false, &stops(&list));
            seen.push((at(&list, &stops(&list)), stops(&list).len()));
        }
        assert_eq!(
            seen,
            [
                ("small", 9),
                ("small", 8),
                ("old", 8),
                ("old", 6),
                ("old", 6)
            ]
        );
    }

    #[test]
    fn right_opens_a_shut_head_and_does_nothing_else() {
        let mut list = List::default();
        list.move_to("small");
        list.fold(true, &stops(&list));
        assert!(list.is_open(&"small", false));
        list.fold(true, &stops(&list));
        assert_eq!(at(&list, &stops(&list)), "small");
        assert!(list.is_open(&"small", false));
    }

    #[test]
    fn the_cursor_stays_on_the_head_it_opened_though_it_was_never_moved() {
        let mut list = List::default();
        list.fold(true, &[Stop::head("head", 0, false)]);
        let open = [
            Stop::head("head", 0, true),
            Stop::row("row", 1, Some(false)),
        ];
        assert_eq!(at(&list, &open), "head");
    }

    #[test]
    fn the_box_of_a_head_shows_all_some_or_none_of_its_rows() {
        let mut list = List::default();
        let mut group = rows(&["a", "b"]);
        group.push(Stop::row("no box", 1, None));
        assert_eq!(list.check(&group), Check::Off);
        assert_eq!(list.check(&[]), Check::Off);
        list.toggle_row(&group[0]);
        assert_eq!(list.check(&group), Check::Mixed);
        list.toggle_row(&group[1]);
        assert_eq!(list.check(&group), Check::On);
    }
}

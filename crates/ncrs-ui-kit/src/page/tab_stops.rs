//! The areas of a page and the bars between them: which one has the keys, and what the keys do to
//! a bar.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};

use crate::page::keys::{PageKey, Step};
use crate::splitter::{key_message, Axis, PaneSide, SplitMessage};

/// One stop of Tab, in the order of the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabStop<A, S> {
    Area(A),
    Bar(S, Axis, PaneSide),
}

#[derive(Debug, Clone, Copy, PartialEq)]
#[must_use = "a key no bar took is the area's"]
pub enum BarKey<S> {
    /// No bar has the keys: the key is the area's.
    NotMine,
    Done,
    Split(SplitMessage<S>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabStops<A, S> {
    area: A,
    /// Set until the next key even when the bar has left the page, so [`Self::bar`] decides.
    bar: Option<S>,
}

impl<A: Copy + PartialEq, S: Copy + PartialEq> TabStops<A, S> {
    pub const fn new(area: A) -> Self {
        Self { area, bar: None }
    }

    /// The bar with the keys and the way it moves. A bar that left the page has none.
    pub fn bar(&self, stops: &[TabStop<A, S>]) -> Option<(S, Axis, PaneSide)> {
        stops.iter().find_map(|stop| match *stop {
            TabStop::Bar(id, axis, side) if self.bar == Some(id) => Some((id, axis, side)),
            TabStop::Bar(..) | TabStop::Area(_) => None,
        })
    }

    pub fn has_keys(&self, area: A, stops: &[TabStop<A, S>]) -> bool {
        self.area(stops) == area && self.bar(stops).is_none()
    }

    /// The area that has the keys, or gets them back from the bar. One that left the page gives
    /// them to the first.
    pub fn area(&self, stops: &[TabStop<A, S>]) -> A {
        let mut areas = stops.iter().filter_map(|stop| match *stop {
            TabStop::Area(area) => Some(area),
            TabStop::Bar(..) => None,
        });
        let first = areas.clone().next().unwrap_or(self.area);
        areas.find(|area| *area == self.area).unwrap_or(first)
    }

    pub fn go_to(&mut self, area: A) {
        self.area = area;
        self.bar = None;
    }

    /// Gives the keys of a bar back to the area.
    pub fn leave_bar(&mut self) {
        self.bar = None;
    }

    fn next(&mut self, back: bool, stops: &[TabStop<A, S>]) {
        let is_here = |stop: &TabStop<A, S>| match *stop {
            TabStop::Area(area) => self.has_keys(area, stops),
            TabStop::Bar(id, ..) => self.bar == Some(id),
        };
        let count = stops.len().max(1);
        let at = stops.iter().position(is_here).unwrap_or(0);
        match stops.get((at + if back { count - 1 } else { 1 }) % count) {
            Some(TabStop::Area(area)) => self.go_to(*area),
            Some(TabStop::Bar(id, ..)) => self.bar = Some(*id),
            None => {}
        }
    }

    /// Has to see a key before the list does. While a bar has the keys no key acts on the cursor,
    /// which the user is not looking at.
    pub fn key(&mut self, key: PageKey, stops: &[TabStop<A, S>]) -> BarKey<S> {
        let bar = self.bar(stops);
        self.bar = bar.map(|(id, ..)| id);
        self.area = self.area(stops);
        if let PageKey::NextStop { back } = key {
            self.next(back, stops);
            return BarKey::Done;
        }
        let Some((id, axis, side)) = bar else {
            return BarKey::NotMine;
        };
        let (named, coarse) = match key {
            PageKey::Side {
                right: true,
                coarse,
            } => (Named::ArrowRight, coarse),
            PageKey::Side {
                right: false,
                coarse,
            } => (Named::ArrowLeft, coarse),
            PageKey::Move(Step::Up) => (Named::ArrowUp, false),
            PageKey::Move(Step::Down) => (Named::ArrowDown, false),
            PageKey::Extend(Step::Up) => (Named::ArrowUp, true),
            PageKey::Extend(Step::Down) => (Named::ArrowDown, true),
            PageKey::Move(Step::First) => (Named::Home, false),
            PageKey::Escape => {
                self.bar = None;
                return BarKey::Done;
            }
            PageKey::Find => {
                self.bar = None;
                return BarKey::NotMine;
            }
            _ => return BarKey::Done,
        };
        let held = if coarse {
            Modifiers::SHIFT
        } else {
            Modifiers::empty()
        };
        key_message(id, axis, side, &Key::Named(named), held).map_or(BarKey::Done, BarKey::Split)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::splitter::{Direction, Step as BarStep};

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Area {
        List,
        Pane,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Bar {
        Upright,
        Lying,
    }

    const STOPS: [TabStop<Area, Bar>; 4] = [
        TabStop::Area(Area::List),
        TabStop::Bar(Bar::Upright, Axis::Columns, PaneSide::End),
        TabStop::Area(Area::Pane),
        TabStop::Bar(Bar::Lying, Axis::Rows, PaneSide::Start),
    ];
    const TAB: PageKey = PageKey::NextStop { back: false };
    const BACK: PageKey = PageKey::NextStop { back: true };

    fn on_the_upright_bar() -> TabStops<Area, Bar> {
        let mut focus = TabStops::new(Area::List);
        assert_eq!(focus.key(TAB, &STOPS), BarKey::Done);
        focus
    }

    /// What has the keys, in words.
    fn holder(focus: &TabStops<Area, Bar>) -> String {
        let areas = [Area::List, Area::Pane];
        let area = areas.into_iter().find(|area| focus.has_keys(*area, &STOPS));
        match (area, focus.bar(&STOPS)) {
            (Some(held), None) => format!("{held:?}"),
            (None, Some((bar, ..))) => format!("{bar:?}"),
            both => panic!("one of them has the keys, not {both:?}"),
        }
    }

    #[test]
    fn tab_walks_areas_and_bars_round_and_shift_tab_walks_back() {
        let mut focus = TabStops::new(Area::List);
        let mut walk = |key| {
            [key; 4].map(|press| {
                assert_eq!(focus.key(press, &STOPS), BarKey::Done);
                holder(&focus)
            })
        };
        assert_eq!(walk(TAB), ["Upright", "Pane", "Lying", "List"]);
        assert_eq!(walk(BACK), ["Lying", "Pane", "Upright", "List"]);
    }

    #[test]
    fn a_key_is_the_areas_while_no_bar_has_the_keys() {
        let mut focus = TabStops::new(Area::List);
        for key in [PageKey::Enter, PageKey::Escape, PageKey::Move(Step::Down)] {
            assert_eq!(focus.key(key, &STOPS), BarKey::NotMine);
        }
    }

    #[test]
    fn the_arrows_move_the_bar_and_shift_takes_the_big_step() {
        let mut focus = on_the_upright_bar();
        let right = |coarse| PageKey::Side {
            right: true,
            coarse,
        };
        let moved =
            |step| BarKey::Split(SplitMessage::Nudge(Bar::Upright, step, Direction::Narrower));
        assert_eq!(focus.key(right(false), &STOPS), moved(BarStep::Fine));
        assert_eq!(focus.key(right(true), &STOPS), moved(BarStep::Coarse));

        let mut lying = TabStops::new(Area::List);
        assert_eq!(lying.key(BACK, &STOPS), BarKey::Done);
        let lying_moved =
            |step| BarKey::Split(SplitMessage::Nudge(Bar::Lying, step, Direction::Wider));
        assert_eq!(
            lying.key(PageKey::Move(Step::Down), &STOPS),
            lying_moved(BarStep::Fine)
        );
        assert_eq!(
            lying.key(PageKey::Extend(Step::Down), &STOPS),
            lying_moved(BarStep::Coarse)
        );
    }

    #[test]
    fn home_resets_the_bar() {
        assert_eq!(
            on_the_upright_bar().key(PageKey::Move(Step::First), &STOPS),
            BarKey::Split(SplitMessage::Reset(Bar::Upright))
        );
    }

    #[test]
    fn escape_gives_the_keys_back_to_the_area() {
        let mut focus = on_the_upright_bar();
        assert_eq!(focus.key(PageKey::Escape, &STOPS), BarKey::Done);
        assert_eq!(holder(&focus), "List");
        assert_eq!(focus.key(PageKey::Escape, &STOPS), BarKey::NotMine);
    }

    #[test]
    fn a_bar_swallows_every_other_key() {
        let mut focus = on_the_upright_bar();
        for key in [
            PageKey::Enter,
            PageKey::Space,
            PageKey::MarkAll,
            PageKey::Menu,
            PageKey::Move(Step::Down),
            PageKey::Move(Step::PageDown),
            PageKey::Extend(Step::Last),
        ] {
            assert_eq!(focus.key(key, &STOPS), BarKey::Done, "{key:?}");
            assert_eq!(holder(&focus), "Upright");
        }
    }

    #[test]
    fn searching_leaves_the_bar() {
        let mut focus = on_the_upright_bar();
        assert_eq!(focus.key(PageKey::Find, &STOPS), BarKey::NotMine);
        assert_eq!(focus.bar(&STOPS), None);
    }

    #[test]
    fn a_bar_that_left_the_page_loses_the_keys() {
        let mut focus = on_the_upright_bar();
        let without_bars = [TabStop::Area(Area::List)];
        assert!(focus.has_keys(Area::List, &without_bars));
        assert_eq!(focus.key(PageKey::Enter, &without_bars), BarKey::NotMine);
        assert_eq!(holder(&focus), "List", "not even when it comes back");
    }

    #[test]
    fn an_area_that_left_the_page_gives_the_keys_to_the_first() {
        let without_pane = [STOPS[0], STOPS[1]];
        let mut focus = TabStops::new(Area::Pane);
        assert!(focus.has_keys(Area::List, &without_pane));
        assert_eq!(focus.area(&without_pane), Area::List);
        assert_eq!(focus.key(TAB, &without_pane), BarKey::Done);
        assert_eq!(holder(&focus), "Upright", "one press, one stop");
        focus.leave_bar();
        assert_eq!(holder(&focus), "List", "not even when it comes back");
    }

    #[test]
    fn going_to_an_area_takes_the_keys_from_the_bar() {
        let mut focus = on_the_upright_bar();
        focus.go_to(Area::Pane);
        assert_eq!(holder(&focus), "Pane");
        let mut left = on_the_upright_bar();
        left.leave_bar();
        assert_eq!(holder(&left), "List");
    }
}

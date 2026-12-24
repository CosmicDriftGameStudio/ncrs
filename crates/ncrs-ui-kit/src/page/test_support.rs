//! A page under test: keys go in as the app sends them, and its background work is answered where
//! it stands.

use std::collections::VecDeque;

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::Size;

/// The window the app is used in, for every picture of a page.
pub const WINDOW: Size = Size::new(1740.0, 1130.0);

/// A page and how the app talks to it. `A` is what the page asks for, its jobs among it.
#[derive(Debug)]
pub struct Rig<State, Ctx, M, A> {
    pub state: State,
    pub ctx: Ctx,
    /// The key function of the page, as the app calls it.
    pub key: fn(&State, &Ctx, &Key, Modifiers) -> Option<M>,
    pub update: fn(&mut State, M, &Ctx) -> Vec<A>,
    /// The answers of a job, progress first; `None` for what the app has to do.
    pub answers: fn(&A) -> Option<Vec<M>>,
}

impl<State, Ctx, M, A> Rig<State, Ctx, M, A> {
    /// Sends `message` and then what its jobs answer, until none is left. What it returns is for
    /// the app.
    pub fn send(&mut self, message: M) -> Vec<A> {
        let mut for_the_app = Vec::new();
        let mut waiting = VecDeque::from([message]);
        while let Some(next) = waiting.pop_front() {
            for asked in (self.update)(&mut self.state, next, &self.ctx) {
                match (self.answers)(&asked) {
                    Some(answers) => waiting.extend(answers),
                    None => for_the_app.push(asked),
                }
            }
        }
        for_the_app
    }

    /// Presses the keys of `chords`, such as `"down shift+down cmd+a esc"`, one after the other.
    /// A key without a name here and a key the page has no use for fail the test.
    #[track_caller]
    pub fn press(&mut self, chords: &str) -> Vec<A> {
        let mut for_the_app = Vec::new();
        for chord in chords.split_whitespace() {
            let named = parsed(chord);
            assert!(named.is_some(), "there is no key {chord}");
            let message =
                named.and_then(|(key, held)| (self.key)(&self.state, &self.ctx, &key, held));
            assert!(message.is_some(), "the page has no use for {chord}");
            for_the_app.extend(message.into_iter().flat_map(|sent| self.send(sent)));
        }
        for_the_app
    }
}

pub(in crate::page) fn parsed(chord: &str) -> Option<(Key, Modifiers)> {
    let mut parts = chord.rsplit('+');
    let name = parts.next()?;
    let mut held = Modifiers::empty();
    for modifier in parts {
        held |= match modifier {
            "shift" => Modifiers::SHIFT,
            "cmd" => Modifiers::COMMAND,
            "alt" => Modifiers::ALT,
            _ => return None,
        };
    }
    let named = match name {
        "up" => Named::ArrowUp,
        "down" => Named::ArrowDown,
        "left" => Named::ArrowLeft,
        "right" => Named::ArrowRight,
        "pageup" => Named::PageUp,
        "pagedown" => Named::PageDown,
        "home" => Named::Home,
        "end" => Named::End,
        "tab" => Named::Tab,
        "space" => Named::Space,
        "enter" => Named::Enter,
        "esc" => Named::Escape,
        "menu" => Named::ContextMenu,
        "delete" => Named::Delete,
        "backspace" => Named::Backspace,
        "f2" => Named::F2,
        "f3" => Named::F3,
        "f4" => Named::F4,
        "f5" => Named::F5,
        "f6" => Named::F6,
        "f7" => Named::F7,
        "f8" => Named::F8,
        "f10" => Named::F10,
        letter if letter.chars().count() == 1 => {
            return Some((Key::Character(letter.into()), held))
        }
        _ => return None,
    };
    Some((Key::Named(named), held))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::keys::{page_key, KeyMode};
    use crate::page::list_model::Stop;
    use crate::page::list_page::{Asked, ListPage, MenuItem, PageMessage, FILTER_ID};
    use crate::page::tab_stops::{BarKey, TabStop, TabStops};
    use crate::page::view::filter_field;
    use crate::palette::Palette;
    use crate::splitter::{Axis, PaneSide};
    use ncrs_i18n::Msg;

    type Row = &'static str;

    #[derive(Debug, Clone, PartialEq)]
    enum Message {
        Page(PageMessage<Row>),
        Refresh,
        Emptied,
        Read(Vec<Row>),
        Delete(Row),
    }

    #[derive(Debug, Clone, PartialEq)]
    enum Action {
        Read,
        Opened(Row),
        BarMoved,
        Closed,
    }

    #[derive(Debug, Clone, Copy, PartialEq)]
    struct List;

    const STOPS: [TabStop<List, u8>; 2] = [
        TabStop::Area(List),
        TabStop::Bar(1, Axis::Columns, PaneSide::End),
    ];

    #[derive(Debug)]
    struct Screen {
        page: ListPage<Row, Message>,
        focus: TabStops<List, u8>,
        rows: Vec<Row>,
        layer_open: bool,
    }

    impl Screen {
        fn stops(&self) -> Vec<Stop<Row>> {
            let shown = |row: &&Row| row.contains(self.page.filter());
            let rows = self.rows.iter().filter(shown);
            rows.map(|row| Stop::row(*row, 0, Some(false))).collect()
        }

        fn at(&self) -> Row {
            self.page.list().cursor(&self.stops()).unwrap().key
        }
    }

    fn update(screen: &mut Screen, message: Message, _ctx: &()) -> Vec<Action> {
        let actions = changed(screen, message);
        let stops = screen.stops();
        screen.page.settle(&stops);
        actions
    }

    fn changed(screen: &mut Screen, message: Message) -> Vec<Action> {
        match message {
            Message::Page(page) => listed(screen, page),
            Message::Refresh => vec![Action::Read],
            Message::Emptied => {
                screen.rows.clear();
                Vec::new()
            }
            Message::Read(rows) => {
                screen.rows = rows;
                Vec::new()
            }
            Message::Delete(row) => {
                screen.rows.retain(|kept| *kept != row);
                Vec::new()
            }
        }
    }

    fn listed(screen: &mut Screen, message: PageMessage<Row>) -> Vec<Action> {
        if message.goes_to_the_list() || message.goes_to_the_filter() {
            screen.focus.go_to(List);
        }
        if let (PageMessage::Key(key), KeyMode::List) = (&message, screen.page.mode()) {
            match screen.focus.key(*key, &STOPS) {
                BarKey::NotMine => {}
                BarKey::Done => return Vec::new(),
                BarKey::Split(_) => return vec![Action::BarMoved],
            }
        }
        let stops = screen.stops();
        match screen.page.update(message, &stops).1 {
            Asked::Nothing | Asked::MarkGroup(_) => Vec::new(),
            Asked::Open(row) => vec![Action::Opened(row)],
            Asked::MenuFor(row) => {
                drop(screen.page.show_menu(vec![vec![MenuItem {
                    label: Msg::ReposRemove.into(),
                    key: String::new(),
                    message: Some(Message::Delete(row)),
                    is_danger: true,
                }]]));
                Vec::new()
            }
            Asked::Send(own) => changed(screen, own),
            Asked::Escape => {
                let closed_a_layer = std::mem::take(&mut screen.layer_open);
                if screen.page.leaves(closed_a_layer) {
                    vec![Action::Closed]
                } else {
                    Vec::new()
                }
            }
        }
    }

    const ROWS: [Row; 9] = ["r1", "r2", "r3", "r4", "r5", "r6", "r7", "r8", "r9"];

    fn rig(layer_open: bool) -> Rig<Screen, (), Message, Action> {
        let mut rig = Rig {
            state: Screen {
                page: ListPage::new("list", 24.0),
                focus: TabStops::new(List),
                rows: ROWS.to_vec(),
                layer_open,
            },
            ctx: (),
            key: |screen, _ctx, key, held| {
                let menu = *key == Key::Named(Named::ContextMenu);
                let own = || (*key == Key::Named(Named::F5)).then_some(Message::Refresh);
                let page = |found| Message::Page(PageMessage::Key(found));
                page_key(screen.page.mode(), key, held, menu, own, page)
            },
            update,
            answers: |action| {
                let read = *action == Action::Read;
                read.then(|| vec![Message::Emptied, Message::Read(ROWS.to_vec())])
            },
        };
        let six_rows = Size::new(1.0, 24.0 * 6.0);
        rig.send(Message::Page(PageMessage::Sized(six_rows)));
        rig
    }

    #[test]
    fn a_whole_screen_moves_by_the_shared_keys() {
        let mut rig = rig(false);
        rig.press("down");
        assert_eq!(rig.state.at(), "r2");
        rig.press("end home pagedown");
        assert_eq!(rig.state.at(), "r6");
        assert_eq!(rig.press("enter"), [Action::Opened("r6")]);
    }

    #[test]
    fn the_cursor_keeps_its_place_through_a_delete_and_a_reload_that_empties_the_list() {
        let mut rig = rig(false);
        rig.press("pagedown menu enter");
        assert_eq!(rig.state.at(), "r7");
        assert_eq!(rig.press("f5"), [], "the job is answered, not returned");
        assert_eq!((rig.state.at(), rig.state.rows.len()), ("r7", 9));
    }

    #[test]
    fn one_press_of_escape_is_one_step_out() {
        for (layer_open, steps) in [(false, 3), (true, 4)] {
            let mut rig = rig(layer_open);
            rig.send(Message::Page(PageMessage::Typed("r".to_owned())));
            for step in 1..steps {
                assert_eq!(rig.press("esc"), [], "step {step}");
            }
            assert_eq!(rig.press("esc"), [Action::Closed]);
        }
    }

    #[test]
    fn a_click_into_the_filter_is_as_good_as_its_key() {
        let after = |open: fn(&mut Rig<Screen, (), Message, Action>)| {
            let mut rig = rig(false);
            rig.press("tab");
            open(&mut rig);
            let mut seen = vec![(rig.state.page.mode(), rig.state.at())];
            for keys in ["down", "esc", "down"] {
                assert_eq!(rig.press(keys), []);
                seen.push((rig.state.page.mode(), rig.state.at()));
            }
            seen
        };
        let by_click = after(|rig| {
            let field = filter_field("", "", Message::Page, &Palette::default());
            let mut screen = iced_test::simulator(field);
            screen.click(iced::widget::Id::new(FILTER_ID)).unwrap();
            let sent: Vec<_> = screen.into_messages().collect();
            assert_eq!(sent, [Message::Page(PageMessage::FilterPressed)]);
            for message in sent {
                rig.send(message);
            }
        });
        assert_eq!(by_click[0].0, KeyMode::Field);
        assert_eq!(
            by_click,
            after(|rig| {
                rig.press("tab cmd+f");
            })
        );
    }

    #[test]
    fn a_bar_takes_the_arrows_until_tab_or_a_click_gives_them_back() {
        let mut rig = rig(false);
        assert_eq!(rig.press("tab right down"), [Action::BarMoved]);
        assert_eq!(rig.state.at(), "r1");
        rig.press("shift+tab down");
        assert_eq!(rig.state.at(), "r2");
        rig.press("tab");
        rig.send(Message::Page(PageMessage::Pressed("r5")));
        rig.press("down");
        assert_eq!(rig.state.at(), "r6");
    }

    #[test]
    fn shift_with_a_filter_on_marks_only_the_rows_it_shows() {
        let mut rig = rig(false);
        rig.state.rows = vec!["a1", "b", "a2", "c", "a3"];
        rig.send(Message::Page(PageMessage::Typed("a".to_owned())));
        rig.press("enter shift+down shift+down esc");
        let stops = rig.state.stops();
        let ticked: Vec<_> = rig.state.page.list().ticked(&stops).copied().collect();
        assert_eq!((ticked, stops.len()), (vec!["a1", "a2", "a3"], 5));
    }

    #[test]
    #[should_panic(expected = "the page has no use for cmd+down")]
    fn a_key_the_page_has_no_use_for_fails_with_its_name() {
        rig(false).press("down cmd+down");
    }

    #[test]
    #[should_panic(expected = "there is no key pgdown")]
    fn an_unknown_key_name_fails() {
        rig(false).press("pgdown");
    }

    #[test]
    #[should_panic(expected = "there is no key strg+a")]
    fn an_unknown_modifier_fails() {
        rig(false).press("strg+a");
    }
}

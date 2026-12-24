//! A page with a list: the list, its filter and the menu of its rows, from every key and press to
//! what the page itself has to decide.

use iced::widget::operation;
use iced::{Rectangle, Size, Task};
use ncrs_i18n::Msg;

use crate::focus::release_focus;
use crate::page::keys::{KeyMode, PageKey, Step};
use crate::page::list_model::{ListModel, Stop, StopKind};
use crate::row_scroll::{row_in_page, row_into_view, FOCUSED_ROW_ID};

/// The id of the filter field of a page.
pub const FILTER_ID: &str = "page-filter";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuLabel {
    Fixed(Msg),
    /// Words with a name or a number in them.
    Worded(String),
}

impl From<Msg> for MenuLabel {
    fn from(label: Msg) -> Self {
        Self::Fixed(label)
    }
}

impl From<String> for MenuLabel {
    fn from(label: String) -> Self {
        Self::Worded(label)
    }
}

/// An entry of a row menu. Its message names the row, which may have moved until it is picked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuItem<M> {
    pub label: MenuLabel,
    /// The key shown at the right end.
    pub key: String,
    /// `None` draws the entry as disabled; the keys and the pointer pass it by.
    pub message: Option<M>,
    pub is_danger: bool,
}

/// The menu of the cursor row, as it was when it opened.
#[derive(Debug, Clone, PartialEq)]
pub struct RowMenu<M> {
    groups: Vec<Vec<MenuItem<M>>>,
    cursor: usize,
    row: Option<Rectangle>,
}

impl<M> RowMenu<M> {
    pub fn groups(&self) -> &[Vec<MenuItem<M>>] {
        &self.groups
    }

    /// The place of the entry with the keys, counted through all groups.
    pub const fn cursor(&self) -> usize {
        self.cursor
    }

    /// Where its row is on the page; `None` until it is measured, so the menu is not drawn at a
    /// place it leaves again.
    pub const fn row(&self) -> Option<Rectangle> {
        self.row
    }

    fn message(&self, at: usize) -> Option<&M> {
        self.groups.iter().flatten().nth(at)?.message.as_ref()
    }

    /// To the next entry that can be picked, round the end.
    fn walk(&mut self, step: Step) {
        let count = self.groups.iter().flatten().count();
        let from = match step {
            Step::Up | Step::Down => self.cursor,
            Step::First | Step::PageUp => count.saturating_sub(1),
            Step::Last | Step::PageDown => 0,
        };
        let forwards = matches!(step, Step::Down | Step::First | Step::PageUp);
        let next = (1..=count)
            .map(|by| (from + if forwards { by } else { count - by }) % count)
            .find(|at| self.message(*at).is_some());
        self.cursor = next.unwrap_or(self.cursor);
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum PageMessage<K> {
    Key(PageKey),
    /// A click on a row or a head.
    Pressed(K),
    /// A double click.
    Opened(K),
    /// The box of a row or a head.
    Ticked(K),
    /// The box of the whole list.
    AllTicked,
    /// The arrow of a head.
    Folded(K),
    /// A right click on a row or a head.
    MenuAt(K),
    MenuHovered(usize),
    MenuPressed(usize),
    /// A click beside the menu.
    MenuClosed,
    MenuMeasured(Option<Rectangle>),
    /// A click into the filter field, which gives it the keys on its own.
    FilterPressed,
    /// The new text of the filter.
    Typed(String),
    /// Enter, where the filter field itself took it.
    Submitted,
    /// The room of the list on the screen.
    Sized(Size),
}

impl<K> PageMessage<K> {
    /// The row or head the pointer was on.
    const fn pointed_at(&self) -> Option<&K> {
        match self {
            Self::Pressed(key)
            | Self::Opened(key)
            | Self::Ticked(key)
            | Self::Folded(key)
            | Self::MenuAt(key) => Some(key),
            _ => None,
        }
    }

    /// Whether the message gives the keys to the list, away from the filter and from a bar.
    pub const fn goes_to_the_list(&self) -> bool {
        matches!(
            self,
            Self::Pressed(_)
                | Self::Opened(_)
                | Self::Ticked(_)
                | Self::AllTicked
                | Self::Folded(_)
                | Self::MenuAt(_)
                | Self::Submitted
        )
    }

    /// Whether the message gives the keys to the filter, away from another area of the page.
    pub const fn goes_to_the_filter(&self) -> bool {
        matches!(self, Self::FilterPressed | Self::Typed(_))
    }
}

/// What is left for the page to decide.
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use = "every case is something the user asked for"]
pub enum Asked<K, M> {
    Nothing,
    /// Enter or a double click on a row.
    Open(K),
    /// Space or the box on a head. The page knows the rows of the group also while it is shut and
    /// gives them to [`ListModel::toggle_rows`].
    MarkGroup(K),
    /// The page fills the menu of this row or head with [`ListPage::show_menu`]; a page whose heads
    /// have no menu answers nothing.
    MenuFor(K),
    /// The message of a picked menu entry, for the page's own update.
    Send(M),
    /// Escape with menu and filter field shut: the page closes its own layer, if one is open, and
    /// gives that to [`ListPage::leaves`].
    Escape,
}

type Outcome<K, M> = (Task<PageMessage<K>>, Asked<K, M>);

#[derive(Debug)]
pub struct ListPage<K, M> {
    list: ListModel<K>,
    filter: String,
    filter_focused: bool,
    menu: Option<RowMenu<M>>,
    list_id: &'static str,
    row_height: f32,
    list_height: f32,
}

impl<K: Ord + Clone + Send + 'static, M: Clone> ListPage<K, M> {
    /// `list_id` is the scrollable around the list.
    pub fn new(list_id: &'static str, row_height: f32) -> Self {
        Self {
            list: ListModel::default(),
            filter: String::new(),
            filter_focused: false,
            menu: None,
            list_id,
            row_height,
            list_height: 0.0,
        }
    }

    pub(in crate::page) const fn list_id(&self) -> &'static str {
        self.list_id
    }

    pub const fn list(&self) -> &ListModel<K> {
        &self.list
    }

    pub const fn list_mut(&mut self) -> &mut ListModel<K> {
        &mut self.list
    }

    pub fn filter(&self) -> &str {
        &self.filter
    }

    pub const fn menu(&self) -> Option<&RowMenu<M>> {
        self.menu.as_ref()
    }

    /// Another list in the same place (a mailbox, a page of the settings): cursor, marks, folds,
    /// filter and menu are gone. The id of the list, the row height and the measured room stay: the
    /// sensor reports the room only when it changes.
    pub fn start_over(&mut self) {
        self.list = ListModel::default();
        self.filter.clear();
        self.filter_focused = false;
        self.menu = None;
    }

    /// Empties the filter; who has the keys does not change.
    pub fn clear_filter(&mut self) {
        self.filter.clear();
    }

    /// For a list that draws rows of another height for a while; PageUp and PageDown count with it.
    pub const fn set_row_height(&mut self, height: f32) {
        self.row_height = height;
    }

    /// What has the keys here, while the page has no question or form of its own open.
    pub const fn mode(&self) -> KeyMode {
        if self.menu.is_some() {
            KeyMode::Menu
        } else if self.filter_focused {
            KeyMode::Field
        } else {
            KeyMode::List
        }
    }

    /// Has to run after every change of the list, so that the cursor stands on a row that is there.
    /// The menu of a row that is gone goes with it.
    pub fn settle(&mut self, stops: &[Stop<K>]) {
        if self.list.settle(stops) || stops.is_empty() {
            self.menu = None;
        }
    }

    /// Opens the menu of the cursor row; without an entry there is none.
    pub fn show_menu(&mut self, groups: Vec<Vec<MenuItem<M>>>) -> Task<PageMessage<K>> {
        if groups.iter().all(Vec::is_empty) {
            self.menu = None;
            return Task::none();
        }
        let mut menu = RowMenu {
            groups,
            cursor: 0,
            row: None,
        };
        menu.walk(Step::First);
        self.menu = Some(menu);
        let measured = row_in_page(self.list_id, FOCUSED_ROW_ID).map(PageMessage::MenuMeasured);
        self.into_view().chain(measured)
    }

    /// Before a dialog opens over the page: menu and filter give up the keys.
    pub fn shut(&mut self) -> Task<PageMessage<K>> {
        self.menu = None;
        self.filter_focused = false;
        release_focus()
    }

    /// The rest of [`Asked::Escape`], one step for each press: `closed_a_layer` when the page just
    /// closed one of its own, then the text of the filter, then `true` closes the tab.
    #[must_use = "true closes the tab"]
    pub fn leaves(&mut self, closed_a_layer: bool) -> bool {
        !closed_a_layer && std::mem::take(&mut self.filter).is_empty()
    }

    pub fn into_view(&self) -> Task<PageMessage<K>> {
        row_into_view(self.list_id, FOCUSED_ROW_ID)
    }

    /// `stops` is the list as it is shown: filtered and folded.
    pub fn update(&mut self, message: PageMessage<K>, stops: &[Stop<K>]) -> Outcome<K, M> {
        let task = if message.goes_to_the_list() {
            self.shut()
        } else {
            Task::none()
        };
        let is_gone = |key: &K| !stops.iter().any(|stop| stop.key == *key);
        if message.pointed_at().is_some_and(is_gone) {
            return (task, Asked::Nothing);
        }
        let asked = match message {
            PageMessage::Key(key) if self.menu.is_some() => self.menu_key(key),
            PageMessage::Key(key) => return self.list_key(key, stops),
            PageMessage::Pressed(key) => {
                self.list.move_to(key);
                Asked::Nothing
            }
            PageMessage::Opened(key) => {
                self.list.move_to(key);
                self.row_acted_on(stops).map_or(Asked::Nothing, Asked::Open)
            }
            PageMessage::Ticked(key) => {
                self.list.move_to(key);
                self.mark(stops)
            }
            PageMessage::AllTicked => {
                self.list.toggle_rows(stops);
                Asked::Nothing
            }
            PageMessage::Folded(head) => {
                self.list.flip(head);
                Asked::Nothing
            }
            PageMessage::MenuAt(key) => {
                self.list.move_to(key);
                self.menu_asked(stops)
            }
            PageMessage::MenuHovered(at) => {
                if let Some(menu) = &mut self.menu {
                    if menu.message(at).is_some() {
                        menu.cursor = at;
                    }
                }
                Asked::Nothing
            }
            PageMessage::MenuPressed(at) => self.pick(at),
            PageMessage::MenuClosed => {
                self.menu = None;
                Asked::Nothing
            }
            PageMessage::MenuMeasured(row) => {
                if let Some(menu) = &mut self.menu {
                    // A row that is not on the page still gets its menu, at the top.
                    menu.row = Some(row.unwrap_or_default());
                }
                Asked::Nothing
            }
            PageMessage::FilterPressed => {
                self.menu = None;
                self.filter_focused = true;
                Asked::Nothing
            }
            PageMessage::Typed(text) => {
                self.filter = text;
                self.filter_focused = true;
                Asked::Nothing
            }
            PageMessage::Submitted => Asked::Nothing,
            PageMessage::Sized(size) => {
                self.list_height = size.height;
                Asked::Nothing
            }
        };
        (task, asked)
    }

    fn menu_key(&mut self, key: PageKey) -> Asked<K, M> {
        let Some(menu) = &mut self.menu else {
            return Asked::Nothing;
        };
        match key {
            PageKey::Move(step) => menu.walk(step),
            PageKey::Enter | PageKey::Space => {
                let at = menu.cursor;
                return self.pick(at);
            }
            PageKey::Escape | PageKey::Menu => self.menu = None,
            PageKey::Extend(_)
            | PageKey::Side { .. }
            | PageKey::MarkAll
            | PageKey::Find
            | PageKey::NextStop { .. } => {}
        }
        Asked::Nothing
    }

    fn pick(&mut self, at: usize) -> Asked<K, M> {
        let picked = self.menu.take().and_then(|menu| menu.message(at).cloned());
        picked.map_or(Asked::Nothing, Asked::Send)
    }

    fn list_key(&mut self, key: PageKey, stops: &[Stop<K>]) -> Outcome<K, M> {
        let asked = match key {
            PageKey::Move(step) => {
                self.list.move_by(self.rows_of(step), stops);
                return (self.into_view(), Asked::Nothing);
            }
            PageKey::Extend(step) => {
                self.list.extend_by(self.rows_of(step), stops);
                return (self.into_view(), Asked::Nothing);
            }
            PageKey::Side { right, .. } => {
                self.list.fold(right, stops);
                return (self.into_view(), Asked::Nothing);
            }
            PageKey::Find => {
                self.filter_focused = true;
                return (operation::focus(FILTER_ID), Asked::Nothing);
            }
            PageKey::Enter | PageKey::Escape if self.filter_focused => {
                self.filter_focused = false;
                return (release_focus(), Asked::Nothing);
            }
            PageKey::Enter => match self.stop_acted_on(stops) {
                Some(stop) if stop.is_row() => Asked::Open(stop.key),
                Some(head) => {
                    self.list.flip(head.key);
                    Asked::Nothing
                }
                None => Asked::Nothing,
            },
            PageKey::Menu => self.menu_asked(stops),
            PageKey::Space => {
                let asked = self.mark(stops);
                return (self.into_view(), asked);
            }
            PageKey::MarkAll => {
                self.list.mark_all(stops);
                Asked::Nothing
            }
            PageKey::Escape => Asked::Escape,
            PageKey::NextStop { .. } => Asked::Nothing,
        };
        (Task::none(), asked)
    }

    /// The row a key acts on. A cursor that was never moved follows the first row; from here on it
    /// keeps this one, so that rows still coming in cannot slide under the next key.
    fn stop_acted_on(&mut self, stops: &[Stop<K>]) -> Option<Stop<K>> {
        let stop = self.list.cursor(stops).cloned()?;
        self.list.move_to(stop.key.clone());
        Some(stop)
    }

    fn row_acted_on(&mut self, stops: &[Stop<K>]) -> Option<K> {
        let stop = self.stop_acted_on(stops)?;
        stop.is_row().then_some(stop.key)
    }

    fn menu_asked(&mut self, stops: &[Stop<K>]) -> Asked<K, M> {
        self.stop_acted_on(stops)
            .map_or(Asked::Nothing, |stop| Asked::MenuFor(stop.key))
    }

    fn mark(&mut self, stops: &[Stop<K>]) -> Asked<K, M> {
        match self.stop_acted_on(stops) {
            Some(stop) if matches!(stop.kind, StopKind::Head { .. }) => Asked::MarkGroup(stop.key),
            Some(row) => {
                self.list.toggle_row(&row);
                Asked::Nothing
            }
            None => Asked::Nothing,
        }
    }

    fn rows_of(&self, step: Step) -> isize {
        // One row of the old page stays in view.
        let page = (self.list_height / self.row_height).floor().max(2.0) as isize - 1;
        step.rows(page)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::keys::page_key;
    use crate::page::test_support::parsed;

    const ROW_HEIGHT: f32 = 20.0;
    /// Four and a half rows are in view.
    const LIST_HEIGHT: f32 = 90.0;

    type Page = ListPage<&'static str, u8>;
    type Stops = Vec<Stop<&'static str>>;
    type Heard = Asked<&'static str, u8>;

    fn page() -> Page {
        let mut page = ListPage::new("list", ROW_HEIGHT);
        send(
            &mut page,
            PageMessage::Sized(Size::new(1.0, LIST_HEIGHT)),
            &[],
        );
        page
    }

    fn rows() -> Stops {
        ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"]
            .map(|key| Stop::row(key, 0, Some(false)))
            .to_vec()
    }

    fn group() -> Stops {
        vec![
            Stop::head("head", 0, true),
            Stop::row("row", 1, Some(false)),
            Stop::row("no box", 1, None),
        ]
    }

    fn send_asks(
        page: &mut Page,
        message: PageMessage<&'static str>,
        stops: &[Stop<&'static str>],
    ) -> Heard {
        page.update(message, stops).1
    }

    fn send(page: &mut Page, message: PageMessage<&'static str>, stops: &[Stop<&'static str>]) {
        drop(send_asks(page, message, stops));
    }

    /// Presses the keys the way the app does and says what the last one asked.
    fn press_asks(page: &mut Page, chords: &str, stops: &[Stop<&'static str>]) -> Heard {
        let mut asked = Asked::Nothing;
        for chord in chords.split_whitespace() {
            let (key, held) = parsed(chord).unwrap();
            let message = page_key(
                page.mode(),
                &key,
                held,
                chord == "menu",
                || None,
                PageMessage::Key,
            );
            asked = send_asks(page, message.expect(chord), stops);
        }
        asked
    }

    fn press(page: &mut Page, chords: &str, stops: &[Stop<&'static str>]) {
        drop(press_asks(page, chords, stops));
    }

    fn at(page: &Page, stops: &[Stop<&'static str>]) -> &'static str {
        page.list().cursor(stops).unwrap().key
    }

    fn ticked(page: &Page, stops: &[Stop<&'static str>]) -> Vec<&'static str> {
        page.list().ticked(stops).copied().collect()
    }

    fn item(message: Option<u8>) -> MenuItem<u8> {
        MenuItem {
            label: Msg::ReposOpen.into(),
            key: String::new(),
            message,
            is_danger: false,
        }
    }

    fn open_menu(page: &mut Page, entries: &[&[Option<u8>]]) {
        let groups = entries
            .iter()
            .map(|group| group.iter().copied().map(item).collect());
        drop(page.show_menu(groups.collect()));
    }

    const MENU: &[&[Option<u8>]] = &[&[None, Some(1)], &[None, Some(3), Some(4)], &[None]];

    #[test]
    fn a_page_step_is_the_rows_in_view_less_one() {
        let (mut page, stops) = (page(), rows());
        press(&mut page, "pagedown", &stops);
        assert_eq!(at(&page, &stops), "3");
        press(&mut page, "pagedown pageup", &stops);
        assert_eq!(at(&page, &stops), "3");
    }

    #[test]
    fn a_page_step_is_at_least_one_row() {
        let stops = rows();
        let mut low = page();
        send(
            &mut low,
            PageMessage::Sized(Size::new(1.0, ROW_HEIGHT)),
            &stops,
        );
        let mut never_measured: Page = ListPage::new("list", ROW_HEIGHT);
        for page in [&mut low, &mut never_measured] {
            press(page, "pagedown", &stops);
            assert_eq!(at(page, &stops), "1");
        }
    }

    #[test]
    fn home_and_end_go_to_the_ends_and_the_arrows_hold_there() {
        let (mut page, stops) = (page(), rows());
        press(&mut page, "end down", &stops);
        assert_eq!(at(&page, &stops), "9");
        press(&mut page, "home up", &stops);
        assert_eq!(at(&page, &stops), "0");
    }

    #[test]
    fn a_move_or_a_mark_scrolls_the_cursor_into_view() {
        let (mut page, stops) = (page(), rows());
        for key in [
            PageKey::Move(Step::Down),
            PageKey::Extend(Step::Down),
            PageKey::Side {
                right: false,
                coarse: false,
            },
            PageKey::Space,
        ] {
            let (task, asked) = page.update(PageMessage::Key(key), &stops);
            assert_eq!((task.units(), asked), (1, Asked::Nothing), "{key:?}");
        }
    }

    #[test]
    fn the_arrows_move_the_list_while_the_filter_has_the_keys() {
        let (mut page, stops) = (page(), rows());
        send(&mut page, PageMessage::Typed("x".to_owned()), &stops);
        press(&mut page, "down pagedown up", &stops);
        assert_eq!((at(&page, &stops), page.mode()), ("3", KeyMode::Field));
    }

    #[test]
    fn enter_in_the_filter_goes_to_the_list_and_opens_nothing() {
        let (mut page, stops) = (page(), rows());
        assert_eq!(press_asks(&mut page, "/ enter", &stops), Asked::Nothing);
        assert_eq!(page.mode(), KeyMode::List);
        assert_eq!(press_asks(&mut page, "enter", &stops), Asked::Open("0"));
    }

    #[test]
    fn escape_shuts_the_menu_then_leaves_the_field_then_asks_the_page() {
        let (mut page, stops) = (page(), rows());
        send(&mut page, PageMessage::Typed("x".to_owned()), &stops);
        open_menu(&mut page, MENU);
        for left in [KeyMode::Field, KeyMode::List] {
            assert_eq!(press_asks(&mut page, "esc", &stops), Asked::Nothing);
            assert_eq!((page.mode(), page.filter()), (left, "x"));
        }
        assert_eq!(press_asks(&mut page, "esc", &stops), Asked::Escape);
    }

    #[test]
    fn the_page_leaves_after_its_own_layer_and_the_filter_text() {
        let mut page = page();
        send(&mut page, PageMessage::Typed("x".to_owned()), &[]);
        assert!(!page.leaves(true));
        assert_eq!(page.filter(), "x", "one press, one step");
        assert!(!page.leaves(false));
        assert_eq!(page.filter(), "");
        assert!(page.leaves(false));
    }

    #[test]
    fn a_press_on_the_list_takes_the_keys_from_the_filter() {
        let stops = group();
        let presses = [
            PageMessage::Pressed("row"),
            PageMessage::Opened("row"),
            PageMessage::Ticked("row"),
            PageMessage::AllTicked,
            PageMessage::Folded("head"),
            PageMessage::MenuAt("row"),
            PageMessage::Submitted,
        ];
        for message in presses {
            let mut page = page();
            press(&mut page, "/", &stops);
            let (task, _) = page.update(message.clone(), &stops);
            assert_eq!(
                (page.mode(), task.units()),
                (KeyMode::List, 1),
                "{message:?}"
            );
        }
    }

    #[test]
    fn nothing_else_takes_the_keys_from_the_filter() {
        let stops = rows();
        let others = [
            PageMessage::MenuHovered(0),
            PageMessage::MenuPressed(0),
            PageMessage::MenuClosed,
            PageMessage::MenuMeasured(None),
            PageMessage::Typed("x".to_owned()),
            PageMessage::Sized(Size::new(1.0, LIST_HEIGHT)),
        ];
        for message in others {
            let mut page = page();
            press(&mut page, "/", &stops);
            let (task, _) = page.update(message.clone(), &stops);
            assert_eq!(
                (page.mode(), task.units()),
                (KeyMode::Field, 0),
                "{message:?}"
            );
        }
    }

    #[test]
    fn a_dialog_over_the_page_finds_menu_and_filter_shut() {
        let mut page = page();
        press(&mut page, "/", &[]);
        open_menu(&mut page, MENU);
        assert_eq!(page.shut().units(), 1, "the field gives up the keyboard");
        assert_eq!(page.mode(), KeyMode::List);
    }

    #[test]
    fn a_press_on_a_row_that_is_gone_does_nothing_to_another() {
        let stops = rows();
        for press in [
            PageMessage::Pressed("gone"),
            PageMessage::Opened("gone"),
            PageMessage::Ticked("gone"),
            PageMessage::Folded("gone"),
            PageMessage::MenuAt("gone"),
        ] {
            let mut page = page();
            send(&mut page, PageMessage::Pressed("4"), &stops);
            let asked = send_asks(&mut page, press.clone(), &stops);
            assert_eq!(
                (asked, at(&page, &stops), ticked(&page, &stops)),
                (Asked::Nothing, "4", vec![]),
                "{press:?}"
            );
        }
    }

    #[test]
    fn a_double_click_on_a_head_asks_for_nothing_and_a_right_click_for_its_menu() {
        for (press, asked) in [
            (PageMessage::Opened("head"), Asked::Nothing),
            (PageMessage::MenuAt("head"), Asked::MenuFor("head")),
        ] {
            assert_eq!(send_asks(&mut page(), press, &group()), asked);
        }
    }

    #[test]
    fn a_page_that_starts_over_keeps_only_its_measured_room() {
        let (mut page, stops) = (page(), group());
        press(&mut page, "space home left", &stops);
        send(&mut page, PageMessage::Typed("x".to_owned()), &stops);
        open_menu(&mut page, MENU);
        page.start_over();
        assert_eq!(page.list(), &ListModel::default());
        assert_eq!((page.filter(), page.mode()), ("", KeyMode::List));
        press(&mut page, "pagedown", &rows());
        assert_eq!(at(&page, &rows()), "3");
    }

    #[test]
    fn a_cleared_filter_keeps_the_keys_where_they_are() {
        let mut page = page();
        send(&mut page, PageMessage::Typed("x".to_owned()), &[]);
        page.clear_filter();
        assert_eq!((page.filter(), page.mode()), ("", KeyMode::Field));
    }

    #[test]
    fn a_page_step_counts_with_the_height_of_the_rows() {
        let (mut page, stops) = (page(), rows());
        page.set_row_height(ROW_HEIGHT * 2.0);
        press(&mut page, "pagedown", &stops);
        assert_eq!(at(&page, &stops), "1");
    }

    #[test]
    fn the_menu_of_a_row_that_is_gone_goes_with_it() {
        let (mut page, mut stops) = (page(), rows());
        press(&mut page, "down menu", &stops);
        open_menu(&mut page, MENU);
        stops.remove(0);
        page.settle(&stops);
        assert_eq!(page.mode(), KeyMode::Menu, "its row only moved");
        stops.remove(0);
        page.settle(&stops);
        assert_eq!(page.mode(), KeyMode::List);
        open_menu(&mut page, MENU);
        page.settle(&[]);
        assert_eq!(page.mode(), KeyMode::List, "an empty list has no menu");
    }

    #[test]
    fn a_press_on_another_row_shuts_the_menu() {
        let (mut page, stops) = (page(), rows());
        open_menu(&mut page, MENU);
        send(&mut page, PageMessage::Pressed("4"), &stops);
        assert!(page.menu().is_none());
    }

    #[test]
    fn enter_or_a_double_click_opens_a_row_and_enter_folds_a_head() {
        let (mut page, stops) = (page(), group());
        assert_eq!(press_asks(&mut page, "enter", &stops), Asked::Open("row"));
        assert_eq!(
            send_asks(&mut page, PageMessage::Opened("no box"), &stops),
            Asked::Open("no box")
        );
        assert_eq!(press_asks(&mut page, "home enter", &stops), Asked::Nothing);
        assert!(!page.list().is_open(&"head", true));
    }

    #[test]
    fn space_or_the_box_marks_a_row_and_asks_the_page_for_a_group() {
        let (mut page, stops) = (page(), group());
        assert_eq!(press_asks(&mut page, "space", &stops), Asked::Nothing);
        assert_eq!(ticked(&page, &stops), ["row"]);
        send(&mut page, PageMessage::Ticked("row"), &stops);
        assert_eq!(ticked(&page, &stops), [""; 0]);
        assert_eq!(
            press_asks(&mut page, "up space", &stops),
            Asked::MarkGroup("head")
        );
        assert_eq!(
            send_asks(&mut page, PageMessage::Ticked("head"), &stops),
            Asked::MarkGroup("head")
        );
    }

    #[test]
    fn cmd_a_only_marks_and_the_box_of_the_list_also_unmarks() {
        let (mut page, stops) = (page(), group());
        press(&mut page, "cmd+a cmd+a", &stops);
        assert_eq!(ticked(&page, &stops), ["row"]);
        send(&mut page, PageMessage::AllTicked, &stops);
        assert_eq!(ticked(&page, &stops), [""; 0]);
    }

    #[test]
    fn a_row_by_hand_is_ticked_by_space_and_by_a_click_and_by_nothing_else() {
        let stops = [
            Stop::row("a", 0, Some(false)),
            Stop::row_by_hand("kept", 0),
            Stop::row("b", 0, Some(false)),
        ];
        for chords in ["cmd+a", "shift+down shift+down", "shift+end"] {
            let mut page = page();
            press(&mut page, chords, &stops);
            assert_eq!(ticked(&page, &stops), ["a", "b"], "{chords}");
        }
        let mut all = page();
        send(&mut all, PageMessage::AllTicked, &stops);
        assert_eq!(ticked(&all, &stops), ["a", "b"]);

        let mut by_space = page();
        press(&mut by_space, "down space", &stops);
        let mut by_click = page();
        send(&mut by_click, PageMessage::Ticked("kept"), &stops);
        for page in [by_space, by_click] {
            assert_eq!(ticked(&page, &stops), ["kept"]);
        }
    }

    #[test]
    fn a_row_that_was_acted_on_keeps_the_cursor_when_others_come_in_above() {
        let (mut page, stops) = (page(), rows());
        press(&mut page, "space", &stops);
        let mut more = stops;
        more.insert(0, Stop::row("new", 0, Some(false)));
        page.settle(&more);
        assert_eq!(at(&page, &more), "0");
    }

    #[test]
    fn the_menu_is_asked_for_a_row_and_for_a_head() {
        let (mut page, stops) = (page(), group());
        assert_eq!(press_asks(&mut page, "menu", &stops), Asked::MenuFor("row"));
        assert_eq!(
            press_asks(&mut page, "up menu", &stops),
            Asked::MenuFor("head")
        );
        open_menu(&mut page, &[]);
        assert!(page.menu().is_none(), "a head without entries has no menu");
        assert_eq!(
            send_asks(&mut page, PageMessage::MenuAt("no box"), &stops),
            Asked::MenuFor("no box")
        );
        assert_eq!(at(&page, &stops), "no box");
    }

    #[test]
    fn the_menu_starts_on_the_first_entry_that_can_be_picked() {
        for pick in ["enter", "space"] {
            let mut page = page();
            open_menu(&mut page, MENU);
            assert_eq!(press_asks(&mut page, pick, &rows()), Asked::Send(1));
            assert_eq!(page.mode(), KeyMode::List);
        }
    }

    #[test]
    fn the_menu_passes_by_disabled_entries_and_goes_round_the_end() {
        let walks = [
            ("down", 3),
            ("down down", 4),
            ("down down down", 1),
            ("up", 4),
            ("end", 4),
            ("end home", 1),
        ];
        for (walk, picked) in walks {
            let mut page = page();
            open_menu(&mut page, MENU);
            press(&mut page, walk, &rows());
            assert_eq!(
                press_asks(&mut page, "enter", &rows()),
                Asked::Send(picked),
                "{walk}"
            );
        }
    }

    #[test]
    fn the_pointer_picks_an_entry_and_leaves_the_cursor_off_a_disabled_one() {
        let mut page = page();
        open_menu(&mut page, MENU);
        send(&mut page, PageMessage::MenuHovered(3), &[]);
        send(&mut page, PageMessage::MenuHovered(2), &[]);
        assert_eq!(page.menu().unwrap().cursor(), 3);
        assert_eq!(
            send_asks(&mut page, PageMessage::MenuPressed(4), &[]),
            Asked::Send(4)
        );
        assert!(page.menu().is_none());
    }

    #[test]
    fn escape_the_menu_key_and_a_click_beside_it_shut_the_menu_and_move_nothing() {
        let stops = rows();
        for shut in [PageKey::Escape, PageKey::Menu] {
            let mut page = page();
            open_menu(&mut page, MENU);
            press(&mut page, "down", &stops);
            assert_eq!(
                send_asks(&mut page, PageMessage::Key(shut), &stops),
                Asked::Nothing
            );
            assert_eq!((page.mode(), at(&page, &stops)), (KeyMode::List, "0"));
        }
        let mut page = page();
        open_menu(&mut page, MENU);
        send(&mut page, PageMessage::MenuClosed, &stops);
        assert_eq!(page.mode(), KeyMode::List);
    }

    #[test]
    fn a_menu_without_entries_does_not_open_and_one_without_a_choice_picks_nothing() {
        let mut page = page();
        open_menu(&mut page, &[&[]]);
        assert_eq!(page.mode(), KeyMode::List);
        open_menu(&mut page, &[&[None, None]]);
        assert_eq!(press_asks(&mut page, "down enter", &rows()), Asked::Nothing);
    }

    #[test]
    fn the_menu_waits_until_its_row_is_measured() {
        let mut page = page();
        open_menu(&mut page, MENU);
        assert_eq!(page.menu().unwrap().row(), None);
        send(&mut page, PageMessage::MenuMeasured(None), &[]);
        assert_eq!(page.menu().unwrap().row(), Some(Rectangle::default()));
    }
}

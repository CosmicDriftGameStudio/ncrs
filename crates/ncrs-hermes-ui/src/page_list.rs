//! The list of the open page: its rows together with what the keyboard does on each of them.
//!
//! Rows and lines are built in one go, so the cursor stands on a line, never on a number that
//! means another row after the next read.

use std::ops::{Deref, DerefMut};
use std::path::PathBuf;
use std::rc::Rc;

use iced::Element;
use ncrs_config::file_list_tags::TagGroup;
use ncrs_config::palette::Palette;
use ncrs_index::{BatchId, RuleId, SavedQueryId, TargetId};
use ncrs_ui_kit::kit::Tone;
use ncrs_ui_kit::page::keys::PageKey;
use ncrs_ui_kit::page::list_model::{Stop, StopKind};
use ncrs_ui_kit::page::list_page::{ListPage, MenuItem, MenuLabel, PageMessage};
use ncrs_ui_kit::row_scroll::SETTINGS_SCROLL_ID;
use ncrs_ui_kit::setting_rows::{
    sections_with_menu, Group, RowButton, RowFocus, RowKey, SettingRow,
};

use crate::message::{ActivityMessage, Message};
use crate::read_errors::ReadErrorGroup;

/// The list of the open page with its cursor, folds, marks, filter and menu. One for all pages:
/// the frame reports its room only once.
#[derive(Debug)]
pub struct PageList(ListPage<Line, Message>);

impl Default for PageList {
    fn default() -> Self {
        Self(ListPage::new(SETTINGS_SCROLL_ID, ROW))
    }
}

impl Deref for PageList {
    type Target = ListPage<Line, Message>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for PageList {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// The rows are 25 to 45 px high; the highest one, so that a page step never skips a row.
const ROW: f32 = 45.0;

pub const ENTER_KEY: &str = "\u{21b5}";

/// What a stop of the keyboard on one of the pages stands for.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Line {
    RuleQuestion,
    /// What waits in the plan.
    Plan,
    /// Hermes' questions about single files.
    Files,
    /// A mailbox with trouble, by its place in the list of troubles.
    Mailbox(usize),
    ReadErrors,
    /// The head of a day, by its day number.
    Day(i64),
    Run(BatchId),
    /// The line of the runs older than the ones listed.
    Older,
    /// A rule in the view of the rules that file mail.
    Stage(RuleId),

    ErrorSummary,
    ErrorGroup(ReadErrorGroup),
    ErrorFile(PathBuf),

    TagSwitch,
    TagGroup(TagGroup),
    Tag(TagGroup, String),
    MoreTags(TagGroup),
    /// The box of a tag that rules use.
    TagInUse(String),

    Report(SavedQueryId),
    NewReport,

    ClearTagFilter,
    MailButtons,
    SourcesHead,
    Source(PathBuf),
    MailSource {
        account: String,
        folder: String,
    },
    TargetsHead,
    Target(TargetId),
    Rule(RuleId),
    FiledRun(BatchId),
    AllRuns,
}

/// A stop and what the keys do on it.
#[derive(Debug, Clone)]
pub struct BoardLine {
    pub stop: Stop<Line>,
    pub enter: Option<Message>,
    /// The button Enter presses, among those of the row that can be pressed.
    pub button: usize,
    pub space: Option<Message>,
    pub menu: Vec<Vec<MenuItem<Message>>>,
}

impl BoardLine {
    const fn of(stop: Stop<Line>) -> Self {
        Self {
            stop,
            enter: None,
            button: 0,
            space: None,
            menu: Vec::new(),
        }
    }

    pub const fn head(line: Line, level: u8, open: bool) -> Self {
        Self::of(Stop::head(line, level, open))
    }

    pub const fn row(line: Line, level: u8) -> Self {
        Self::of(Stop::row(line, level, None))
    }

    /// A row with a box that starts empty.
    pub const fn markable(line: Line, level: u8) -> Self {
        Self::of(Stop::row(line, level, Some(false)))
    }

    /// A row at the outer level whose Enter presses its first button that can be pressed. Several
    /// buttons are the menu.
    pub fn of_buttons(line: Line, buttons: &[RowButton<Message>]) -> Self {
        let menu = if buttons.len() > 1 {
            menu_of(buttons)
        } else {
            Vec::new()
        };
        Self::row(line, 0)
            .enter(buttons.iter().find_map(|button| button.message.clone()))
            .menu(menu)
    }

    pub fn enter(self, enter: Option<Message>) -> Self {
        Self { enter, ..self }
    }

    pub fn button(self, button: usize) -> Self {
        Self { button, ..self }
    }

    pub fn space(self, space: Option<Message>) -> Self {
        Self { space, ..self }
    }

    /// The entry that does what Enter does shows its key: `enter` comes first.
    pub fn menu(self, mut menu: Vec<Vec<MenuItem<Message>>>) -> Self {
        menu.retain(|group| !group.is_empty());
        for item in menu.iter_mut().flatten() {
            if self.enter.is_some() && item.message == self.enter {
                item.key = ENTER_KEY.to_owned();
            }
        }
        Self { menu, ..self }
    }

    pub fn is_open_head(&self) -> bool {
        matches!(self.stop.kind, StopKind::Head { open: true })
    }

    /// The menu still offers this message.
    pub fn offers(&self, message: &Message) -> bool {
        self.menu
            .iter()
            .flatten()
            .any(|item| item.message.as_ref() == Some(message))
    }
}

pub fn entry(
    label: impl Into<MenuLabel>,
    key: impl Into<String>,
    message: Option<Message>,
) -> MenuItem<Message> {
    MenuItem {
        label: label.into(),
        key: key.into(),
        message,
        is_danger: false,
    }
}

pub fn danger_entry(label: impl Into<MenuLabel>, message: Option<Message>) -> MenuItem<Message> {
    MenuItem {
        is_danger: true,
        ..entry(label, "", message)
    }
}

/// The buttons of a row as its menu: what removes something stands last and alone.
pub fn menu_of(buttons: &[RowButton<Message>]) -> Vec<Vec<MenuItem<Message>>> {
    let (danger, plain): (Vec<_>, Vec<_>) = buttons
        .iter()
        .filter(|button| button.check.is_none())
        .partition(|button| matches!(button.tone, Tone::Danger | Tone::DangerOutline));
    vec![
        plain
            .into_iter()
            .map(|button| entry(button.label.clone(), "", button.message.clone()))
            .collect(),
        danger
            .into_iter()
            .map(|button| danger_entry(button.label.clone(), button.message.clone()))
            .collect(),
    ]
}

/// The menu of a row whose last button removes it.
pub fn menu_with_removal(buttons: &[RowButton<Message>]) -> Vec<Vec<MenuItem<Message>>> {
    let Some((removal, others)) = buttons.split_last() else {
        return Vec::new();
    };
    let mut menu = menu_of(others);
    menu.push(vec![danger_entry(
        removal.label.clone(),
        removal.message.clone(),
    )]);
    menu
}

/// One row of a page and, where the keyboard stops on it, its line.
#[derive(Debug)]
pub struct Item<'a> {
    pub row: SettingRow<'a, Message>,
    pub line: Option<BoardLine>,
}

impl<'a> Item<'a> {
    pub const fn plain(row: SettingRow<'a, Message>) -> Self {
        Self { row, line: None }
    }

    pub const fn of(row: SettingRow<'a, Message>, line: BoardLine) -> Self {
        Self {
            row,
            line: Some(line),
        }
    }
}

/// The groups of a page and one line per row the keyboard reaches, in the order of the rows.
#[derive(Debug, Default)]
pub struct Board<'a> {
    pub groups: Vec<Group<'a, Message>>,
    pub lines: Vec<BoardLine>,
}

impl<'a> Board<'a> {
    /// A row with a line is always counted by the kit, also while its buttons are off, and one
    /// without never is.
    pub fn push(&mut self, intro: Option<String>, title: String, items: Vec<Item<'a>>) {
        let mut rows = Vec::with_capacity(items.len());
        for Item { mut row, line } in items {
            row.key = line.as_ref().map(|_| {
                row.key
                    .take()
                    .unwrap_or(RowKey::Press(Message::Activity(ActivityMessage::Pick)))
            });
            rows.push(row);
            self.lines.extend(line);
        }
        self.groups.push(Group { intro, title, rows });
    }

    /// A group whose heading carries buttons: the heading is a stop when one can be pressed.
    pub fn push_headed(&mut self, head: Group<'a, Message>, line: BoardLine, items: Vec<Item<'a>>) {
        let heading = head.rows.into_iter().map(|row| {
            if row.key.is_some() {
                Item::of(row, line.clone())
            } else {
                Item::plain(row)
            }
        });
        self.push(head.intro, head.title, heading.chain(items).collect());
    }

    pub fn stops(&self) -> Vec<Stop<Line>> {
        stops(&self.lines)
    }
}

pub fn stops(lines: &[BoardLine]) -> Vec<Stop<Line>> {
    lines.iter().map(|line| line.stop.clone()).collect()
}

/// What the keyboard and the pointer do in the list of the open page.
#[derive(Debug, Clone, PartialEq)]
pub enum ListMessage {
    Page(PageMessage<Line>),
    /// A control in the row was clicked.
    Control(Line, Box<Message>),
    /// A key while a question is up.
    Question(PageKey),
    /// The marked files, or the one under the cursor, are read again.
    ReadAgain,
    /// The technical message of the file under the cursor goes to the clipboard.
    CopyReason,
    /// Every group of the read errors is open.
    OpenAll,
}

impl ListMessage {
    /// Whether the message brings the keyboard into the list.
    pub const fn takes_the_keys(&self) -> bool {
        match self {
            Self::Page(message) => {
                message.goes_to_the_list() || matches!(message, PageMessage::Typed(_))
            }
            Self::Control(..) => true,
            Self::Question(_) | Self::ReadAgain | Self::CopyReason | Self::OpenAll => false,
        }
    }
}

pub const fn heard(message: PageMessage<Line>) -> Message {
    Message::List(ListMessage::Page(message))
}

/// What the drawn rows send: the kit counts them, the lines are known only here.
#[derive(Debug, Clone)]
enum Drawn {
    Plain(Message),
    Pressed(usize),
    Control(usize, Message),
    Menu(usize),
}

/// The sections of the board. `focus` is the row the cursor stands on.
pub fn draw<'a>(
    board: Board<'a>,
    focus: Option<RowFocus>,
    palette: &Palette,
) -> Vec<Element<'a, Message>> {
    let keyed = board.groups.iter().flat_map(|group| &group.rows);
    debug_assert_eq!(
        keyed.filter(|row| row.key.is_some()).count(),
        board.lines.len(),
        "every row the keyboard reaches has its line"
    );
    let lines: Rc<[Line]> = board.lines.into_iter().map(|line| line.stop.key).collect();
    let sections = sections_with_menu(
        board
            .groups
            .into_iter()
            .map(|group| group.map(Drawn::Plain))
            .collect(),
        |_| true,
        None,
        focus,
        |at, sent| {
            Some(match sent {
                Some(Drawn::Plain(message)) => Drawn::Control(at, message),
                _ => Drawn::Pressed(at),
            })
        },
        |at| Some(Drawn::Menu(at)),
        palette,
    );
    let sent = move |drawn, lines: &[Line]| {
        let nothing = Message::Activity(ActivityMessage::Pick);
        match drawn {
            Drawn::Plain(message) => message,
            Drawn::Control(at, message) => match lines.get(at) {
                Some(line) => Message::List(ListMessage::Control(line.clone(), Box::new(message))),
                None => message,
            },
            Drawn::Pressed(at) => lines
                .get(at)
                .map_or(nothing, |line| heard(PageMessage::Pressed(line.clone()))),
            Drawn::Menu(at) => lines
                .get(at)
                .map_or(nothing, |line| heard(PageMessage::MenuAt(line.clone()))),
        }
    };
    sections
        .into_iter()
        .map(|section| {
            let lines = Rc::clone(&lines);
            section.map(move |drawn| sent(drawn, &lines))
        })
        .collect()
}

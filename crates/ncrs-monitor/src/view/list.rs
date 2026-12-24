//! The program list: heading, switch and filter over a table whose columns
//! follow the width.

use ncrs_ui_kit::format::estimated_width;
use std::path::Path;

use iced::widget::{column, container, mouse_area, row, Space};
use iced::{alignment, Color, Length, Size};

use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::data_table::{
    data_table, data_table_folding, Fold, SortMark, TableCell, TableColumn, TableRow,
};
use ncrs_ui_kit::format::{home_relative, shown_name};
use ncrs_ui_kit::kit;
use ncrs_ui_kit::layout::ROW_HEIGHT;
use ncrs_ui_kit::mini_history;
use ncrs_ui_kit::page::list_page::{PageMessage, FILTER_ID};
use ncrs_ui_kit::page_text::{ellipsis_line, page_heading, page_line, CutAt};
use ncrs_ui_kit::palette::Palette;
use ncrs_ui_kit::theme::{font_size, size, spacing};
use ncrs_ui_kit::tree_list;

use super::Page;
use crate::ctx::ViewCtx;
use crate::keys::FIND_KEY;
use crate::layout::LIST_HEAD_HEIGHT;
use crate::list_data::{Depth, ListData, ListRow};
use crate::message::MonitorMessage;
use crate::page::{ListKind, Looking, RowKey, SortKey, Span};
use crate::program_history::Growth;
use crate::state::{Failure, State};
use crate::units::DASH;
use crate::wording;

/// Below this the names get less room and the head drops its hint.
const NARROW: f32 = 700.0;
const NAME_WIDTH: f32 = 190.0;
/// Wide enough for "Brave Browser" and its number of processes.
const NARROW_NAME_WIDTH: f32 = 156.0;
const FILL_LEAST: f32 = 90.0;
/// Below this the second column shows only cut words.
const NOTE_LEAST: f32 = 126.0;
const TRAIL_WIDTH: f32 = 150.0;
const NARROW_TRAIL_WIDTH: f32 = 66.0;
const TRAIL_BESIDE_GROWTH: f32 = 116.0;
const NARROW_TRAIL_BESIDE_GROWTH: f32 = 50.0;
const GROWTH_WIDTH: f32 = 74.0;
/// The note keeps this much before the history column gets to be wider than its least.
const NOTE_WANTED: f32 = 180.0;
/// A narrower history column has no room to say what it shows, only since when.
const TRAIL_TITLED_FROM: f32 = 100.0;
/// Below this width the filter field leaves the room to what the list leaves out.
const WIDE_FILTER_BESIDE_UNLISTED_FROM: f32 = 1000.0;
/// Below this two unnamed rests take both lines beside the switch, and the
/// counts give way.
const RESTS_BESIDE_COUNTS_FROM: f32 = 1100.0;
/// The same for the longer pair that names the copy.
const COPY_BESIDE_COUNTS_FROM: f32 = 1200.0;
const CPU_WIDTH: f32 = 60.0;
const MEMORY_WIDTH: f32 = 80.0;
const READ_WIDTH: f32 = 76.0;
const WRITE_WIDTH: f32 = 82.0;
const SUM_CPU_WIDTH: f32 = 64.0;
const SUM_MEMORY_WIDTH: f32 = 112.0;
const SUM_WRITE_WIDTH: f32 = 98.0;
const SINCE_WIDTH: f32 = 58.0;
const PID_WIDTH: f32 = 58.0;
const USER_WIDTH: f32 = 62.0;
const CPU_TIME_WIDTH: f32 = 62.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Name,
    Note,
    Trail,
    Growth,
    Cpu,
    Memory,
    Read,
    Written,
    Since,
    Pid,
    Process,
    User,
    CpuTime,
}

impl Field {
    const fn sorts_by(self) -> Option<SortKey> {
        match self {
            Self::Growth => Some(SortKey::Growth),
            Self::Cpu => Some(SortKey::Cpu),
            Self::Memory => Some(SortKey::Memory),
            Self::Read => Some(SortKey::Read),
            Self::Written => Some(SortKey::Written),
            Self::Since => Some(SortKey::Age),
            Self::CpuTime => Some(SortKey::CpuTime),
            Self::Name | Self::Note | Self::Trail | Self::Pid | Self::Process | Self::User => None,
        }
    }

    /// These take what the others leave.
    const fn fills(self) -> bool {
        matches!(self, Self::Note | Self::Process)
    }
}

fn is_flat(looking: &Looking) -> bool {
    looking.kind == ListKind::Processes && looking.at.is_none()
}

/// The columns a width has room for, with their widths.
fn plan(width: f32, looking: &Looking) -> Vec<(Field, f32)> {
    let narrow = width < NARROW;
    let sums = looking.shows_totals();
    let growth = matches!(looking.sort, SortKey::Memory | SortKey::Growth);
    let numbers = [
        (Field::Cpu, if sums { SUM_CPU_WIDTH } else { CPU_WIDTH }),
        (
            Field::Memory,
            if sums { SUM_MEMORY_WIDTH } else { MEMORY_WIDTH },
        ),
        (Field::Read, if sums { MEMORY_WIDTH } else { READ_WIDTH }),
        (
            Field::Written,
            if sums { SUM_WRITE_WIDTH } else { WRITE_WIDTH },
        ),
        (Field::Since, SINCE_WIDTH),
    ];
    let mut columns = if is_flat(looking) {
        vec![
            (Field::Pid, PID_WIDTH),
            (Field::Process, FILL_LEAST),
            (Field::User, USER_WIDTH),
            (Field::CpuTime, CPU_TIME_WIDTH),
        ]
    } else {
        let sign = if looking.is_tree() {
            tree_list::LABEL_LEAD
        } else {
            0.0
        };
        let name = sign
            + if narrow {
                NARROW_NAME_WIDTH
            } else {
                NAME_WIDTH
            };
        let trail = match (growth, narrow) {
            (false, false) => TRAIL_WIDTH,
            (false, true) => NARROW_TRAIL_WIDTH,
            (true, false) => TRAIL_BESIDE_GROWTH,
            (true, true) => NARROW_TRAIL_BESIDE_GROWTH,
        };
        let mut columns = vec![
            (Field::Name, name),
            (Field::Note, FILL_LEAST),
            (Field::Trail, trail),
        ];
        if growth {
            columns.push((Field::Growth, GROWTH_WIDTH));
        }
        columns
    };
    columns.extend(numbers);
    let dropped = [
        Field::Since,
        Field::Read,
        Field::Written,
        Field::Trail,
        Field::User,
        Field::CpuTime,
        Field::Growth,
        Field::Note,
        Field::Pid,
    ];
    for field in dropped {
        if needed_width(&columns) <= width {
            break;
        }
        if field.sorts_by() != Some(looking.sort) {
            columns.retain(|(kept, _)| *kept != field);
        }
    }
    let short = (NOTE_WANTED - note_width(width, &columns)).max(0.0);
    for (field, taken) in &mut columns {
        if *field == Field::Trail {
            *taken = (*taken - short).max(taken.min(NARROW_TRAIL_WIDTH));
        }
    }
    // The rows of the tree differ by the number that stands in it.
    if looking.kind != ListKind::Tree && note_width(width, &columns) < NOTE_LEAST {
        columns.retain(|(kept, _)| *kept != Field::Note);
    }
    columns
}

fn note_width(width: f32, columns: &[(Field, f32)]) -> f32 {
    FILL_LEAST + (width - needed_width(columns)).max(0.0)
}

fn needed_width(columns: &[(Field, f32)]) -> f32 {
    let gaps = columns.len().saturating_sub(1) as f32 * spacing::M;
    2.0 * spacing::L + gaps + columns.iter().map(|(_, width)| width).sum::<f32>()
}

/// Rows that fit under the head and the column header in this height.
pub fn visible_rows(height: f32) -> usize {
    let room = height - LIST_HEAD_HEIGHT - spacing::HEAD_GAP - ROW_HEIGHT;
    (room.max(0.0) / ROW_HEIGHT).floor() as usize
}

pub fn trail_columns(width: f32, looking: &Looking) -> usize {
    plan(width, looking)
        .iter()
        .find(|(field, _)| *field == Field::Trail)
        .map_or(0, |&(_, taken)| mini_history::columns_in(taken))
}

pub fn list_block<'a>(state: &'a State, ctx: ViewCtx<'a>, room: Size) -> Page<'a> {
    let ViewCtx { lang, palette, .. } = ctx;
    let looking = &state.looking;
    let list = &state.list;
    let shown = plan(room.width, looking);
    let name_fills = !shown.iter().any(|(field, _)| field.fills());
    let columns: Vec<TableColumn<MonitorMessage>> = shown
        .iter()
        .map(|&(field, width)| TableColumn {
            title: title(field, looking, width, lang),
            width: if field.fills() || (name_fills && field == Field::Name) {
                Length::Fill
            } else {
                Length::Fixed(width)
            },
            align_right: matches!(
                field,
                Field::Growth
                    | Field::Cpu
                    | Field::Memory
                    | Field::Read
                    | Field::Written
                    | Field::Since
                    | Field::Pid
                    | Field::CpuTime
            ),
            sort: if field.sorts_by() == Some(looking.sort) {
                SortMark::Descending
            } else {
                SortMark::None
            },
            on_press: field.sorts_by().map(MonitorMessage::SortBy),
        })
        .collect();
    let note_room = note_width(room.width, &shown);
    // Without the second column the word for a part of the system stands behind its name.
    let system_room = shown
        .iter()
        .find(|(field, _)| *field == Field::Name)
        .filter(|_| !shown.iter().any(|(field, _)| *field == Field::Note))
        .map(|&(_, taken)| {
            let sign = if looking.is_tree() {
                tree_list::LABEL_LEAD
            } else {
                0.0
            };
            let spare = if name_fills {
                note_room - FILL_LEAST
            } else {
                0.0
            };
            taken - sign + spare
        });
    let visible = visible_rows(room.height);
    let first = state.window.offset(list.rows.len(), visible);
    let filtered = !state.filter_text().trim().is_empty();
    let in_view = list.rows.iter().enumerate().skip(first).take(visible);
    let cursor = (!state.drive_list_has_focus()).then(|| state.cursor_index());
    let row_of = |(index, item): (usize, &ListRow)| TableRow {
        cells: shown
            .iter()
            .map(|&(field, _)| match field {
                Field::Name => name_cell(item, system_room, lang),
                _ => cell(item, field, looking, note_room, list.now, lang, palette),
            })
            .collect(),
        is_cursor: cursor == Some(index),
        // The row for the rest of a group has nothing to select it for.
        on_press: Some(match &item.key {
            RowKey::More(key) => MonitorMessage::ToggleRest(key.clone()),
            key => MonitorMessage::Page(PageMessage::Pressed(key.clone())),
        }),
        on_right_press: Some(MonitorMessage::Page(PageMessage::MenuAt(item.key.clone()))),
    };
    let rows = if looking.is_tree() {
        let folding = in_view
            .map(|(index, item)| {
                let fold = item.open.map(|open| Fold {
                    open,
                    on_press: match &item.key {
                        RowKey::Program(key) if !filtered => {
                            Some(MonitorMessage::ToggleGroup(Some(key.clone())))
                        }
                        RowKey::More(key) => Some(MonitorMessage::ToggleRest(key.clone())),
                        _ => None,
                    },
                });
                (row_of((index, item)), fold)
            })
            .collect();
        data_table_folding(&columns, folding, palette)
    } else {
        data_table(&columns, in_view.map(row_of).collect(), palette)
    };

    let table = mouse_area(rows).on_scroll(MonitorMessage::Scroll);
    let mut block = column![container(head(state, list, ctx, room.width))
        .height(LIST_HEAD_HEIGHT)
        .align_y(alignment::Vertical::Center)]
    .spacing(spacing::HEAD_GAP)
    .width(Length::Fill)
    .push(table);
    if let Some(text) = empty_text(state, lang) {
        block = block.push(page_line(text, font_size::BODY, palette.dim_text));
    }
    block.into()
}

/// Why the list has no rows, as far as the page knows.
fn empty_text(state: &State, lang: Language) -> Option<String> {
    if !state.list.rows.is_empty() {
        return None;
    }
    let filter = state.filter_text().trim();
    if !filter.is_empty() {
        let text = lang.text(Msg::MonitorNoMatch);
        return Some(fill_template(text, &[("{filter}", filter)]));
    }
    if let Some(failure @ Failure::Measure(_)) = &state.failure {
        return Some(super::failure_text(failure, lang));
    }
    let known = if state.looking.at.is_some() {
        Msg::MonitorVerdictNotRecorded
    } else if state.awaiting_since.is_some() {
        Msg::MonitorListReading
    } else {
        return None;
    };
    Some(lang.text(known).to_owned())
}

fn head<'a>(state: &'a State, list: &ListData, ctx: ViewCtx<'a>, width: f32) -> Page<'a> {
    let ViewCtx { lang, palette, .. } = ctx;
    let looking = &state.looking;
    let options =
        ListKind::ALL.map(|kind| (lang.text(kind.title()), MonitorMessage::SetKind(kind)));
    let selected = ListKind::ALL
        .iter()
        .position(|kind| *kind == looking.kind)
        .unwrap_or_default();
    let placeholder = fill_template(
        lang.text(Msg::MonitorFilterPlaceholder),
        &[("{key}", FIND_KEY)],
    );
    let narrow = width < NARROW;
    let filter = container(kit::text_field(
        &placeholder,
        state.filter_text(),
        FILTER_ID,
        Some(|text| MonitorMessage::Page(PageMessage::Typed(text))),
        MonitorMessage::Page(PageMessage::Submitted),
        palette,
    ))
    .width(
        if narrow
            || (list.unlisted.is_some() || list.unlisted_written.is_some())
                && width < WIDE_FILTER_BESIDE_UNLISTED_FROM
        {
            size::FIELD_SHORT
        } else {
            size::FIELD_WIDE
        },
    );
    let hint: Page<'a> = if narrow {
        Space::new().width(Length::Fill).into()
    } else {
        let line = |content, font_size| {
            ellipsis_line(
                content,
                font_size,
                ncrs_ui_kit::APP_FONT,
                palette.dim_text,
                CutAt::End,
            )
        };
        // Both together do not fit on one line beside the switch and the
        // field, and a cut sentence says nothing.
        match hint(looking, list, width, lang) {
            (first, Some(second)) => column![
                line(first, font_size::SMALL),
                line(second, font_size::SMALL)
            ]
            .width(Length::Fill)
            .into(),
            (first, None) => line(first, font_size::BODY),
        }
    };
    row![
        page_heading(lang.text(Msg::MonitorKindPrograms), palette),
        kit::segmented(&options, selected, true, palette),
        hint,
        filter
    ]
    .spacing(spacing::L)
    .align_y(alignment::Vertical::Center)
    .into()
}

/// What stands beside the switch, and what the list leaves out, if anything.
fn hint(
    looking: &Looking,
    list: &ListData,
    width: f32,
    lang: Language,
) -> (String, Option<String>) {
    let msg = if looking.at.is_some() {
        if looking.kind == ListKind::Programs {
            Msg::MonitorListPast
        } else {
            Msg::MonitorListPastProcesses
        }
    } else if looking.shows_totals() {
        if looking.sort == SortKey::Written {
            Msg::MonitorWrittenNote
        } else if looking.span == Span::Day {
            Msg::MonitorListDay
        } else {
            Msg::MonitorListHour
        }
    } else {
        let counts = fill_template(
            lang.text(Msg::MonitorListCounts),
            &[
                ("{processes}", &list.processes.to_string()),
                ("{programs}", &list.programs.to_string()),
            ],
        );
        return unlisted(counts, list, width, lang);
    };
    (lang.text(msg).to_owned(), None)
}

/// The counts with what no program in the list accounts for.
fn unlisted(
    counts: String,
    list: &ListData,
    width: f32,
    lang: Language,
) -> (String, Option<String>) {
    let (reason, why) = if cfg!(target_os = "macos") {
        (Msg::MonitorUnlistedCpu, Msg::MonitorUnlistedWhy)
    } else {
        (
            Msg::MonitorUnlistedCpuElsewhere,
            Msg::MonitorUnlistedWhyElsewhere,
        )
    };
    let note = |share: &str| fill_template(lang.text(reason), &[("{percent}", share)]);
    let cpu = list.unlisted.map(|percent| format!("{percent} %"));
    let Some(missing) = list.unlisted_written else {
        return (counts, cpu.map(|alone| note(&alone)));
    };
    let rate = wording::rate(missing, false, lang);
    let template = |msg, value: &str| fill_template(lang.text(msg), &[("{rate}", value)]);
    let processor_share = cpu.map(|processor| {
        fill_template(
            lang.text(Msg::MonitorUnlistedShare),
            &[("{percent}", &processor)],
        )
    });
    if list.unlisted_is_copy {
        let copied = template(Msg::MonitorUnlistedCopy, &rate);
        return match processor_share {
            None => (counts, Some(copied)),
            Some(share) if width < COPY_BESIDE_COUNTS_FROM => (note(&share), Some(copied)),
            Some(share) => (counts, Some(format!("{} \u{b7} {copied}", note(&share)))),
        };
    }
    let written = template(Msg::MonitorUnlistedWritten, &rate);
    let both = match processor_share {
        Some(share) => format!("{share}, {written}"),
        None => written,
    };
    // Narrow, what is missing and why it has no name take a line each.
    if width < RESTS_BESIDE_COUNTS_FROM {
        let missed = fill_template(lang.text(Msg::MonitorUnlistedToo), &[("{what}", &both)]);
        (missed, Some(lang.text(why).to_owned()))
    } else {
        (counts, Some(note(&both)))
    }
}

fn title(field: Field, looking: &Looking, width: f32, lang: Language) -> String {
    let sums = looking.shows_totals();
    let msg = match field {
        Field::Note => return String::new(),
        Field::Trail => {
            let span = lang.text(looking.span.title());
            if width < TRAIL_TITLED_FROM {
                return span.to_owned();
            }
            let value = lang.text(match looking.sort {
                SortKey::Cpu | SortKey::CpuTime => Msg::MonitorMeterCpu,
                SortKey::Memory | SortKey::Growth | SortKey::Age => Msg::MonitorColumnMemory,
                SortKey::Read => Msg::MonitorColumnReads,
                SortKey::Written => Msg::MonitorColumnWrites,
            });
            return format!("{value}, {span}");
        }
        Field::Name => Msg::MonitorColumnProgram,
        Field::Growth => Msg::MonitorColumnGrowth,
        Field::Cpu if sums => Msg::MonitorColumnCpuMean,
        Field::Cpu => Msg::MonitorMeterCpu,
        Field::Memory if sums => Msg::MonitorColumnMemoryNow,
        Field::Memory => Msg::MonitorColumnMemory,
        Field::Read if sums => Msg::MonitorColumnReadTotal,
        Field::Read => Msg::MonitorColumnReads,
        Field::Written if sums => Msg::MonitorColumnWrittenTotal,
        Field::Written => Msg::MonitorColumnWrites,
        Field::Since => Msg::MonitorColumnSince,
        Field::Pid => Msg::MonitorColPid,
        Field::Process => Msg::MonitorColumnProcess,
        Field::User => Msg::MonitorColUser,
        Field::CpuTime => Msg::MonitorColumnCpuTime,
    };
    lang.text(msg).to_owned()
}

pub fn zombies_text(left: u32, lang: Language) -> String {
    fill_template(
        lang.text(Msg::MonitorZombiesLeft),
        &[("{count}", &left.to_string())],
    )
}

/// What the program left behind, short where the sentence does not fit `room`.
fn zombies_note(left: u32, room: Option<f32>, lang: Language) -> String {
    let whole = zombies_text(left, lang);
    match room {
        Some(free) if estimated_width(&whole, font_size::ROW) > free => fill_template(
            lang.text(Msg::MonitorZombiesLeftShort),
            &[("{count}", &left.to_string())],
        ),
        _ => whole,
    }
}

/// The faint text beside a name.
fn note(item: &ListRow, room: Option<f32>, lang: Language) -> String {
    let about = &item.about;
    let mut parts: Vec<String> = Vec::new();
    if item.zombie {
        parts.push(lang.text(Msg::MonitorZombie).to_owned());
    }
    if item.own {
        parts.push(lang.text(Msg::MonitorThisApp).to_owned());
    }
    match about.service {
        Some(service) if about.is_system => parts.push(fill_template(
            lang.text(Msg::MonitorSystemPart),
            &[("{what}", lang.text(service.text()))],
        )),
        Some(service) => parts.push(lang.text(service.text()).to_owned()),
        None => {
            if about.is_system {
                parts.push(lang.text(Msg::MonitorSystemNote).to_owned());
            }
            parts.extend(about.detail.clone());
        }
    }
    let home = std::env::home_dir().unwrap_or_default();
    let mut telling = about
        .folders
        .iter()
        .filter(|folder| !about.is_system && says_something(folder, &home));
    if let Some(first) = telling.next() {
        let rest = telling.count();
        let folder = home_relative(first, &home);
        parts.push(if rest == 0 {
            fill_template(lang.text(Msg::MonitorInFolder), &[("{folder}", &folder)])
        } else {
            fill_template(
                lang.text(Msg::MonitorInFoldersMore),
                &[("{folders}", &folder), ("{count}", &rest.to_string())],
            )
        });
    }
    if let Some((count, name)) = &about.children {
        parts.push(format!("{count} × {name}"));
    }
    parts.extend(about.program.clone());
    // Last, and only as a whole: cut, it would take the room of what the program does.
    if let Some(left) = about.zombies_left {
        let zombies = zombies_note(left, room, lang);
        let fits = room.is_none_or(|free| {
            let whole = shown_name(
                &[&*parts, std::slice::from_ref(&zombies)]
                    .concat()
                    .join(" · "),
            );
            estimated_width(&whole, font_size::ROW) <= free
        });
        if fits {
            parts.push(zombies);
        }
    }
    shown_name(&parts.join(" · "))
}

/// Folders the system gives a program say nothing about what it works on.
fn says_something(folder: &Path, home: &Path) -> bool {
    !folder.starts_with(home.join("Library"))
        && !["/System", "/private/tmp", "/private/var", "/tmp"]
            .iter()
            .any(|dull| folder.starts_with(dull))
}

/// A value that is nothing is drawn faint.
fn number(text: String, palette: &Palette) -> TableCell {
    let color: Option<Color> = (text == "0").then_some(palette.dim_text);
    TableCell {
        color,
        ..TableCell::plain(text)
    }
}

fn faint(text: impl Into<String>, palette: &Palette) -> TableCell {
    TableCell {
        color: Some(palette.dim_text),
        ..TableCell::cut(text)
    }
}

/// A faint word in a column of numbers, set right like them.
fn faint_number(text: &str, palette: &Palette) -> TableCell {
    TableCell {
        color: Some(palette.dim_text),
        ..TableCell::plain(text)
    }
}

fn name_cell(item: &ListRow, system_room: Option<f32>, lang: Language) -> TableCell {
    let branch = match item.depth {
        Depth::Child { last: false } => "├",
        _ => "└",
    };
    if let RowKey::More(_) = item.key {
        let msg = if item.count == 1 {
            Msg::MonitorMoreOne
        } else {
            Msg::MonitorMoreMany
        };
        let text = fill_template(lang.text(msg), &[("{count}", &item.count.to_string())]);
        return TableCell::cut(format!("{branch} {text}"));
    }
    let name = shown_name(&item.name);
    if item.depth != Depth::Program {
        return TableCell::cut(format!("{branch} {name}"));
    }
    let mut note = if item.count > 1 {
        format!("×{}", item.count)
    } else {
        String::new()
    };
    if let Some(room) = system_room.filter(|_| item.about.is_system) {
        let system = lang.text(Msg::MonitorSystemNote);
        let longer = if note.is_empty() {
            system.to_owned()
        } else {
            format!("{note} \u{b7} {system}")
        };
        let taken = estimated_width(&name, font_size::ROW)
            + estimated_width(&longer, font_size::ROW)
            + spacing::XS;
        if taken <= room {
            note = longer;
        }
    }
    if note.is_empty() {
        TableCell::cut(name)
    } else {
        TableCell::plain(name).with_note(note)
    }
}

fn cell(
    item: &ListRow,
    field: Field,
    looking: &Looking,
    note_room: f32,
    now: u64,
    lang: Language,
    palette: &Palette,
) -> TableCell {
    let sums = looking.shows_totals();
    let amount = |value: Option<u64>| match value {
        Some(known) if sums => number(wording::bytes(known, lang), palette),
        Some(known) => number(wording::rate(known, false, lang), palette),
        // A column of sums says nothing beside the processes of a program.
        None if sums && item.depth != Depth::Program => TableCell::plain(String::new()),
        None => faint_number(DASH, palette),
    };
    match field {
        // Drawn by the list, which knows the room the name has.
        Field::Name => name_cell(item, None, lang),
        Field::Process => {
            let note = note(item, None, lang);
            if note.is_empty() {
                TableCell::cut(shown_name(&item.name))
            } else {
                TableCell::plain(shown_name(&item.name)).with_note(note)
            }
        }
        Field::Note if item.depth == Depth::Program => {
            faint(note(item, Some(note_room), lang), palette)
        }
        // The row that sums the rest is no process and has no number.
        Field::Note if matches!(item.key, RowKey::More(_)) => TableCell::plain(String::new()),
        // Processes of one program differ by their number first.
        Field::Note => {
            let pid = format!("{} {}", lang.text(Msg::MonitorColPid), item.pid);
            let said = note(item, None, lang);
            let text = if said.is_empty() {
                pid
            } else {
                format!("{pid} \u{b7} {said}")
            };
            faint(text, palette)
        }
        Field::Trail => TableCell::trail(item.trail.clone(), item.trail_max),
        Field::Growth => match item.growth {
            _ if item.depth != Depth::Program => TableCell::plain(String::new()),
            Growth::New => faint_number(lang.text(Msg::MonitorGrewNew), palette),
            Growth::By(by) => number(wording::growth(by, lang), palette),
            Growth::Unchanged => number("0".to_owned(), palette),
            Growth::Unknown => faint_number(DASH, palette),
        },
        Field::Cpu => item.cpu.map_or_else(
            || TableCell::plain(String::new()),
            |cpu| number(wording::percent(cpu, lang), palette),
        ),
        Field::Memory => item.memory.map_or_else(
            || faint_number(lang.text(Msg::MonitorEnded), palette),
            |memory| number(wording::memory(memory, lang), palette),
        ),
        Field::Read => amount(item.read),
        Field::Written => amount(item.written),
        Field::Since => TableCell::plain(
            item.since
                .map_or_else(String::new, |since| wording::since(since, now, lang)),
        ),
        Field::Pid => TableCell::plain(item.pid.to_string()),
        Field::User => TableCell::cut(shown_name(&item.user)),
        Field::CpuTime => TableCell::plain(wording::duration(item.cpu_seconds)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(width: f32, sort: SortKey) -> Vec<Field> {
        let looking = Looking {
            sort,
            ..Looking::default()
        };
        plan(width, &looking)
            .into_iter()
            .map(|(field, _)| field)
            .collect()
    }

    #[test]
    fn an_empty_list_says_why_it_is_empty() {
        let lang = Language::English;
        let text = |state: &State| empty_text(state, lang);
        let said = |known: Msg| Some(lang.text(known).to_owned());
        let mut state = State::default();
        assert_eq!(text(&state), None);
        state.awaiting_since = Some(0);
        assert_eq!(text(&state), said(Msg::MonitorListReading));
        state.looking.at = Some(1);
        assert_eq!(text(&state), said(Msg::MonitorVerdictNotRecorded));
        state.failure = Some(Failure::Measure("no access".to_owned()));
        assert!(text(&state).is_some_and(|line| line.contains("no access")));
        drop(
            state
                .page
                .update(PageMessage::Typed(" zzz ".to_owned()), &[]),
        );
        let line = text(&state).expect("a line");
        assert!(line.contains("zzz") && !line.contains("{filter}"));
    }

    #[test]
    fn a_narrow_list_keeps_name_processor_memory_and_the_sorted_column() {
        assert!(fields(1700.0, SortKey::Cpu).contains(&Field::Since));
        let narrow = fields(340.0, SortKey::Written);
        for kept in [Field::Name, Field::Cpu, Field::Memory, Field::Written] {
            assert!(narrow.contains(&kept), "{kept:?}");
        }
        assert!(!narrow.contains(&Field::Since));
        assert!(!narrow.contains(&Field::Read));
    }

    #[test]
    fn the_second_column_goes_where_it_would_show_only_cut_words() {
        for width in (300..1700).step_by(10) {
            let looking = Looking::default();
            let shown = plan(width as f32, &looking);
            if shown.iter().any(|(field, _)| *field == Field::Note) {
                assert!(note_width(width as f32, &shown) >= NOTE_LEAST, "{width}");
            }
        }
        assert!(fields(1700.0, SortKey::Cpu).contains(&Field::Note));
    }
}

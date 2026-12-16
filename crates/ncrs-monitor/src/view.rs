//! The System page, and the menu and the dialog that stand over it.

use iced::widget::{column, container, mouse_area, row, Space};
use iced::{alignment, Element, Length, Padding};

use ncrs_config::system_monitor::{DriveColumn, NetworkUnit};
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::data_table::{
    data_table, data_table_with_lines, SortMark, TableCell, TableColumn, TableRow,
};
use ncrs_ui_kit::drive_bar_line::{drive_bar_line, DriveBarLine};
use ncrs_ui_kit::format::{fit_end, size_compact_gb};
use ncrs_ui_kit::frame::{DialogSize, Frame, KeyHints};
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::meter::{
    level_text_color, meter_level, meter_level_from, meter_sized, Meter, MeterLevel,
};
use ncrs_ui_kit::page_scroll::page_scroll_floating;
use ncrs_ui_kit::page_status_bar::{page_status_bar, DiskWarning, PageStatusBar, PageStatusLine};
use ncrs_ui_kit::page_text::{ellipsis_line, page_band, page_heading, page_line, CutAt};
use ncrs_ui_kit::palette::Palette;
use ncrs_ui_kit::popup_menu::{popup_layer, popup_menu, PopupEntry, RightPress};
use ncrs_ui_kit::splitter::{handle, with_split_layer, Axis};
use ncrs_ui_kit::theme::{font_size, spacing};

use crate::ctx::ViewCtx;
use crate::kill::{KillFailure, KillRefusal};
use crate::layout::{
    top_band_content, visible_rows, TopBandContent, PAGE_PADDING, TASKS_HEAD_GAP,
    TASKS_HEAD_HEIGHT, TOP_GAP,
};
use crate::message::MonitorMessage;
use crate::panes::{Layout, Split, SIDE_WIDE_FROM};
use crate::snapshot::{DriveRow, HostInfo, Snapshot};
use crate::state::{Failure, MenuEntry, State};
use crate::task_columns::{
    column_width, columns_that_fit, command_room, FILTER_WIDTH, HEAD_WITH_COUNTS_FROM,
    PATH_READS_FROM,
};
use crate::tasks::TaskColumn;
use crate::units::{
    clock_time, load_text, one_decimal_or_dash, page_size, percent_or_dash, rate_or_dash,
    uptime_text, DASH,
};

pub const FILTER_ID: &str = "monitor-filter";

const SIDE_SCROLL_ID: &str = "monitor-side";

type Page<'a> = Element<'a, MonitorMessage>;

fn label<'a>(content: impl Into<String>, color: iced::Color) -> Page<'a> {
    page_line(content, font_size::BODY, color)
}

/// The heading of a block, in a line as high as the head of the tasks so the
/// headings of the side band and of the tasks stand on one line.
fn heading<'a>(content: &str, palette: &Palette) -> Page<'a> {
    container(page_heading(content, palette))
        .height(TASKS_HEAD_HEIGHT)
        .align_y(alignment::Vertical::Center)
        .into()
}

fn plain_column<M>(title: &str, width: Length, right: bool) -> TableColumn<M> {
    TableColumn {
        title: title.to_owned(),
        width,
        align_right: right,
        sort: SortMark::None,
        on_press: None,
    }
}

fn host_line<'a>(host: &HostInfo, lang: Language, palette: &Palette) -> Page<'a> {
    let uptime = host.uptime_seconds.map(|seconds| {
        fill_template(
            lang.text(Msg::MonitorUptime),
            &[("{time}", &uptime_text(seconds, lang))],
        )
    });
    let mut line = row![
        page_line(host.name.clone(), font_size::TITLE, palette.text),
        label(
            format!("{} \u{b7} {} \u{b7} {}", host.os, host.kernel, host.arch),
            palette.dim_text
        ),
        Space::new().width(Length::Fill),
    ]
    .spacing(spacing::L)
    .align_y(alignment::Vertical::Center);
    if let Some(since_boot) = uptime {
        line = line.push(label(since_boot, palette.dim_text));
    }
    line.into()
}

fn sized_meter<'a>(meter: Meter<'_>, content: TopBandContent, palette: &Palette) -> Page<'a> {
    meter_sized(meter, content.bar_height, content.detail_line, palette)
}

fn meters<'a>(
    snapshot: &Snapshot,
    content: TopBandContent,
    lang: Language,
    palette: &Palette,
) -> Page<'a> {
    let mut blocks: Vec<Page<'a>> = Vec::new();
    let mut add = |title: Msg, percent: Option<f32>, detail: String| {
        let level = meter_level(percent.unwrap_or(0.0));
        let value = percent_or_dash(percent);
        blocks.push(sized_meter(
            Meter {
                title: lang.text(title),
                value: &value,
                fraction: percent.unwrap_or(0.0) / 100.0,
                level,
                detail: &detail,
            },
            content,
            palette,
        ));
    };
    if let Some(cpu) = &snapshot.cpu {
        add(
            Msg::MonitorMeterCpu,
            cpu.percent,
            fill_template(
                lang.text(Msg::MonitorDetailCpu),
                &[("{brand}", &cpu.brand), ("{cores}", &cpu.cores.to_string())],
            ),
        );
    }
    let usage_detail = |msg: Msg, usage: crate::snapshot::Usage| {
        fill_template(
            lang.text(msg),
            &[
                ("{used}", &size_compact_gb(usage.used, lang)),
                ("{total}", &size_compact_gb(usage.total, lang)),
                ("{free}", &size_compact_gb(usage.free, lang)),
            ],
        )
    };
    if let Some(memory) = snapshot.memory {
        add(
            Msg::MonitorMeterMemory,
            Some(memory.percent()),
            usage_detail(Msg::MonitorDetailMemory, memory),
        );
    }
    if let Some(swap) = snapshot.swap {
        add(
            Msg::MonitorMeterSwap,
            Some(swap.percent()),
            usage_detail(Msg::MonitorDetailSwap, swap),
        );
    }
    if let (Some(load), Some(cpu)) = (snapshot.load, &snapshot.cpu) {
        let percent = (load.one * 100.0 / cpu.cores.max(1) as f64) as f32;
        let detail = fill_template(
            lang.text(Msg::MonitorDetailLoad),
            &[
                ("{one}", &load_text(load.one, lang)),
                ("{five}", &load_text(load.five, lang)),
                ("{fifteen}", &load_text(load.fifteen, lang)),
            ],
        );
        let level = meter_level(percent);
        let value = load_text(load.one, lang);
        blocks.push(sized_meter(
            Meter {
                title: lang.text(Msg::MonitorMeterLoad),
                value: &value,
                fraction: percent / 100.0,
                level,
                detail: &detail,
            },
            content,
            palette,
        ));
    }
    row(blocks).spacing(spacing::XL).into()
}

fn network_block<'a>(state: &State, lang: Language, palette: &Palette) -> Option<Page<'a>> {
    let networks = state.networks_to_show();
    if networks.is_empty() {
        return None;
    }
    let bits = state.settings.network_unit == NetworkUnit::Bits;
    let columns = [
        plain_column(lang.text(Msg::MonitorNetworkInterface), Length::Fill, false),
        plain_column(
            lang.text(Msg::MonitorNetworkReceived),
            Length::Fixed(90.0),
            true,
        ),
        plain_column(
            lang.text(Msg::MonitorNetworkSent),
            Length::Fixed(90.0),
            true,
        ),
    ];
    let rows = networks
        .into_iter()
        .map(|network| TableRow {
            cells: vec![
                TableCell::plain(network.name.clone()),
                TableCell::plain(rate_or_dash(network.received_per_second, bits, lang)),
                TableCell::plain(rate_or_dash(network.transmitted_per_second, bits, lang)),
            ],
            is_cursor: false,
            on_press: None,
            on_right_press: None,
        })
        .collect();
    Some(
        column![
            heading(lang.text(Msg::MonitorNetwork), palette),
            data_table(&columns, rows, palette)
        ]
        .spacing(spacing::HEAD_GAP)
        .into(),
    )
}

fn drives_block<'a>(
    state: &State,
    lang: Language,
    palette: &Palette,
    narrow: bool,
) -> Option<Page<'a>> {
    let drives = state.drives_to_show();
    if drives.is_empty() {
        return None;
    }
    let bits = state.settings.network_unit == NetworkUnit::Bits;
    let free = state.settings.drive_column == DriveColumn::Free;
    let right = |title: Msg| plain_column(lang.text(title), Length::Fixed(66.0), true);
    let columns = [
        plain_column("", Length::Fill, false),
        right(if free {
            Msg::MonitorDriveFree
        } else {
            Msg::MonitorDriveUsed
        }),
        right(Msg::MonitorDriveTotal),
        right(Msg::MonitorDriveRead),
        plain_column(
            lang.text(Msg::MonitorDriveWritten),
            Length::Fixed(90.0),
            true,
        ),
    ];
    let home_at = state.home_drive_position();
    let rows = drives
        .iter()
        .enumerate()
        .map(|(position, drive)| {
            let shown = if free { drive.available } else { drive.used() };
            let color = level_text_color(
                drive_level(drive.used_percent(), state.space.warn_from_percent),
                palette,
            );
            let table_row = TableRow {
                cells: vec![
                    TableCell::cut(if drive.name.is_empty() {
                        drive.mount.display().to_string()
                    } else {
                        drive.name.clone()
                    }),
                    TableCell {
                        text: size_compact_gb(shown, lang),
                        color: (state.drive_focus != Some(position)).then_some(color),
                        ..TableCell::plain(String::new())
                    },
                    TableCell::plain(size_compact_gb(drive.total, lang)),
                    TableCell::plain(rate_or_dash(drive.read_per_second, bits, lang)),
                    TableCell::plain(rate_or_dash(drive.written_per_second, bits, lang)),
                ],
                is_cursor: state.drive_focus == Some(position),
                on_press: Some(MonitorMessage::OpenDrive(drive.mount.clone())),
                on_right_press: None,
            };
            let on_cursor = state.drive_focus == Some(position);
            let line = drive_line(
                drive,
                (home_at == Some(position), on_cursor, narrow),
                state,
                lang,
                palette,
            );
            (table_row, Some(line))
        })
        .collect();
    let block = column![
        heading(lang.text(Msg::MonitorDrives), palette),
        data_table_with_lines(&columns, rows, palette)
    ]
    .spacing(spacing::HEAD_GAP);
    let note = fill_template(
        lang.text(Msg::MonitorSpaceNote),
        &[("{percent}", &state.space.warn_from_percent.to_string())],
    );
    Some(block.push(kit::dim(note, palette)).into())
}

/// The level a drive that is `used_percent` full is drawn in when the
/// warning starts at `warn_from_percent`.
pub fn drive_level(used_percent: f32, warn_from_percent: u8) -> MeterLevel {
    meter_level_from(used_percent, f32::from(warn_from_percent))
}

/// The line under one drive: its bar and figures; the home drive also offers "Free up space…".
fn drive_line<'a>(
    drive: &DriveRow,
    (is_home, on_cursor, narrow): (bool, bool, bool),
    state: &State,
    lang: Language,
    palette: &Palette,
) -> Page<'a> {
    let percent = drive.used_percent();
    let value = fill_template(
        lang.text(Msg::MonitorSpacePercent),
        &[("{percent}", &format!("{percent:.0}"))],
    );
    let detail = fill_template(
        lang.text(Msg::MonitorSpaceUsedOf),
        &[
            ("{used}", &size_compact_gb(drive.used(), lang)),
            ("{total}", &size_compact_gb(drive.total, lang)),
            ("{free}", &size_compact_gb(drive.available, lang)),
        ],
    );
    let level = drive_level(percent, state.space.warn_from_percent);
    let action = is_home.then(|| {
        let tone = if level == MeterLevel::Normal {
            Tone::Secondary
        } else {
            Tone::Warning
        };
        let button_label = lang.text(Msg::MonitorSpaceButton);
        let press = Some(MonitorMessage::OpenSpace);
        if state.space.key.is_empty() {
            kit::button(button_label, press, tone, palette)
        } else {
            kit::key_button(button_label, &state.space.key, press, tone, palette)
        }
    });
    drive_bar_line(
        DriveBarLine {
            fraction: percent / 100.0,
            level,
            value,
            detail,
            on_cursor,
            narrow,
            action,
        },
        palette,
    )
}

fn sensors_block<'a>(snapshot: &Snapshot, lang: Language, palette: &Palette) -> Option<Page<'a>> {
    if snapshot.sensors.is_empty() {
        return None;
    }
    let columns = [
        plain_column("", Length::Fill, false),
        plain_column("\u{b0}C", Length::Fixed(66.0), true),
    ];
    let rows = snapshot
        .sensors
        .iter()
        .map(|sensor| TableRow {
            cells: vec![
                TableCell::plain(sensor.label.clone()),
                TableCell::plain(format!("{:.0}", sensor.celsius)),
            ],
            is_cursor: false,
            on_press: None,
            on_right_press: None,
        })
        .collect();
    Some(
        column![
            heading(lang.text(Msg::MonitorSensors), palette),
            data_table(&columns, rows, palette)
        ]
        .spacing(spacing::HEAD_GAP)
        .into(),
    )
}

/// `count` is the number of tasks in a grouped row, shown in the pid column.
/// Where the room is short the name stands for the command, whose start is only folders.
fn task_cell(
    state: &State,
    task: &crate::snapshot::TaskRow,
    count: Option<usize>,
    column: TaskColumn,
    short_room: Option<f32>,
    lang: Language,
) -> TableCell {
    TableCell::plain(match column {
        TaskColumn::Cpu => one_decimal_or_dash(task.cpu, lang),
        TaskColumn::Memory => {
            let total = state
                .snapshot()
                .and_then(|s| s.memory)
                .map_or(0, |m| m.total);
            let percent = (total > 0).then(|| (task.resident as f64 * 100.0 / total as f64) as f32);
            one_decimal_or_dash(percent, lang)
        }
        TaskColumn::Resident => page_size(task.resident, lang),
        TaskColumn::Pid => count.map_or_else(
            || task.pid.to_string(),
            |members| format!("\u{d7}{members}"),
        ),
        TaskColumn::User => task.user.clone(),
        TaskColumn::Time => clock_time(task.cpu_seconds),
        TaskColumn::Status => task
            .status
            .map_or_else(|| DASH.to_owned(), |status| status.letter().to_string()),
        TaskColumn::Command => match short_room {
            Some(room) => fit_end(&task.name, room, font_size::ROW),
            None => task.command.chars().skip(state.command_offset).collect(),
        },
    })
}

fn tasks_block<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Page<'a> {
    let ViewCtx {
        lang,
        palette,
        window_size,
        ..
    } = ctx;
    let layout = Layout::new(window_size, ctx.panes);
    let visible = visible_rows(window_size.height, layout.top_height(state));
    let width = layout.tasks_width(state);
    let shown = columns_that_fit(width, state.column);
    let short_room = Some(command_room(width, &shown)).filter(|room| *room < PATH_READS_FROM);
    let first = state.window.offset(state.order.len(), visible);
    let columns: Vec<TableColumn<MonitorMessage>> = shown
        .iter()
        .map(|&column_kind| TableColumn {
            title: lang.text(column_kind.title()).to_owned(),
            width: column_width(column_kind),
            align_right: column_kind.is_right_aligned(),
            sort: if column_kind == state.column {
                if column_kind.sorts_descending() {
                    SortMark::Descending
                } else {
                    SortMark::Ascending
                }
            } else {
                SortMark::None
            },
            on_press: Some(MonitorMessage::SortBy(column_kind)),
        })
        .collect();
    let rows = (first..(first + visible).min(state.order.len()))
        .filter_map(|row_index| {
            let task = state.row_at(row_index)?;
            let count = state.group_at(row_index).map(crate::tasks::Group::count);
            Some(TableRow {
                cells: shown
                    .iter()
                    .map(|&column| task_cell(state, task, count, column, short_room, lang))
                    .collect(),
                is_cursor: state.drive_focus.is_none() && state.cursor_index == row_index,
                on_press: Some(MonitorMessage::SelectRow(task.pid)),
                on_right_press: Some(MonitorMessage::OpenMenu(task.pid)),
            })
        })
        .collect();

    let summary = state.snapshot().and_then(|s| s.counts).map(|counts| {
        fill_template(
            lang.text(Msg::MonitorTasksSummary),
            &[
                ("{total}", &counts.total.to_string()),
                ("{running}", &counts.running.to_string()),
                ("{sleeping}", &counts.sleeping.to_string()),
                ("{other}", &counts.other.to_string()),
                ("{sort}", lang.text(state.column.title())),
            ],
        )
    });
    let find_key = if cfg!(target_os = "macos") {
        "⌘F"
    } else {
        "Ctrl+F"
    };
    let placeholder = fill_template(
        lang.text(Msg::MonitorFilterPlaceholder),
        &[("{key}", find_key)],
    );
    let filter = container(kit::text_field(
        &placeholder,
        &state.filter,
        FILTER_ID,
        Some(MonitorMessage::FilterChanged),
        MonitorMessage::FilterDone,
        palette,
    ))
    .width(if width < HEAD_WITH_COUNTS_FROM {
        Length::Fill
    } else {
        Length::Fixed(FILTER_WIDTH)
    });
    let mut head = row![heading(lang.text(Msg::MonitorTasks), palette)]
        .spacing(spacing::L)
        .align_y(alignment::Vertical::Center);
    if width >= HEAD_WITH_COUNTS_FROM {
        head = head.push(ellipsis_line(
            summary.unwrap_or_default(),
            font_size::BODY,
            ncrs_ui_kit::APP_FONT,
            palette.dim_text,
            CutAt::End,
        ));
    }
    head = head.push(filter);
    let table = mouse_area(data_table(&columns, rows, palette)).on_scroll(MonitorMessage::Scroll);
    let mut block = column![container(head)
        .height(TASKS_HEAD_HEIGHT)
        .align_y(alignment::Vertical::Center)]
    .spacing(TASKS_HEAD_GAP)
    .width(Length::Fill)
    .push(table);
    if state.snapshot().is_some() && state.order.is_empty() && !state.filter.trim().is_empty() {
        block = block.push(label(
            fill_template(
                lang.text(Msg::MonitorNoMatch),
                &[("{filter}", state.filter.trim())],
            ),
            palette.dim_text,
        ));
    }
    block.into()
}

fn status_bar<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Page<'a> {
    let (lang, palette) = (ctx.lang, ctx.palette);
    let failure = state
        .failure
        .as_ref()
        .map(|failure| failure_text(failure, lang));
    let notice = state
        .notice
        .as_ref()
        .map(|name| fill_template(lang.text(Msg::MonitorNoticeKilled), &[("{name}", name)]));
    let every = fill_template(
        lang.text(Msg::MonitorHintRefresh),
        &[("{seconds}", &state.refresh_every().as_secs().to_string())],
    );
    let mut keys: Vec<(&str, &str)> = vec![
        ("\u{2191}\u{2193}", lang.text(Msg::MonitorHintKeyDrive)),
        ("Enter", lang.text(Msg::MonitorHintKeyOpen)),
    ];
    if !state.space.key.is_empty() {
        keys.push((&state.space.key, lang.text(Msg::MonitorHintKeySpace)));
    }
    keys.push(("Tab", lang.text(Msg::SpaceKeyNextArea)));
    keys.push((
        "g",
        lang.text(if state.is_grouped() {
            Msg::MonitorHintKeyUngroup
        } else {
            Msg::MonitorHintKeyGroup
        }),
    ));
    keys.push(("F1", lang.text(Msg::ShortcutCommands)));
    let on_handle = fill_template(
        lang.text(
            state
                .bar_focus
                .map_or(Msg::SplitterStatus, Split::status_text),
        ),
        &[("{escape}", lang.text(Msg::SplitterEscapeBack))],
    );
    let line = match (&failure, &notice) {
        (Some(text), _) => PageStatusLine::Failure(text),
        (None, Some(text)) => PageStatusLine::Notice(text),
        (None, None) if state.bar_has_focus() => PageStatusLine::Hint(&on_handle),
        (None, None) => PageStatusLine::Keys(&keys),
    };
    page_status_bar(
        PageStatusBar {
            mode: lang.text(Msg::MonitorMode),
            line,
            right: Some(&every),
        },
        DiskWarning::of(ctx.disk_warning, ctx.lang, MonitorMessage::AskWhyDiskFull)
            .map(|warning| warning.with_key(ctx.space_key)),
        palette,
    )
}

fn failure_text(failure: &Failure, lang: Language) -> String {
    match failure {
        Failure::Measure(reason) => fill_template(
            lang.text(Msg::MonitorFailureMeasure),
            &[("{reason}", reason)],
        ),
        Failure::Kill {
            name,
            failure: refusal,
        } => {
            let msg = match refusal {
                KillFailure::Refused(KillRefusal::OwnProcess) => Msg::MonitorFailureKillOwn,
                KillFailure::Refused(KillRefusal::Changed) => Msg::MonitorFailureKillChanged,
                KillFailure::NotKilled => Msg::MonitorFailureKillNotKilled,
            };
            fill_template(lang.text(msg), &[("{name}", name)])
        }
    }
}

pub fn view<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, MonitorMessage> {
    let (lang, palette) = (ctx.lang, ctx.palette);
    let layout = Layout::new(ctx.window_size, ctx.panes);
    let body: Page<'a> = match state.snapshot() {
        None => container(label(lang.text(Msg::MonitorMeasuring), palette.dim_text))
            .padding(PAGE_PADDING)
            .width(Length::Fill)
            .height(Length::Fill)
            .into(),
        Some(snapshot) => {
            let side_width = layout.side_width(state);
            let mut side = column![].spacing(spacing::SECTION_GAP);
            for block in [
                // First, so that a long list of interfaces never pushes a full drive out of view.
                drives_block(state, lang, palette, side_width < SIDE_WIDE_FROM),
                network_block(state, lang, palette),
                sensors_block(snapshot, lang, palette),
            ]
            .into_iter()
            .flatten()
            {
                side = side.push(container(block).width(Length::Fill));
            }
            let top_height = layout.top_height(state);
            let content = top_band_content(top_height);
            let mut top = column![].spacing(TOP_GAP);
            if let Some(host) = snapshot.host.as_ref().filter(|_| content.host_line) {
                top = top.push(host_line(host, lang, palette));
            }
            top = top.push(meters(snapshot, content, lang, palette));
            let top_band = page_band(top, PAGE_PADDING, palette)
                .width(Length::Fill)
                .height(top_height);
            let side_band = page_band(
                page_scroll_floating(
                    SIDE_SCROLL_ID,
                    side.into(),
                    Padding::new(spacing::PAGE_INSET),
                ),
                0.0,
                palette,
            )
            .width(side_width)
            .height(Length::Fill);
            let tasks = container(tasks_block(state, ctx))
                .padding(PAGE_PADDING)
                .width(Length::Fill)
                .height(Length::Fill)
                .clip(true);
            column![
                top_band,
                handle_between(Split::Top, Axis::Rows, state, ctx),
                row![
                    side_band,
                    handle_between(Split::Side, Axis::Columns, state, ctx),
                    tasks
                ]
                .height(Length::Fill),
            ]
            .into()
        }
    };
    let page = column![
        container(body).width(Length::Fill).height(Length::Fill),
        status_bar(state, ctx),
    ]
    .width(Length::Fill)
    .height(Length::Fill);
    with_split_layer(
        page,
        &state.split,
        MonitorMessage::Split,
        None,
        lang,
        palette,
    )
}

fn handle_between<'a>(
    split: Split,
    axis: Axis,
    state: &State,
    ctx: ViewCtx<'a>,
) -> Element<'a, MonitorMessage> {
    handle(
        &state.split,
        split,
        axis,
        state.bar_focus == Some(split),
        MonitorMessage::Split,
        ctx.lang,
        ctx.palette,
    )
}

fn entry_label(entry: MenuEntry, lang: Language) -> (&'static str, Option<String>) {
    match entry {
        MenuEntry::Kill => (lang.text(Msg::MonitorMenuKill), Some("K".to_owned())),
        MenuEntry::CopyCommandLine => (lang.text(Msg::MonitorMenuCopyCommand), None),
        MenuEntry::GoToFolder => (lang.text(Msg::MonitorMenuGoToFolder), None),
    }
}

/// The context menu with the click catcher under it, over the whole window.
pub fn menu_view<'a>(state: &State, ctx: ViewCtx<'a>) -> Option<Element<'a, MonitorMessage>> {
    let menu = state.menu.as_ref()?;
    let entries = state
        .menu_entries()
        .into_iter()
        .enumerate()
        .map(|(index, entry)| {
            let (label, key) = entry_label(entry, ctx.lang);
            let enabled = state.entry_is_enabled(entry, &menu.task);
            PopupEntry {
                label: label.to_owned(),
                key,
                is_selected: menu.selected == index,
                on_press: enabled.then_some(MonitorMessage::MenuChoose(index)),
                on_hover: Some(MonitorMessage::MenuHover(index)),
            }
        })
        .collect();
    Some(popup_layer(
        popup_menu(entries, menu.origin, ctx.palette),
        Some(MonitorMessage::MenuClose),
        RightPress::Dismiss,
    ))
}

/// The kill confirmation; the app puts it over a scrim.
pub fn dialog_view<'a>(state: &State, ctx: ViewCtx<'a>) -> Option<Element<'a, MonitorMessage>> {
    let dialog = state.kill_dialog.as_ref()?;
    let ViewCtx {
        lang,
        palette,
        window_size,
        ..
    } = ctx;
    let subject = fill_template(
        lang.text(Msg::MonitorKillSubject),
        &[
            ("{name}", &dialog.target.name),
            ("{pid}", &dialog.target.pid.to_string()),
        ],
    );
    let content = column![
        label(subject, palette.text),
        kit::error_line(lang.text(Msg::MonitorKillWarning), palette),
    ]
    .spacing(spacing::LINE_GAP);
    let cancel_focused = dialog.focus == 0;
    let cancel = if cancel_focused {
        kit::enter_button(
            lang.text(Msg::DialogCancel),
            Some(MonitorMessage::CancelKill),
            Tone::Primary,
            palette,
        )
    } else {
        kit::button(
            lang.text(Msg::DialogCancel),
            Some(MonitorMessage::CancelKill),
            Tone::filled_if(false),
            palette,
        )
    };
    let confirm = if cancel_focused {
        kit::button(
            lang.text(Msg::MonitorKillConfirm),
            Some(MonitorMessage::ConfirmKill),
            Tone::Danger,
            palette,
        )
    } else {
        kit::enter_button(
            lang.text(Msg::MonitorKillConfirm),
            Some(MonitorMessage::ConfirmKill),
            Tone::Danger,
            palette,
        )
    };
    Some(
        Frame::new(
            lang.text(Msg::MonitorKillTitle),
            content,
            DialogSize::Medium,
            window_size,
            lang,
            palette,
        )
        .buttons(vec![cancel, confirm])
        .on_close(MonitorMessage::CancelKill)
        .hints(KeyHints {
            enter: true,
            tab: true,
        })
        .into_element(),
    )
}

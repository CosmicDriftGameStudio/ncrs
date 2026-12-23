//! The column beside the list: memory, network, disk and the drives.

use iced::alignment::Vertical;
use iced::widget::{column, container, row, Space};
use iced::{Length, Padding, Size};

use ncrs_i18n::Msg;
use ncrs_ui_kit::drive_bar_line::{drive_line, DriveBar, DriveListLine};
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::meter::MeterLevel;
use ncrs_ui_kit::page_scroll::page_scroll_floating;
use ncrs_ui_kit::page_text::{bold_line, fitting_line, page_heading, page_line};
use ncrs_ui_kit::theme::{self, font_size, git, size, spacing};

use super::cpu_band::{graph, Parts};
use super::Page;
use crate::ctx::ViewCtx;
use crate::head_data::{DriveLine, Graph};
use crate::message::MonitorMessage;
use crate::page::SortKey;
use crate::state::State;

/// Narrower than this, the extra figures go and drives name one direction.
const NARROW_BELOW: f32 = 480.0;
/// Below these widths a drive row has no room for its rate beside a long, then beside any bar.
const SHORT_DRIVE_BAR_BELOW: f32 = 620.0;
const NO_DRIVE_BAR_BELOW: f32 = 520.0;
/// Lower than this, the pressure graph goes.
const SHORT_BELOW: f32 = 560.0;
const GRAPH_MIN: f32 = 48.0;
/// Memory, pressure, network, disk.
const GRAPH_SHARES: [u16; 4] = [3, 1, 3, 4];
const HEAD_HEIGHT: f32 = 24.0;
/// The times below the pressure and a few steps above them.
const PRESSURE_MIN: f32 = 30.0;
const SCROLL_ID: &str = "monitor-side-graphs";

struct Side<'a> {
    state: &'a State,
    ctx: ViewCtx<'a>,
    narrow: bool,
    short: bool,
    /// The graphs are low: only the last one carries the time axis.
    one_axis: bool,
    drive_bar: DriveBar,
}

impl<'a> Side<'a> {
    fn plot(&self, data: &'a Graph, sort: Option<SortKey>) -> Page<'a> {
        self.drawn(data, sort, !self.one_axis)
    }

    fn drawn(&self, data: &'a Graph, sort: Option<SortKey>, with_axis: bool) -> Page<'a> {
        graph(
            data,
            self.ctx.palette.background,
            sort,
            Parts {
                below: false,
                axis: with_axis,
            },
            self.ctx.palette,
        )
    }

    fn dim(&self, text: &str) -> Page<'a> {
        page_line(text, font_size::BODY, self.ctx.palette.dim_text)
    }

    /// Heading and figures from the left, `extra` at the right end.
    fn head(&self, title: Msg, figures: Vec<Page<'a>>, extra: Vec<String>) -> Page<'a> {
        self.head_of(title, figures, extra, false)
    }

    fn head_of(
        &self,
        title: Msg,
        figures: Vec<Page<'a>>,
        extra: Vec<String>,
        narrow_keeps: bool,
    ) -> Page<'a> {
        let mut line = row![page_heading(self.ctx.lang.text(title), self.ctx.palette)]
            .spacing(if self.narrow { spacing::M } else { spacing::L })
            .align_y(Vertical::Center);
        for figure in figures {
            line = line.push(figure);
        }
        line = line.push(if self.narrow && !narrow_keeps {
            Space::new().width(Length::Fill).into()
        } else {
            fitting_line(extra, font_size::BODY, self.ctx.palette.dim_text)
        });
        container(line)
            .width(Length::Fill)
            .height(HEAD_HEIGHT)
            .clip(true)
            .into()
    }

    fn memory_head(&self) -> Page<'a> {
        let (head, palette) = (&self.state.head, self.ctx.palette);
        let figures = vec![
            bold_line(head.memory_value.as_str(), font_size::FIGURE, palette.text),
            self.dim(&head.memory_of),
        ];
        // Without the pressure graph its statement and the swapped amount move up here.
        let statement = self.statement_text().filter(|_| self.short);
        let narrow_keeps = statement.is_some() || head.memory_peak.is_some();
        let extra = statement
            .map(str::to_owned)
            .into_iter()
            .chain(head.memory_peak.clone())
            .chain(
                head.swapped
                    .clone()
                    .filter(|_| !self.narrow && (self.short || head.pressure.is_none())),
            )
            .collect();
        self.head_of(Msg::MonitorMemory, figures, extra, narrow_keeps)
    }

    fn statement_text(&self) -> Option<&'a str> {
        let raised = self.state.head.pressure_raised?;
        Some(self.ctx.lang.text(if raised {
            Msg::MonitorPressureShort
        } else {
            Msg::MonitorPressureEnough
        }))
    }

    fn statement(&self) -> Page<'a> {
        let ink = if self.state.head.pressure_raised == Some(true) {
            git::orange()
        } else {
            self.ctx.palette.dim_text
        };
        page_line(
            self.statement_text().unwrap_or_default(),
            font_size::BODY,
            ink,
        )
    }

    fn pressure_head(&self, value: &str) -> Page<'a> {
        row![
            self.dim(self.ctx.lang.text(Msg::MonitorPressure)),
            bold_line(value, font_size::BODY, self.ctx.palette.text),
            self.statement(),
            Space::new().width(Length::Fill),
            self.dim(self.state.head.swapped.as_deref().unwrap_or_default()),
        ]
        .spacing(spacing::M)
        .height(HEAD_HEIGHT)
        .align_y(Vertical::Center)
        .into()
    }

    fn network_head(&self) -> Page<'a> {
        let (head, palette) = (&self.state.head, self.ctx.palette);
        let figures = vec![
            bold_line(
                format!("\u{2193} {}", head.received),
                font_size::BODY,
                git::cyan(),
            ),
            bold_line(
                format!("\u{2191} {}", head.sent),
                font_size::BODY,
                palette.tagged,
            ),
        ];
        // The parts at the end go first, so the peak leads.
        let extra = head
            .network_peak
            .iter()
            .chain(&head.interfaces)
            .cloned()
            .collect();
        self.head(Msg::MonitorNetwork, figures, extra)
    }

    fn disk_head(&self) -> Page<'a> {
        let (head, lang, palette) = (&self.state.head, self.ctx.lang, self.ctx.palette);
        let worded =
            |msg: Msg, rate: &str| ncrs_i18n::fill_template(lang.text(msg), &[("{rate}", rate)]);
        let figures = vec![
            bold_line(
                worded(Msg::MonitorDiskReads, &head.read),
                font_size::BODY,
                git::cyan(),
            ),
            bold_line(
                worded(Msg::MonitorDiskWrites, &head.written),
                font_size::BODY,
                palette.tagged,
            ),
        ];
        let peak = head.disk_peak.iter().cloned().collect();
        self.head(Msg::MonitorDisk, figures, peak)
    }

    /// Each graph with its head, and its share of the height.
    fn graphs(&self) -> Vec<(Page<'a>, Page<'a>, u16)> {
        let head = &self.state.head;
        let [memory, pressure_share, network, disk] = GRAPH_SHARES;
        let mut graphs = vec![(
            self.memory_head(),
            self.plot(&head.memory, Some(SortKey::Memory)),
            memory,
        )];
        if let Some((value, pressure)) = head.pressure.as_ref().filter(|_| !self.short) {
            graphs.push((
                self.pressure_head(value),
                self.plot(pressure, Some(SortKey::Memory)),
                pressure_share,
            ));
        }
        graphs.push((self.network_head(), self.plot(&head.network, None), network));
        graphs.push((
            self.disk_head(),
            self.drawn(&head.disk, Some(SortKey::Read), true),
            disk,
        ));
        graphs
    }

    fn drive(&self, position: usize, drive: &DriveLine) -> Page<'a> {
        // Beside a busy drive whose rate finds no room, "idle" alone would read as the odd one out.
        let (transfer, transfer_short) = if self.narrow && drive.idle {
            (String::new(), String::new())
        } else {
            (drive.transfer.clone(), drive.transfer_short.clone())
        };
        drive_line(
            DriveListLine {
                name: drive.name.clone(),
                fraction: drive.fraction,
                level: drive.level,
                percent: drive.percent.clone(),
                free: drive.free.clone(),
                transfer,
                transfer_short,
                idle: drive.idle,
                on_cursor: self.state.drive_focus() == Some(position),
                bar: self.drive_bar,
                on_press: MonitorMessage::OpenDrive(drive.mount.clone()),
            },
            self.ctx.palette,
        )
    }

    fn drives(&self) -> Option<Page<'a>> {
        let (state, lang, palette) = (self.state, self.ctx.lang, self.ctx.palette);
        if state.head.drives.is_empty() {
            return None;
        }
        let mut title = row![
            page_heading(lang.text(Msg::MonitorDrives), palette),
            Space::new().width(Length::Fill),
        ]
        .align_y(Vertical::Center);
        let home = state
            .home_drive_position()
            .and_then(|position| state.head.drives.get(position));
        if let Some(drive) = home {
            let tone = if drive.level == MeterLevel::Normal {
                Tone::Secondary
            } else {
                Tone::Warning
            };
            let label = lang.text(Msg::MonitorSpaceButton);
            let press = Some(MonitorMessage::OpenSpace);
            let button = if state.space.key.is_empty() {
                kit::button(label, press, tone, palette)
            } else {
                kit::key_button(label, &state.space.key, press, tone, palette)
            };
            title = title.push(kit::tooltip(
                button,
                lang.text(Msg::MonitorSpaceTip),
                iced::widget::tooltip::Position::Top,
                palette,
            ));
        }
        let mut block = column![title].spacing(spacing::XS);
        for (position, drive) in state.head.drives.iter().enumerate() {
            block = block.push(self.drive(position, drive));
        }
        Some(block.into())
    }
}

fn side<'a>(state: &'a State, ctx: ViewCtx<'a>, room: Size) -> Side<'a> {
    Side {
        state,
        ctx,
        narrow: room.width < NARROW_BELOW,
        short: room.height < SHORT_BELOW,
        one_axis: room.height < SHORT_BELOW,
        drive_bar: match room.width {
            width if width < NO_DRIVE_BAR_BELOW => DriveBar::Hidden,
            width if width < SHORT_DRIVE_BAR_BELOW => DriveBar::Short,
            _ => DriveBar::Long,
        },
    }
}

fn surface<'a>(content: Page<'a>, room: Size, ctx: ViewCtx<'a>) -> Page<'a> {
    container(content)
        .padding(Padding::new(spacing::PAGE_INSET))
        .width(room.width)
        .height(room.height)
        .clip(true)
        .style(theme::root(ctx.palette))
        .into()
}

/// What the side pane needs beside the graphs themselves.
fn height_around(graphs: usize, drives: usize) -> f32 {
    let heads = graphs as f32 * HEAD_HEIGHT;
    let gaps = (2.0 * graphs as f32 - 1.0) * spacing::M;
    let drive_list = if drives == 0 {
        0.0
    } else {
        size::BUTTON + drives as f32 * (size::ROW + spacing::XS) + spacing::M
    };
    2.0 * spacing::PAGE_INSET + heads + gaps + drive_list
}

/// The pressure has the smallest share of the height; without room for it the memory says it.
fn has_room_for_pressure(height: f32, drives: usize) -> bool {
    let shares: u16 = GRAPH_SHARES.iter().sum();
    let [_, pressure, ..] = GRAPH_SHARES;
    let free = height - height_around(GRAPH_SHARES.len(), drives);
    free * f32::from(pressure) / f32::from(shares) >= PRESSURE_MIN
}

pub fn side_band<'a>(state: &'a State, ctx: ViewCtx<'a>, room: Size) -> Page<'a> {
    let mut side = side(state, ctx, room);
    side.short |= !has_room_for_pressure(room.height, state.head.drives.len());
    let graphs = side.graphs();
    let drives = side.drives();
    let fixed = height_around(graphs.len(), state.head.drives.len());
    // Too low even for the smallest graphs: they scroll, the drives stay.
    let scrolls = (room.height - fixed) / (graphs.len() as f32) < GRAPH_MIN;
    let mut stack = column![].spacing(spacing::M);
    for (head, plot, share) in graphs {
        let height = if scrolls {
            Length::Fixed(GRAPH_MIN)
        } else {
            Length::FillPortion(share)
        };
        stack = stack.push(head).push(container(plot).height(height));
    }
    let body: Page<'a> = if scrolls {
        page_scroll_floating(SCROLL_ID, stack.into(), Padding::ZERO)
    } else {
        stack.into()
    };
    let mut content = column![container(body).height(Length::Fill)].spacing(spacing::M);
    if let Some(list) = drives {
        content = content.push(list);
    }
    surface(content.into(), room, ctx)
}

/// App Store: no programs, so the graphs take the whole page in two halves.
pub fn store_body<'a>(state: &'a State, ctx: ViewCtx<'a>, room: Size) -> Page<'a> {
    let half = Size::new(room.width / 2.0, room.height);
    let mut left = side(state, ctx, half);
    // Two columns, so the last graph is not under both.
    left.one_axis = false;
    let mut memory_and_network = column![].spacing(spacing::M);
    let mut graphs = left.graphs();
    let disk = graphs.pop();
    for (head, plot, share) in graphs {
        memory_and_network = memory_and_network
            .push(head)
            .push(container(plot).height(Length::FillPortion(share)));
    }
    let mut disk_and_drives = column![].spacing(spacing::M);
    if let Some((head, plot, _)) = disk {
        disk_and_drives = disk_and_drives
            .push(head)
            .push(container(plot).height(Length::Fill));
    }
    if let Some(drives) = left.drives() {
        disk_and_drives = disk_and_drives.push(drives);
    }
    disk_and_drives = disk_and_drives.push(page_line(
        ctx.lang.text(Msg::MonitorNoProgramsInStore),
        font_size::BODY,
        ctx.palette.dim_text,
    ));
    row![
        surface(memory_and_network.into(), half, ctx),
        surface(disk_and_drives.into(), half, ctx),
    ]
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pressure_leaves_a_pane_that_would_only_hold_its_times() {
        assert!(has_room_for_pressure(780.0, 3));
        assert!(!has_room_for_pressure(560.0, 5));
        assert!(!has_room_for_pressure(560.0, 3));
    }
}

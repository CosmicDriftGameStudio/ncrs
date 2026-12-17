//! Draws the queue: the running job with its progress, the waiting ones below.

use std::path::{Path, PathBuf};

use iced::widget::{column, row, Space};
use iced::{Element, Size};

use ncrs_core::TransferKind;
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::format;
use ncrs_ui_kit::frame::{content_chars, DialogSize, Frame, PageHint};
use ncrs_ui_kit::kit::{self, cells_row, scroll_list, Columns, ListView, RowMarks, Tone};
use ncrs_ui_kit::layout::TAG_COLUMN_WIDTH;
use ncrs_ui_kit::palette::Palette;
use ncrs_ui_kit::theme::spacing;

use super::{QueueMessage, VISIBLE_ROWS};
use crate::message::OpsMessage;
use crate::state::{ArchiveWriteKind, Deletion, Ops};
use crate::waiting::Waiting;

const SIZE: DialogSize = DialogSize::ConfirmList;

/// What it works on, what it does, where to.
const PORTIONS: [u16; 3] = [5, 2, 5];

const KEYS: &[PageHint] = &[
    PageHint {
        key: "\u{2191} \u{2193}",
        verb: Msg::QueueHintSelect,
    },
    PageHint {
        key: "\u{21e7}\u{2191} \u{21e7}\u{2193}",
        verb: Msg::QueueHintShift,
    },
    PageHint {
        key: "\u{232b}",
        verb: Msg::QueueHintRemove,
    },
];

/// The keys while the queue is held after a failure: Continue comes first.
const KEYS_HELD: &[PageHint] = &[
    PageHint {
        key: "C",
        verb: Msg::QueueHintContinue,
    },
    PageHint {
        key: "\u{2191} \u{2193}",
        verb: Msg::QueueHintSelect,
    },
    PageHint {
        key: "\u{21e7}\u{2191} \u{21e7}\u{2193}",
        verb: Msg::QueueHintShift,
    },
    PageHint {
        key: "\u{232b}",
        verb: Msg::QueueHintRemove,
    },
];

/// The running job, as the status bar tells it.
#[derive(Debug, Clone, Copy)]
pub struct Running<'a> {
    pub label: &'a str,
    pub fraction: f32,
    /// "5.4 GB of 12.9 GB · 41 %", or how many of how many.
    pub detail: &'a str,
}

struct Job {
    name: String,
    action: &'static str,
    target: String,
}

fn send(message: QueueMessage) -> OpsMessage {
    OpsMessage::Queue(message)
}

/// "film.mkv", or "film.mkv and 2 more".
pub fn names(paths: &[PathBuf], lang: Language) -> String {
    let first = paths
        .first()
        .and_then(|path| path.file_name())
        .map(|name| format::shown_name(&name.to_string_lossy()))
        .unwrap_or_default();
    match paths.len().saturating_sub(1) {
        0 => first,
        more => fill_template(
            lang.text(Msg::QueueNamesMore),
            &[("{name}", &first), ("{count}", &more.to_string())],
        ),
    }
}

fn transfer_action(kind: TransferKind) -> Msg {
    match kind {
        TransferKind::Copy => Msg::TransferTitleCopy,
        TransferKind::Move => Msg::TransferTitleMove,
    }
}

fn deletion_job(deletion: &Deletion, archive: Option<&Path>, home: &Path, lang: Language) -> Job {
    Job {
        name: names(&deletion.sources, lang),
        action: lang.text(if deletion.permanent || archive.is_some() {
            Msg::QueueDeleteForGood
        } else {
            Msg::QueueDelete
        }),
        target: archive
            .map(|path| format::home_relative(path, home))
            .unwrap_or_default(),
    }
}

fn waiting_job(waiting: &Waiting, home: &Path, lang: Language) -> Job {
    match waiting {
        Waiting::Transfer(item) => Job {
            name: names(&item.sources, lang),
            action: lang.text(transfer_action(item.kind)),
            target: format::home_relative(&item.target, home),
        },
        Waiting::Pack(request) => Job {
            name: names(&request.sources, lang),
            action: lang.text(Msg::QueuePack),
            target: format::home_relative(&request.archive, home),
        },
        Waiting::Extract { archives, .. } => Job {
            name: names(archives, lang),
            action: lang.text(Msg::QueueExtract),
            target: archives
                .first()
                .and_then(|archive| archive.parent())
                .map(|folder| format::home_relative(folder, home))
                .unwrap_or_default(),
        },
        Waiting::Delete {
            deletion, archive, ..
        } => deletion_job(deletion, archive.as_deref(), home, lang),
    }
}

/// The running job in the words of the list; `None` for the kinds that never
/// wait, which the status bar names.
fn running_job(ops: &Ops, home: &Path, lang: Language) -> Option<Job> {
    if let Some(transfer) = ops.transfer.as_ref() {
        return Some(Job {
            name: names(&transfer.sources, lang),
            action: lang.text(transfer_action(transfer.kind)),
            target: format::home_relative(&transfer.target, home),
        });
    }
    if let Some(write) = ops.archive_write.as_ref() {
        let action = match &write.what {
            ArchiveWriteKind::Pack { .. } => Msg::QueuePack,
            ArchiveWriteKind::CopyIn => Msg::TransferTitleCopy,
            // The archive itself stays, so its name must not stand beside "delete".
            ArchiveWriteKind::Delete => return None,
            ArchiveWriteKind::ExtractHere { .. } => Msg::QueueExtract,
        };
        return Some(Job {
            name: names(std::slice::from_ref(&write.archive), lang),
            action: lang.text(action),
            target: write
                .archive
                .parent()
                .map(|folder| format::home_relative(folder, home))
                .unwrap_or_default(),
        });
    }
    if let Some(deletion) = ops.deleting.as_ref() {
        return Some(deletion_job(deletion, None, home, lang));
    }
    ops.starting
        .as_ref()
        .map(|waiting| waiting_job(waiting, home, lang))
}

pub fn view<'a>(
    ops: &Ops,
    running: Option<Running<'_>>,
    window: Size,
    home: &Path,
    lang: Language,
    palette: &Palette,
) -> Option<Element<'a, OpsMessage>> {
    let mask = ops.queue_mask?;
    let columns = Columns {
        portions: &PORTIONS,
        line_chars: content_chars(
            SIZE,
            window,
            TAG_COLUMN_WIDTH + 2.0 * spacing::CELL_PADDING_X,
        ),
    };
    let job_row = |job: Job, place: usize| {
        cells_row(
            &columns,
            [job.name, job.action.to_owned(), job.target],
            RowMarks {
                highlighted: place == mask.cursor,
                tagged: false,
                panel_active: true,
            },
            send(QueueMessage::Select(place)),
            palette,
        )
    };

    let mut now = column![kit::dim(lang.text(Msg::QueueRunning), palette)].spacing(spacing::XS);
    let shown = running_job(ops, home, lang).or_else(|| {
        running.map(|job| Job {
            name: job.label.to_owned(),
            action: "",
            target: String::new(),
        })
    });
    let runs = shown.is_some();
    now = match shown {
        // As wide as the rows below, which leave the lane of their scroll bar free.
        Some(job) => now.push(row![job_row(job, 0), Space::new().width(kit::SCROLL_LANE)]),
        None => now.push(kit::dim(lang.text(Msg::QueueNothingRuns), palette)),
    };
    if let Some(job) = running {
        now = now
            .push(kit::progress_bar(job.fraction, palette))
            .push(kit::dim_line(job.detail.to_owned(), palette));
    }

    let count = ops.waiting.len();
    let mut later = column![kit::dim(lang.text(Msg::QueueWaiting), palette)].spacing(spacing::XS);
    if count == 0 {
        later = later.push(kit::dim(lang.text(Msg::QueueNothingWaits), palette));
    } else {
        let offset = mask.window.offset(count, VISIBLE_ROWS);
        let rows = ops
            .waiting
            .iter()
            .enumerate()
            .skip(offset)
            .take(VISIBLE_ROWS)
            .map(|(index, waiting)| job_row(waiting_job(waiting, home, lang), index + 1))
            .collect();
        let header = row![
            Space::new().width(spacing::CELL_PADDING_X + TAG_COLUMN_WIDTH),
            columns.header(
                &[
                    lang.text(Msg::QueueColumnName),
                    lang.text(Msg::QueueColumnAction),
                    lang.text(Msg::QueueColumnTarget),
                ],
                palette,
            ),
            Space::new().width(spacing::CELL_PADDING_X),
        ];
        later = later.push(scroll_list(
            header.into(),
            rows,
            ListView {
                len: count,
                visible: VISIBLE_ROWS,
                offset,
            },
            |delta| send(QueueMessage::Scrolled(delta)),
            palette,
        ));
    }

    let paused = ops.queue_is_paused();
    let on_waiting = mask.cursor > 0 && mask.cursor <= count;
    let button = |label: Msg, enabled: bool, message: QueueMessage| {
        kit::button(
            lang.text(label),
            enabled.then(|| send(message)),
            Tone::Secondary,
            palette,
        )
    };
    let (remove, can_remove) = if mask.cursor > 0 {
        (Msg::QueueRemove, on_waiting)
    } else {
        (Msg::QueueStop, runs && ops.starting.is_none())
    };
    let subtitle = fill_template(
        lang.text(Msg::JobQueued),
        &[("{count}", &count.to_string())],
    );
    Some(
        Frame::new(
            lang.text(Msg::QueueTitle),
            column![now, later].spacing(spacing::L),
            SIZE,
            window,
            lang,
            palette,
        )
        .subtitle(subtitle)
        .under_keys(if paused { KEYS_HELD } else { KEYS })
        .start_buttons(
            vec![
                button(
                    Msg::QueueEarlier,
                    on_waiting && mask.cursor > 1,
                    QueueMessage::Shift(-1),
                ),
                button(
                    Msg::QueueLater,
                    on_waiting && mask.cursor < count,
                    QueueMessage::Shift(1),
                ),
                button(remove, can_remove, QueueMessage::Remove),
            ]
            .into_iter()
            .chain(paused.then(|| button(Msg::QueueContinue, true, QueueMessage::Continue)))
            .collect(),
        )
        .buttons(vec![kit::enter_button(
            lang.text(Msg::DialogClose),
            Some(send(QueueMessage::Close)),
            Tone::Primary,
            palette,
        )])
        .on_close(send(QueueMessage::Close))
        .into_element(),
    )
}

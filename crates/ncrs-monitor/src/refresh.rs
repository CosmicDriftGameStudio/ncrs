//! Fills everything the view draws from the recording. The view itself works
//! nothing out and never takes the lock.

use std::sync::PoisonError;
use std::time::Duration;

use ncrs_config::system_monitor::{NetworkUnit, Playful, StatusStyle, Visibility};
use ncrs_ui_kit::history_graph::Column;
use ncrs_ui_kit::mini_history::columns_in;

use crate::ctx::Ctx;
use crate::head_data::{HeadData, HeadFacts};
use crate::history::{Metric, Window, KEPT_SECONDS};
use crate::layout::{Areas, SANDBOXED};
use crate::list_data::{Depth, ListData};
use crate::page::{RowKey, Span};
use crate::recorder::{Recorder, Recording};
use crate::state::{CursorBy, Failure, State};
use crate::status::{BADGE_SECONDS, BADGE_TRAIL_WIDTH};
use crate::verdict::VerdictTone;
use crate::view::{detail, list};

/// Over an hour or a day the sums and curves hardly move and cost the most.
const LONG_SPAN_EVERY: Duration = Duration::from_secs(10);
/// Measurements after which the page stops waiting for drives that hang.
const AWAITED_ROUNDS: u64 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// A new measurement may have arrived.
    Measured,
    /// Another time, span, view, order or filter.
    Looked,
    Resized,
    /// Other rows are in view, or another one is chosen.
    Rows,
}

/// Locks the recording once.
pub fn refresh(state: &mut State, ctx: &Ctx, why: Why) {
    let Some(shared) = state.recorder.as_ref().map(Recorder::shared) else {
        return;
    };
    let recording = shared.lock().unwrap_or_else(PoisonError::into_inner);
    // The other reasons do not fill everything: a round taken there would never be shown.
    if matches!(why, Why::Measured | Why::Looked) && recording.round > state.seen_round {
        state.take_measurement(&recording);
    } else if why == Why::Measured {
        return;
    }
    state.fill(&recording, ctx, why);
}

/// The highest moment of the last busy stretch that ended before `before`.
fn previous_peak(recording: &Recording, before: u64) -> Option<u64> {
    let history = &recording.history;
    // The whole recording: cut off at `before`, the rest of the same stretch would count again.
    let newest = history.newest()?;
    let kept = Window {
        from: newest.saturating_sub(KEPT_SECONDS),
        to: newest,
    };
    history
        .busy_spans(kept)
        .into_iter()
        .rev()
        .filter_map(|span| history.peak(Metric::Cpu, span))
        .map(|(at, _)| at)
        .find(|at| *at < before)
}

/// CPU and memory of the last minutes, in percent.
fn badge_trails(recording: &Recording) -> (Vec<Option<Column>>, Vec<Option<Column>>) {
    let Some(newest) = recording.history.newest() else {
        return (Vec::new(), Vec::new());
    };
    let window = Window {
        from: newest.saturating_sub(BADGE_SECONDS),
        to: newest,
    };
    let count = columns_in(BADGE_TRAIL_WIDTH);
    let cpu = recording.history.columns(Metric::Cpu, window, count);
    let total = recording
        .latest
        .as_ref()
        .and_then(|latest| latest.memory)
        .map_or(0, |memory| memory.total);
    let percent = 100.0 / total.max(1) as f32;
    let memory = recording
        .history
        .columns(Metric::Memory, window, count)
        .into_iter()
        .map(|column| {
            column.map(|bytes| Column {
                mean: bytes.mean * percent,
                peak: bytes.peak * percent,
            })
        })
        .collect();
    (cpu, memory)
}

fn has_every_value(recording: &Recording) -> bool {
    !recording.drives.is_empty()
        && recording.latest.as_ref().is_some_and(|latest| {
            latest.cpu.as_ref().is_some_and(|cpu| cpu.percent.is_some())
                && latest.tasks.iter().any(|task| task.cpu.is_some())
        })
}

impl State {
    /// For tests and pictures: stands in for the measuring thread, with `recording` as its
    /// newest round.
    pub fn show_recording(&mut self, mut recording: Recording, ctx: &Ctx) {
        let shared = self
            .recorder
            .get_or_insert_with(Recorder::detached)
            .shared();
        let mut held = shared.lock().unwrap_or_else(PoisonError::into_inner);
        recording.round = self.seen_round.max(held.round).saturating_add(1);
        *held = recording;
        drop(held);
        refresh(self, ctx, Why::Looked);
    }

    fn take_measurement(&mut self, recording: &Recording) {
        self.seen_round = recording.round;
        let is_complete = self.awaiting_since.is_some_and(|since| {
            recording.round >= since.saturating_add(AWAITED_ROUNDS)
                || recording.failure.is_some()
                || (recording.round > since && has_every_value(recording))
        });
        if is_complete {
            self.awaiting_since = None;
        }
        if self.settings.status_style == StatusStyle::Symbol {
            (self.cpu_trail, self.memory_trail) = badge_trails(recording);
        }
        if self.open && !recording.drives.is_empty() {
            self.drive_rows = Some(recording.drives.clone());
        }
        if let Some(reason) = &recording.failure {
            self.failure = Some(Failure::Measure(reason.clone()));
        } else if let Some(latest) = &recording.latest {
            self.snapshot = Some(latest.clone());
            // What came of an ending stays until the user moves on.
            if matches!(self.failure, Some(Failure::Measure(_))) {
                self.failure = None;
            }
        }
    }

    fn fill(&mut self, recording: &Recording, ctx: &Ctx, why: Why) {
        if !self.open {
            return;
        }
        let now = ctx.unix_now;
        if std::mem::take(&mut self.seeks_peak) {
            self.looking.at =
                previous_peak(recording, self.looking.at.unwrap_or(now)).or(self.looking.at);
        }
        if let (Some(at), Some(oldest)) = (self.looking.at, recording.history.oldest()) {
            self.looking.at = Some(at.max(oldest));
        }
        let areas = Areas::of(self, ctx.window_size, ctx.panes);
        if why != Why::Rows {
            let facts = HeadFacts {
                own_copy_rate: ctx.own_copy_rate,
                drive_warn_from: self.space.warn_from_percent,
                warn_drives: self.space.warn_drives.clone(),
                home: self.space.home.clone(),
                bits: self.settings.network_unit == NetworkUnit::Bits,
                show_system_volumes: self.settings.system_volumes == Visibility::Show,
                sandboxed: SANDBOXED,
                playful: self.settings.playful == Playful::On,
            };
            self.head = HeadData::collect(
                recording,
                &self.looking,
                areas.head_room(),
                &facts,
                now,
                ctx.lang,
            );
            if self.looking.at.is_none() {
                let since_open = self
                    .opened_at
                    .map_or(0, |at| ctx.now.saturating_duration_since(at).as_secs());
                self.head.cpu.walk = self
                    .walk_clock
                    .tick(now, since_open, ctx.now, &self.head.cpu.up.columns)
                    .filter(|_| facts.playful);
            }
        }
        if why == Why::Measured
            && self.looking.span != Span::TenMinutes
            && self
                .full_at
                .is_some_and(|at| ctx.now.saturating_duration_since(at) < LONG_SPAN_EVERY)
        {
            return;
        }
        let visible = areas.visible_rows();
        if matches!(why, Why::Measured | Why::Looked) {
            self.list = ListData::collect(recording, &self.looking, &self.filter, now, ctx.lang);
            self.full_at = Some(ctx.now);
            self.follow_selection(visible);
            // The tree starts with the marked group open and every other closed.
            if self.looking.is_tree() && self.looking.unfolded.is_none() && self.selected.is_some()
            {
                let marked = match &self.selected {
                    Some(RowKey::Program(key)) => Some(key.clone()),
                    _ => None,
                };
                self.looking.unfolded = Some(marked.into_iter().collect());
                self.list =
                    ListData::collect(recording, &self.looking, &self.filter, now, ctx.lang);
                self.follow_selection(visible);
            }
        }
        self.list.name_copy(self.head.copy_per_second);
        let first = self.window.offset(self.list.rows.len(), visible);
        let columns = list::trail_columns(areas.list().width, &self.looking);
        self.list.fill_trails(
            recording,
            &self.looking,
            first..first.saturating_add(visible),
            columns,
            now,
        );
        self.list.detail_of(
            recording,
            &self.looking,
            self.selected.as_ref(),
            detail::curve_columns(areas.detail().width),
            now,
        );
    }

    /// A cursor nobody placed goes to the program the sentence above names.
    fn place_cursor(&mut self, visible: usize) -> bool {
        let verdict = &self.head.verdict;
        if self.cursor_by != CursorBy::Nobody
            || self.list.rows.is_empty()
            || verdict.tone == VerdictTone::Resting
        {
            return false;
        }
        let named = self.list.rows.iter().position(|row| {
            row.depth == Depth::Program
                && verdict.program_sorts.contains(&self.looking.sort)
                && verdict.program.as_ref() == Some(&row.name)
        });
        let Some(row) = named else {
            self.cursor_by = CursorBy::Top;
            return false;
        };
        self.cursor_by = CursorBy::Verdict;
        self.select_row(row);
        self.window
            .ensure_visible(self.cursor_index, self.list.rows.len(), visible);
        true
    }

    /// The cursor goes with its row when the order changes. A cursor on top
    /// stays there; a row that is gone leaves it where it was.
    fn follow_selection(&mut self, visible: usize) {
        if self.place_cursor(visible) {
            return;
        }
        let moved = matches!(self.cursor_by, CursorBy::Verdict | CursorBy::User)
            || self.last_navigation.is_some()
            || self.cursor_index != 0;
        let index = if moved {
            self.selected
                .as_ref()
                .and_then(|key| self.list.rows.iter().position(|row| row.key == *key))
                .unwrap_or(self.cursor_index)
        } else {
            0
        };
        let before = self.cursor_index;
        self.select_row(index);
        if moved && self.cursor_index != before {
            self.window
                .ensure_visible(self.cursor_index, self.list.rows.len(), visible);
        }
    }

    /// Puts the cursor on `row`, or on the last one when the list is shorter.
    pub fn select_row(&mut self, row: usize) {
        self.cursor_index = row.min(self.list.rows.len().saturating_sub(1));
        self.selected = self
            .list
            .rows
            .get(self.cursor_index)
            .map(|chosen| chosen.key.clone());
    }
}

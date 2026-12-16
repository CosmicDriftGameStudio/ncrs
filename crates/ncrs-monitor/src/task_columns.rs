//! Which columns of the task table a width has room for.

use iced::Length;
use ncrs_ui_kit::theme::spacing;

use crate::tasks::TaskColumn;

const NUMBER_WIDTH: f32 = 64.0;
/// `120:17:43`, what a task that has run for days has used.
const TIME_WIDTH: f32 = 76.0;
const NAME_WIDTH: f32 = 100.0;
const STATUS_WIDTH: f32 = 28.0;
/// What the name of a program needs.
const COMMAND_MIN: f32 = 90.0;
/// Below this only the first folders of a command are left of it.
pub const PATH_READS_FROM: f32 = 160.0;

pub const FILTER_WIDTH: f32 = 240.0;
/// From here the line above the table holds the counts beside the heading and the filter.
pub const HEAD_WITH_COUNTS_FROM: f32 = 460.0;

/// The first to go where the room is short. The command names the task and the
/// processor share is what the page is about: both stay.
const DROPPED_FIRST: [TaskColumn; 6] = [
    TaskColumn::Status,
    TaskColumn::User,
    TaskColumn::Time,
    TaskColumn::Pid,
    TaskColumn::Memory,
    TaskColumn::Resident,
];

const fn least_width(column: TaskColumn) -> f32 {
    match column {
        TaskColumn::Cpu | TaskColumn::Memory | TaskColumn::Resident | TaskColumn::Pid => {
            NUMBER_WIDTH
        }
        TaskColumn::Time => TIME_WIDTH,
        TaskColumn::User => NAME_WIDTH,
        TaskColumn::Status => STATUS_WIDTH,
        TaskColumn::Command => COMMAND_MIN,
    }
}

pub fn column_width(column: TaskColumn) -> Length {
    match column {
        TaskColumn::Command => Length::Fill,
        _ => Length::Fixed(least_width(column)),
    }
}

fn needed_width(columns: &[TaskColumn]) -> f32 {
    let gaps = columns.len().saturating_sub(1) as f32 * spacing::M;
    2.0 * spacing::L + gaps + columns.iter().copied().map(least_width).sum::<f32>()
}

/// What a table of `width` pixels leaves for the command beside the other columns.
pub fn command_room(width: f32, columns: &[TaskColumn]) -> f32 {
    width - needed_width(columns) + COMMAND_MIN
}

/// The columns a table of `width` pixels shows; the one it is sorted by stays.
pub fn columns_that_fit(width: f32, sorted_by: TaskColumn) -> Vec<TaskColumn> {
    let mut columns = TaskColumn::ALL.to_vec();
    for dropped in DROPPED_FIRST {
        if needed_width(&columns) <= width {
            break;
        }
        if dropped != sorted_by {
            columns.retain(|column| *column != dropped);
        }
    }
    columns
}

#[cfg(test)]
mod tests {
    use ncrs_ui_kit::theme::size;

    use super::*;

    #[test]
    fn the_narrowest_pane_still_names_the_task() {
        let width = size::MIDDLE_MIN_COLUMNS - 2.0 * spacing::PAGE_INSET;

        let columns = columns_that_fit(width, TaskColumn::Cpu);

        assert_eq!(
            columns,
            [TaskColumn::Cpu, TaskColumn::Resident, TaskColumn::Command]
        );
        assert!(needed_width(&columns) <= width);
    }

    #[test]
    fn a_wide_table_shows_every_column() {
        assert_eq!(columns_that_fit(900.0, TaskColumn::Cpu), TaskColumn::ALL);
    }

    #[test]
    fn the_column_the_table_is_sorted_by_stays() {
        let columns = columns_that_fit(272.0, TaskColumn::Time);

        assert!(columns.contains(&TaskColumn::Time));
        assert!(columns.contains(&TaskColumn::Command));
        assert!(needed_width(&columns) <= 272.0);
    }
}

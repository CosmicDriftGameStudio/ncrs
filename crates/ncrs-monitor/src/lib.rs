//! The System page: CPU, memory, drives, network, sensors and the tasks of this
//! computer, and the short text of the badge in the status bar. Only `sampler`
//! knows where the numbers come from.

mod action;
mod ctx;
mod drives;
mod gate;
mod history;
mod keys;
mod kill;
mod layout;
mod message;
mod panes;
mod program_history;
mod programs;
mod recorder;
mod sampler;
mod snapshot;
mod space_hint;
mod state;
mod status;
mod task_columns;
mod tasks;
mod units;
mod update;
mod view;

pub use action::Action;
pub use ctx::{Ctx, ViewCtx};
pub use drives::{DriveDepth, DriveProbe};
pub use history::{History, Metric, Sample, Window, KEPT_SECONDS};
pub use keys::{monitor_key, KeyFacts, MonitorKey};
pub use layout::visible_rows;
pub use message::MonitorMessage;
pub use panes::{SavedPanes, Split};
pub use program_history::{Growth, ProcessTrails, ProgramHistory, Totals, UseMetric};
pub use programs::{group_programs, Program, ProgramFacts, ProgramUse, ServiceNote};
pub use recorder::{Pace, Recorder, Recording};
pub use snapshot::{
    CpuInfo, DiskRate, DriveRow, HostInfo, LoadInfo, NetworkRow, SensorRow, Snapshot, TaskCounts,
    TaskRow, TaskStatus, Usage,
};
pub use space_hint::{
    disk_hint, home_disk_hint, load_stamp, measure_home, save_stamp, stamp_file_beside, DiskHint,
    HintStamp,
};
pub use state::{SpaceFacts, State, KILL_OFFERED};
pub use status::status_text;
pub use tasks::TaskColumn;
pub use update::{tick_every, update};
pub use view::{dialog_view, menu_view, view, FILTER_ID};

#[cfg(test)]
mod tests;

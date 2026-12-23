//! The System page: CPU, memory, drives, network, sensors and the tasks of this
//! computer, and the short text of the badge in the status bar. Only `sampler`
//! knows where the numbers come from.

mod action;
mod commands;
mod copying;
mod ctx;
mod drives;
mod ending;
mod gate;
mod head_data;
mod history;
mod keys;
mod layout;
mod list_data;
mod message;
mod page;
mod panes;
mod process_trails;
mod program_history;
mod programs;
mod recorder;
mod refresh;
#[cfg(any(test, feature = "test-support"))]
pub mod sample_day;
mod sampler;
mod snapshot;
mod space_hint;
mod state;
mod status;
mod units;
mod update;
mod verdict;
mod view;
mod wording;

pub use action::Action;
pub use commands::{commands, message_of_command};
pub use ctx::{Ctx, ViewCtx};
pub use drives::{DriveDepth, DriveProbe};
pub use ending::{EndFailure, EndForce, Ended};
pub use history::{History, Metric, Sample, Window, KEPT_SECONDS};
pub use keys::{monitor_key, KeyFacts, MonitorKey};
pub use message::MonitorMessage;
pub use page::{ListKind, Looking, RowKey, SortKey, Span};
pub use panes::{SavedPanes, Split};
pub use process_trails::ProcessTrails;
pub use program_history::{Growth, ProgramHistory, Totals, UseMetric};
pub use programs::{group_programs, Program, ProgramFacts, ProgramUse, ServiceNote};
pub use recorder::{Pace, Recorder, Recording};
pub use snapshot::{
    CpuInfo, DiskRate, DriveBusy, DriveRow, HostInfo, LoadInfo, NetworkRow, SensorRow, Snapshot,
    TaskRow, Usage,
};
pub use space_hint::{
    disk_hint, home_disk_hint, load_stamp, measure_home, save_stamp, stamp_file_beside, DiskHint,
    HintStamp,
};
pub use state::{SpaceFacts, State};
pub use status::{status_parts, StatusPart, BADGE_TRAIL_WIDTH};
pub use update::{tick_every, update};
pub use view::{dialog_view, menu_view, view, FILTER_ID};

#[cfg(test)]
mod tests;

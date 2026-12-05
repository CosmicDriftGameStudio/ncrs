//! What the Usage page remembers: the sums of the log for each period it
//! offers, read when the page is opened, and the period shown.

use ncrs_ai::UsageSummary;

use crate::settings::SettingsState;

/// The periods of the page, in days.
pub const USAGE_PERIODS: [u32; 3] = [7, 30, 90];
pub const DEFAULT_USAGE_DAYS: u32 = 30;

impl SettingsState {
    /// Moves the selected day one step; the first step lands on the newest
    /// day going back and on the oldest going forward.
    pub fn select_usage_day(&mut self, step: i32) {
        let days = self.usage_summary().map_or(0, |summary| summary.days.len());
        if days == 0 {
            return;
        }
        let last = days - 1;
        self.usage_day = Some(match (self.usage_day, step < 0) {
            (None, true) => last,
            (None, false) => 0,
            (Some(day), true) => day.saturating_sub(1),
            (Some(day), false) => (day + 1).min(last),
        });
    }

    /// The sums for the period shown; none until the log was read.
    pub fn usage_summary(&self) -> Option<&UsageSummary> {
        self.usage
            .as_ref()?
            .iter()
            .find(|(days, _)| *days == self.usage_days)
            .map(|(_, summary)| summary)
    }
}

//! How fast a running transfer goes and when it will be done, smoothed so the
//! figures do not jump with every file.

use std::time::{Duration, Instant};

use ncrs_fs::transfer::Tick;

/// Nothing is said about speed before the transfer has run this long.
const WARM_UP: Duration = Duration::from_secs(2);

/// Samples closer together than this are folded into the next one.
const MIN_STEP: Duration = Duration::from_millis(250);

/// How much of a new sample goes into the smoothed rate.
const WEIGHT: f64 = 0.3;

/// Below this many seconds left the dialog says "almost done" instead of a number.
pub const ALMOST_DONE_SECONDS: u64 = 5;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pace {
    started: Instant,
    last_at: Instant,
    last_bytes: u64,
    /// Bytes per second, smoothed.
    rate: Option<f64>,
}

impl Default for Pace {
    fn default() -> Self {
        Self::start(Instant::now())
    }
}

/// How far the running job has got: a transfer in all its rows, or the write of
/// an archive.
#[derive(Debug, Default)]
pub struct Meter {
    /// The latest tick of the row that runs.
    pub tick: Tick,
    pub pace: Pace,
    /// Bytes of the rows that are done.
    pub bytes_before: u64,
}

impl Meter {
    /// How many bytes are written, in all rows.
    pub fn bytes_done(&self) -> u64 {
        self.bytes_before + self.tick.bytes_done
    }

    pub fn note(&mut self, tick: &Tick, now: Instant) {
        self.tick = tick.clone();
        self.pace.observe(self.bytes_done(), now);
    }

    pub fn row_is_done(&mut self) {
        self.bytes_before += std::mem::take(&mut self.tick.bytes_done);
    }
}

impl Pace {
    pub const fn start(now: Instant) -> Self {
        Self {
            started: now,
            last_at: now,
            last_bytes: 0,
            rate: None,
        }
    }

    /// Takes in how many bytes are done at `now`, in all rows so far.
    pub fn observe(&mut self, bytes_done: u64, now: Instant) {
        let step = now.saturating_duration_since(self.last_at);
        if step < MIN_STEP {
            return;
        }
        let moved = bytes_done.saturating_sub(self.last_bytes) as f64;
        let sample = moved / step.as_secs_f64();
        self.rate = Some(
            self.rate
                .map_or(sample, |before| before + WEIGHT * (sample - before)),
        );
        self.last_at = now;
        self.last_bytes = bytes_done;
    }

    /// Bytes per second, once the transfer has warmed up.
    pub fn bytes_per_second(&self) -> Option<u64> {
        let warm = self.last_at.saturating_duration_since(self.started) >= WARM_UP;
        self.rate
            .filter(|rate| warm && *rate >= 1.0)
            .map(|rate| rate as u64)
    }

    /// Whole seconds left for `remaining` bytes, once there is a speed.
    pub fn seconds_left(&self, remaining: u64) -> Option<u64> {
        let rate = self.bytes_per_second()?;
        Some(remaining.div_ceil(rate))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(start: Instant, millis: u64) -> Instant {
        start + Duration::from_millis(millis)
    }

    #[test]
    fn nothing_is_said_before_the_warm_up() {
        let start = Instant::now();
        let mut pace = Pace::start(start);
        pace.observe(10_000_000, after(start, 1_000));
        assert_eq!(pace.bytes_per_second(), None);
        assert_eq!(pace.seconds_left(1_000), None);
    }

    #[test]
    fn a_steady_transfer_gives_its_speed_and_the_time_left() {
        let start = Instant::now();
        let mut pace = Pace::start(start);
        for second in 1..=3 {
            pace.observe(second * 10_000_000, after(start, second * 1_000));
        }
        assert_eq!(pace.bytes_per_second(), Some(10_000_000));
        assert_eq!(pace.seconds_left(250_000_000), Some(25));
    }

    #[test]
    fn one_slow_stretch_moves_the_figure_only_a_little() {
        let start = Instant::now();
        let mut pace = Pace::start(start);
        for second in 1..=3 {
            pace.observe(second * 10_000_000, after(start, second * 1_000));
        }
        pace.observe(31_000_000, after(start, 4_000));
        let rate = pace.bytes_per_second().unwrap();
        assert!(rate > 6_000_000 && rate < 10_000_000, "{rate}");
    }

    #[test]
    fn samples_too_close_together_are_folded_into_the_next() {
        let start = Instant::now();
        let mut pace = Pace::start(start);
        pace.observe(5, after(start, 10));
        assert_eq!(pace.rate, None);
    }
}

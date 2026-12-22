//! Cheap timing probes: how often a piece of the plugin runs and how long it takes, so a drop in frame rate can be
//! traced to the part that causes it instead of guessed at.
//!
//! A [`Probe`] is a handful of atomic counters, shared by every thread that runs the code it measures; recording is
//! a few relaxed atomic operations and never blocks. The plugin reads each probe once a minute with [`Probe::take`]
//! (which starts it over) and writes the [`Summary`] to the log.

use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// A call that takes longer than this counts as slow: at 60 fps a whole frame lasts 16.7 ms, so a millisecond spent
/// inside a game thread is already a visible share of it.
pub const SLOW: Duration = Duration::from_millis(1);

#[derive(Debug, Default)]
pub struct Probe {
    count: AtomicU64,
    total_ns: AtomicU64,
    max_ns: AtomicU64,
    slow: AtomicU64,
}

/// What a probe recorded since it was last taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Summary {
    pub count: u64,
    pub total_ns: u64,
    pub max_ns: u64,
    /// Calls longer than [`SLOW`].
    pub slow: u64,
}

impl Probe {
    pub const fn new() -> Probe {
        Probe {
            count: AtomicU64::new(0),
            total_ns: AtomicU64::new(0),
            max_ns: AtomicU64::new(0),
            slow: AtomicU64::new(0),
        }
    }

    pub fn record(&self, took: Duration) {
        let ns = u64::try_from(took.as_nanos()).unwrap_or(u64::MAX);
        self.count.fetch_add(1, Ordering::Relaxed);
        self.total_ns.fetch_add(ns, Ordering::Relaxed);
        self.max_ns.fetch_max(ns, Ordering::Relaxed);
        if took > SLOW {
            self.slow.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Times the code until the returned guard is dropped.
    #[must_use = "the call is timed until this is dropped"]
    pub fn time(&self) -> Timer<'_> {
        Timer { probe: self, start: Instant::now() }
    }

    /// What was recorded since the last `take`, starting over.
    pub fn take(&self) -> Summary {
        Summary {
            count: self.count.swap(0, Ordering::Relaxed),
            total_ns: self.total_ns.swap(0, Ordering::Relaxed),
            max_ns: self.max_ns.swap(0, Ordering::Relaxed),
            slow: self.slow.swap(0, Ordering::Relaxed),
        }
    }
}

pub struct Timer<'a> {
    probe: &'a Probe,
    start: Instant,
}

impl Drop for Timer<'_> {
    fn drop(&mut self) {
        self.probe.record(self.start.elapsed());
    }
}

impl Summary {
    pub fn avg_us(&self) -> f64 {
        if self.count == 0 {
            0.0
        } else {
            self.total_ns as f64 / self.count as f64 / 1000.0
        }
    }

    /// Time spent in the probe, in ms, over everything recorded.
    pub fn total_ms(&self) -> f64 {
        self.total_ns as f64 / 1e6
    }
}

/// `3600 calls, avg 4.2 us, max 0.31 ms, 0 slow, 15.1 ms in all`; `none` when nothing ran.
impl fmt::Display for Summary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.count == 0 {
            return f.write_str("none");
        }
        write!(
            f,
            "{} calls, avg {:.1} us, max {:.2} ms, {} slow, {:.1} ms in all",
            self.count,
            self.avg_us(),
            self.max_ns as f64 / 1e6,
            self.slow,
            self.total_ms()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_count_total_max_and_slow_calls() {
        let p = Probe::new();
        p.record(Duration::from_micros(10));
        p.record(Duration::from_micros(30));
        p.record(Duration::from_millis(2));
        let s = p.take();
        assert_eq!(s.count, 3);
        assert_eq!(s.total_ns, 10_000 + 30_000 + 2_000_000);
        assert_eq!(s.max_ns, 2_000_000);
        assert_eq!(s.slow, 1, "only the 2 ms call is slow");
        assert!((s.avg_us() - 680.0).abs() < 1e-6);
    }

    #[test]
    fn take_starts_over() {
        let p = Probe::new();
        p.record(Duration::from_millis(5));
        assert_eq!(p.take().count, 1);
        assert_eq!(p.take(), Summary::default());
    }

    #[test]
    fn the_timer_records_when_dropped() {
        let p = Probe::new();
        {
            let _t = p.time();
            std::thread::sleep(Duration::from_millis(2));
        }
        let s = p.take();
        assert_eq!(s.count, 1);
        assert!(s.max_ns >= 2_000_000);
    }

    #[test]
    fn summary_reads_well_in_a_log() {
        assert_eq!(Summary::default().to_string(), "none");
        let s = Summary { count: 4, total_ns: 8_000, max_ns: 3_500, slow: 0 };
        assert_eq!(s.to_string(), "4 calls, avg 2.0 us, max 0.00 ms, 0 slow, 0.0 ms in all");
    }
}

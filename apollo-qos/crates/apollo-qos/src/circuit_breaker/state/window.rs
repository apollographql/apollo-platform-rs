//! Fixed-capacity sliding window of recent call outcomes.

use std::num::NonZeroU32;

use tokio::time::Instant;

/// Records the most recent `capacity` call outcomes, evicting the oldest as new ones arrive.
///
/// The failure rate is therefore always measured over current behaviour rather than over the
/// lifetime of the process: a service that served millions of successful requests before
/// degrading still trips once the recent window is dominated by failures.
pub(super) struct SlidingWindow {
    /// `true` marks a failure. Allocated once; never resized.
    outcomes: Box<[bool]>,
    /// Index the next outcome is written to, and — once full — of the oldest outcome.
    head: usize,
    /// Outcomes recorded so far, saturating at capacity.
    len: u32,
    /// Failures among the recorded outcomes.
    failures: u32,
}

impl SlidingWindow {
    pub(super) fn new(capacity: NonZeroU32) -> Self {
        Self {
            outcomes: vec![false; capacity.get() as usize].into_boxed_slice(),
            head: 0,
            len: 0,
            failures: 0,
        }
    }

    /// Record one outcome, evicting the oldest once the window is full.
    pub(super) fn record(&mut self, _now: Instant, failure: bool) {
        if self.len == self.capacity() {
            if self.outcomes[self.head] {
                self.failures -= 1;
            }
        } else {
            self.len += 1;
        }

        self.outcomes[self.head] = failure;
        if failure {
            self.failures += 1;
        }
        self.head = (self.head + 1) % self.outcomes.len();
    }

    /// Discard every recorded outcome.
    pub(super) fn clear(&mut self) {
        self.head = 0;
        self.len = 0;
        self.failures = 0;
    }

    pub(super) fn len(&self) -> u32 {
        self.len
    }

    /// Fraction of recorded outcomes that were failures, or `0.0` when empty.
    pub(super) fn failure_rate(&self) -> f64 {
        if self.len == 0 {
            return 0.0;
        }
        f64::from(self.failures) / f64::from(self.len)
    }

    fn capacity(&self) -> u32 {
        // The slice was built from a `NonZeroU32`, so its length always fits.
        self.outcomes.len() as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(capacity: u32) -> SlidingWindow {
        SlidingWindow::new(NonZeroU32::new(capacity).expect("non-zero capacity"))
    }

    #[test]
    fn empty_window_reports_zero_rate() {
        let w = window(4);
        assert_eq!(w.len(), 0);
        assert_eq!(w.failure_rate(), 0.0);
    }

    #[test]
    fn tracks_rate_while_filling() {
        let mut w = window(4);
        w.record(Instant::now(), true);
        w.record(Instant::now(), false);
        assert_eq!(w.len(), 2);
        assert_eq!(w.failure_rate(), 0.5);
    }

    #[test]
    fn evicts_oldest_outcome_once_full() {
        let mut w = window(3);
        w.record(Instant::now(), true);
        w.record(Instant::now(), true);
        w.record(Instant::now(), true);
        assert_eq!(w.failure_rate(), 1.0);

        // Each success evicts one of the original failures.
        w.record(Instant::now(), false);
        assert_eq!(w.len(), 3, "length is capped at capacity");
        assert!((w.failure_rate() - 2.0 / 3.0).abs() < f64::EPSILON);

        w.record(Instant::now(), false);
        w.record(Instant::now(), false);
        assert_eq!(w.failure_rate(), 0.0, "every failure has aged out");
    }

    #[test]
    fn wraps_around_repeatedly() {
        let mut w = window(2);
        for _ in 0..100 {
            w.record(Instant::now(), true);
            w.record(Instant::now(), false);
        }
        assert_eq!(w.len(), 2);
        assert_eq!(w.failure_rate(), 0.5);
    }

    #[test]
    fn clear_discards_history() {
        let mut w = window(4);
        w.record(Instant::now(), true);
        w.record(Instant::now(), true);
        w.clear();
        assert_eq!(w.len(), 0);
        assert_eq!(w.failure_rate(), 0.0);
    }
}

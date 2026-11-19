//! Fixed-capacity sliding window of recent call outcomes.

use std::num::NonZeroU32;
use std::time::Duration;

use tokio::time::Instant;

/// Records the most recent `capacity` call outcomes, evicting the oldest as new ones arrive.
///
/// The failure rate is therefore always measured over current behaviour rather than over the
/// lifetime of the process: a service that served millions of successful requests before
/// degrading still trips once the recent window is dominated by failures.
///
/// With a maximum age, every [`record`](Self::record) first drops the outcomes at least that
/// old, so the window also forgets a quiet dependency's past.
pub(super) struct SlidingWindow {
    /// `true` marks a failure. Allocated once; never resized.
    outcomes: Box<[bool]>,
    /// Index the next outcome is written to, and — once full — of the oldest outcome.
    head: usize,
    /// Outcomes recorded so far, saturating at capacity.
    len: u32,
    /// Failures among the recorded outcomes.
    failures: u32,
    /// When each outcome was recorded; present only while outcomes have a maximum age.
    ages: Option<Ages>,
}

/// The maximum age, and the time each outcome in the window was recorded.
struct Ages {
    max_age: Duration,
    /// Milliseconds after `base`, parallel to `outcomes`: 4 bytes a slot rather than the 16 an
    /// `Instant` takes. Non-decreasing from the oldest outcome to the newest.
    recorded: Box<[u32]>,
    /// Set whenever the window holds outcomes; reset when an outcome finds it empty.
    base: Option<Instant>,
}

/// How far past `base` the newest outcome may be before the stamps are shifted down. Half of
/// `u32::MAX` milliseconds is about 25 days, far past the 24 h an outcome can be kept.
const REBASE_AFTER_MILLIS: u64 = u32::MAX as u64 / 2;

impl SlidingWindow {
    pub(super) fn new(capacity: NonZeroU32, max_age: Option<Duration>) -> Self {
        let outcomes = vec![false; capacity.get() as usize].into_boxed_slice();
        Self {
            ages: max_age.map(|max_age| Ages::new(max_age, outcomes.len())),
            outcomes,
            head: 0,
            len: 0,
            failures: 0,
        }
    }

    pub(super) fn max_age(&self) -> Option<Duration> {
        self.ages.as_ref().map(|ages| ages.max_age)
    }

    /// Record one outcome at `now`, first dropping every outcome at least the maximum age old,
    /// then evicting the oldest if the window is still full.
    pub(super) fn record(&mut self, now: Instant, failure: bool) {
        let recorded_at = self.drop_stale(now);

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
        if let (Some(ages), Some(recorded_at)) = (&mut self.ages, recorded_at) {
            ages.recorded[self.head] = recorded_at;
        }
        self.head = (self.head + 1) % self.outcomes.len();
    }

    /// Drop the outcomes at least the maximum age old at `now`, and return the stamp an
    /// outcome recorded at `now` takes. `None` without a maximum age.
    fn drop_stale(&mut self, now: Instant) -> Option<u32> {
        let ages = self.ages.as_mut()?;
        let base = match ages.base {
            Some(base) if self.len > 0 => base,
            _ => {
                ages.base = Some(now);
                return Some(0);
            }
        };

        let capacity = self.outcomes.len();
        let now_millis = millis_between(base, now);
        // Rounded up: truncating a sub-millisecond limit to 0 would make every earlier
        // outcome stale.
        let max_age_millis = ages.max_age.as_nanos().div_ceil(1_000_000) as u64;
        let newest = ages.recorded[(self.head + capacity - 1) % capacity];
        while self.len > 0 {
            let oldest = (self.head + capacity - self.len as usize) % capacity;
            if now_millis.saturating_sub(u64::from(ages.recorded[oldest])) < max_age_millis {
                // Stamps never decrease, so every newer outcome is younger still.
                break;
            }
            if self.outcomes[oldest] {
                self.failures -= 1;
            }
            self.len -= 1;
        }

        if self.len == 0 {
            ages.base = Some(now);
            return Some(0);
        }
        // Every outcome left is younger than the maximum age, at most 24 h, so the shift
        // stays below each of their stamps.
        if now_millis > REBASE_AFTER_MILLIS {
            let shift = now_millis - max_age_millis;
            ages.base = Some(base + Duration::from_millis(shift));
            for recorded in ages.recorded.iter_mut() {
                *recorded = recorded.saturating_sub(shift as u32);
            }
            return Some((max_age_millis as u32).max(newest.saturating_sub(shift as u32)));
        }
        // Outcomes report in the order they complete under the circuit's lock, so `now`
        // rarely runs behind the newest stamp; holding the stamps non-decreasing keeps the
        // oldest outcome at the tail regardless.
        Some((now_millis as u32).max(newest))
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

impl Ages {
    fn new(max_age: Duration, capacity: usize) -> Self {
        Self {
            max_age,
            recorded: vec![0; capacity].into_boxed_slice(),
            base: None,
        }
    }
}

/// Whole milliseconds from `earlier` to `later`, or 0 when `later` is not after it.
fn millis_between(earlier: Instant, later: Instant) -> u64 {
    later.saturating_duration_since(earlier).as_millis() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(capacity: u32) -> SlidingWindow {
        SlidingWindow::new(NonZeroU32::new(capacity).expect("non-zero capacity"), None)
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

    // ── Maximum age ──────────────────────────────────────────────────────────

    const MINUTE: Duration = Duration::from_secs(60);

    fn aged_window(capacity: u32, max_age: Duration) -> SlidingWindow {
        SlidingWindow::new(
            NonZeroU32::new(capacity).expect("non-zero capacity"),
            Some(max_age),
        )
    }

    #[test]
    fn keeps_no_times_without_a_maximum_age() {
        let w = window(4);
        assert!(w.ages.is_none());
        assert_eq!(w.max_age(), None);
    }

    #[test]
    fn drops_outcomes_at_least_the_maximum_age_old_before_recording() {
        let mut w = aged_window(10, MINUTE);
        let t0 = Instant::now();
        w.record(t0, true);
        w.record(t0 + Duration::from_secs(30), true);
        w.record(t0 + Duration::from_secs(45), false);

        // Exactly a minute after the first: it is dropped, the other two stay.
        w.record(t0 + MINUTE, false);
        assert_eq!(w.len(), 3);
        assert!((w.failure_rate() - 1.0 / 3.0).abs() < f64::EPSILON);
    }

    #[test]
    fn rounds_a_sub_millisecond_maximum_age_up_to_a_millisecond() {
        let mut w = aged_window(10, Duration::from_micros(500));
        let t0 = Instant::now();
        w.record(t0, true);
        w.record(t0 + Duration::from_micros(100), false);
        assert_eq!(w.len(), 2);
    }

    #[test]
    fn an_idle_window_keeps_its_outcomes_until_the_next_one() {
        let mut w = aged_window(10, MINUTE);
        let t0 = Instant::now();
        w.record(t0, true);
        w.record(t0, true);
        assert_eq!(w.len(), 2, "nothing ages out without a new outcome");

        w.record(t0 + 10 * MINUTE, false);
        assert_eq!(w.len(), 1, "only the new outcome is in date");
        assert_eq!(w.failure_rate(), 0.0);
    }

    #[test]
    fn a_full_window_still_evicts_its_oldest_outcome() {
        let mut w = aged_window(2, MINUTE);
        let t0 = Instant::now();
        w.record(t0, true);
        w.record(t0, false);
        w.record(t0, false);
        assert_eq!(w.len(), 2);
        assert_eq!(w.failure_rate(), 0.0);
    }

    #[test]
    fn keeps_ageing_correctly_past_the_range_of_its_stamps() {
        let mut w = aged_window(10, MINUTE);
        let t0 = Instant::now();
        let day = 24 * 60 * MINUTE;
        // An outcome every 30 seconds for 60 days, well past the 49 days a u32 of
        // milliseconds can count from one base.
        let mut now = t0;
        while now < t0 + 60 * day {
            w.record(now, true);
            now += Duration::from_secs(30);
        }
        assert_eq!(w.len(), 2, "the last two are within the minute");

        w.record(now, false);
        assert_eq!(w.len(), 2, "the outcome a minute old is dropped");
    }
}

//! The half-open evaluation: up to `recovery.trials` trials, judged against the
//! failure-rate threshold.

use std::collections::VecDeque;
use std::time::Duration;

use tokio::time::Instant;

/// Identifies one half-open trial.
///
/// Ids increase for the life of the circuit, so a trial from an earlier evaluation never
/// matches one outstanding now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct TrialId(u64);

/// How a half-open evaluation ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    Reopen,
    Close,
}

/// How many trials an evaluation runs, and how many failures among them reopen the circuit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TrialRule {
    trials: u32,
    failures_to_reopen: u32,
}

impl TrialRule {
    pub(super) fn new(trials: u32, failure_rate_threshold: f64) -> Self {
        Self {
            trials,
            failures_to_reopen: failures_to_reopen(trials, failure_rate_threshold),
        }
    }

    pub(super) fn trials(&self) -> u32 {
        self.trials
    }

    /// The verdict `failures` and `successes` already reach, if any.
    ///
    /// An evaluation admits at most `trials` trials, so the two verdicts are never reached
    /// together.
    pub(super) fn verdict(&self, failures: u32, successes: u32) -> Option<Verdict> {
        if failures >= self.failures_to_reopen {
            Some(Verdict::Reopen)
        } else if successes > self.trials - self.failures_to_reopen {
            // The trials still to come can no longer reach `failures_to_reopen`.
            Some(Verdict::Close)
        } else {
            None
        }
    }
}

/// The smallest number of failures among `trials` that reaches `threshold`.
///
/// Uses the same comparison as the closed circuit's failure rate, so both states agree on
/// what reaching the threshold means: at 0.55 over 100 trials it is 55, where a plain
/// `ceil(0.55 * 100.0)` gives 56. The threshold is in (0, 1], so `trials` always reaches it.
fn failures_to_reopen(trials: u32, threshold: f64) -> u32 {
    let reaches = |failures: u32| f64::from(failures) / f64::from(trials) >= threshold;
    // The float estimate is off by at most one either way.
    let mut failures = ((threshold * f64::from(trials)).ceil() as u32).clamp(1, trials);
    while failures > 1 && reaches(failures - 1) {
        failures -= 1;
    }
    while failures < trials && !reaches(failures) {
        failures += 1;
    }
    failures
}

/// Trials outstanding in the current half-open evaluation, and the outcomes reported so far.
#[derive(Debug, Default)]
pub(super) struct Evaluation {
    // Outstanding trials with the instant each was sent, in the order they were admitted, so
    // ids increase from front to back and the oldest is at the front.
    outstanding: VecDeque<(TrialId, Instant)>,
    successes: u32,
    failures: u32,
    next_id: u64,
}

impl Evaluation {
    /// Start a new evaluation, discarding the last one's trials and outcomes.
    pub(super) fn restart(&mut self) {
        self.outstanding.clear();
        self.successes = 0;
        self.failures = 0;
    }

    pub(super) fn successes(&self) -> u32 {
        self.successes
    }

    pub(super) fn failures(&self) -> u32 {
        self.failures
    }

    /// Whether another trial fits within `trials`, counting those outstanding and those
    /// already reported.
    pub(super) fn has_room(&self, trials: u32) -> bool {
        let in_use = self.outstanding.len() as u64 + u64::from(self.successes + self.failures);
        in_use < u64::from(trials)
    }

    /// The trial admitted most recently that is still outstanding.
    #[cfg(test)]
    pub(super) fn newest(&self) -> Option<TrialId> {
        self.outstanding.back().map(|&(id, _)| id)
    }

    /// Admit a trial sent at `now`.
    pub(super) fn admit(&mut self, now: Instant) -> TrialId {
        let id = TrialId(self.next_id);
        self.next_id += 1;
        self.outstanding.push_back((id, now));
        id
    }

    /// Record the outcome of trial `id`. Returns `false`, recording nothing, when `id` is not
    /// outstanding: it was released, has expired, or belongs to an earlier evaluation.
    pub(super) fn report(&mut self, id: TrialId, failed: bool) -> bool {
        if !self.release(id) {
            return false;
        }
        if failed {
            self.failures += 1;
        } else {
            self.successes += 1;
        }
        true
    }

    /// Free trial `id`'s slot without recording an outcome. Returns `false` when `id` is not
    /// outstanding.
    pub(super) fn release(&mut self, id: TrialId) -> bool {
        match self.outstanding.binary_search_by_key(&id, |&(id, _)| id) {
            Ok(index) => {
                self.outstanding.remove(index);
                true
            }
            Err(_) => false,
        }
    }

    /// Count every trial outstanding for `deadline` or longer at `now` as a failure.
    pub(super) fn expire(&mut self, now: Instant, deadline: Duration) {
        let expired = self.expired(now, deadline);
        self.outstanding.drain(..expired as usize);
        self.failures += expired;
    }

    /// How many trials [`expire`](Self::expire) would count as failures at `now`.
    ///
    /// Trials are admitted in the order they were sent, so the expired ones are at the
    /// front. Concurrent admissions can be out of order by the time it takes callers to
    /// read the clock, which delays an expiry by no more than that.
    pub(super) fn expired(&self, now: Instant, deadline: Duration) -> u32 {
        self.outstanding
            .iter()
            .take_while(|&&(_, sent)| now.duration_since(sent) >= deadline)
            .count() as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_trial_decides_alone_at_any_threshold() {
        for threshold in [0.01, 0.5, 1.0] {
            let rule = TrialRule::new(1, threshold);
            assert_eq!(rule.verdict(1, 0), Some(Verdict::Reopen));
            assert_eq!(rule.verdict(0, 1), Some(Verdict::Close));
            assert_eq!(rule.verdict(0, 0), None);
        }
    }

    #[test]
    fn failures_to_reopen_matches_the_spec_table() {
        assert_eq!(failures_to_reopen(1, 0.5), 1);
        assert_eq!(failures_to_reopen(10, 0.5), 5);
        assert_eq!(failures_to_reopen(10, 0.2), 2);
        assert_eq!(failures_to_reopen(200, 0.2), 40);
    }

    #[test]
    fn failures_to_reopen_agrees_with_the_closed_rate_at_float_boundaries() {
        // 0.55 * 100.0 is 55.00000000000001, which a plain ceil rounds up to 56.
        assert_eq!(failures_to_reopen(100, 0.55), 55);
        assert_eq!(failures_to_reopen(10, 0.3), 3);
        assert_eq!(failures_to_reopen(3, 1.0), 3);
        assert_eq!(failures_to_reopen(1_000_000, 0.000_001), 1);
    }

    #[test]
    fn decides_early_at_both_ends() {
        let rule = TrialRule::new(10, 0.5); // reopens after 5 failures, closes after 6 successes
        assert_eq!(rule.verdict(4, 5), None);
        assert_eq!(rule.verdict(5, 0), Some(Verdict::Reopen));
        assert_eq!(rule.verdict(0, 6), Some(Verdict::Close));

        let rule = TrialRule::new(200, 0.2); // 40 failures, or 161 successes
        assert_eq!(rule.verdict(39, 160), None);
        assert_eq!(rule.verdict(40, 0), Some(Verdict::Reopen));
        assert_eq!(rule.verdict(0, 161), Some(Verdict::Close));
    }

    #[test]
    fn slots_count_outstanding_and_reported_trials() {
        let mut evaluation = Evaluation::default();
        let now = Instant::now();
        let first = evaluation.admit(now);
        evaluation.admit(now);
        assert!(!evaluation.has_room(2));

        assert!(evaluation.report(first, false));
        assert!(!evaluation.has_room(2), "a reported trial keeps its slot");
        assert!(evaluation.has_room(3));
    }

    #[test]
    fn a_released_trial_frees_its_slot_and_cannot_report_later() {
        let mut evaluation = Evaluation::default();
        let now = Instant::now();
        let dropped = evaluation.admit(now);
        evaluation.admit(now);

        assert!(evaluation.release(dropped));
        assert!(evaluation.has_room(2));
        assert!(
            !evaluation.report(dropped, true),
            "the late report is discarded"
        );
        assert!(!evaluation.release(dropped));
        assert_eq!(evaluation.failures(), 0);
    }

    #[test]
    fn expired_trials_count_as_failures_oldest_first() {
        let mut evaluation = Evaluation::default();
        let deadline = Duration::from_secs(30);
        let t0 = Instant::now();
        let old = evaluation.admit(t0);
        let recent = evaluation.admit(t0 + Duration::from_secs(10));

        let at = t0 + deadline;
        assert_eq!(evaluation.expired(at, deadline), 1);
        evaluation.expire(at, deadline);
        assert_eq!(evaluation.failures(), 1);
        assert!(
            !evaluation.report(old, false),
            "an expired trial cannot report"
        );
        assert!(evaluation.report(recent, false));
    }

    #[test]
    fn restart_keeps_trial_ids_increasing() {
        let mut evaluation = Evaluation::default();
        let now = Instant::now();
        let earlier = evaluation.admit(now);
        evaluation.restart();
        let later = evaluation.admit(now);

        assert_ne!(earlier, later);
        assert!(
            !evaluation.report(earlier, false),
            "a trial from the last evaluation is not outstanding"
        );
    }
}

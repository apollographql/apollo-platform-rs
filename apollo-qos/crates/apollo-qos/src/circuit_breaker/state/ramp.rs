//! The ramp: after recovery, admit a growing share of requests until all of them pass.

use std::time::Duration;

use tokio::time::Instant;

use crate::circuit_breaker::RampConfig;

/// The whole of a share, in parts per million; shares are integers so admission never
/// compares floats.
const FULL: u32 = 1_000_000;

/// The shares a ramp admits, one per step, and how long each step lasts.
#[derive(Debug)]
pub(super) struct Schedule {
    // The steps below 1.0; reaching the end of this list ends the ramp.
    shares: Box<[u32]>,
    step_duration: Duration,
}

impl Schedule {
    pub(super) fn new(config: &RampConfig) -> Self {
        Self {
            shares: config
                .steps
                .iter()
                .map(|&step| share(step))
                .take_while(|&share| share < FULL)
                .collect(),
            step_duration: *config.step_duration,
        }
    }

    /// The share admitted `elapsed` after the ramp started, or `None` once it has reached its
    /// last step.
    fn share_at(&self, elapsed: Duration) -> Option<u32> {
        let step = elapsed.as_nanos() / self.step_duration.as_nanos().max(1);
        usize::try_from(step)
            .ok()
            .and_then(|step| self.shares.get(step).copied())
    }
}

/// `step` in parts per million. Never zero, so every step admits some requests, and only `1.0`
/// is the whole, so a step just below it does not end the ramp early.
fn share(step: f64) -> u32 {
    if step >= 1.0 {
        FULL
    } else {
        ((step * f64::from(FULL)).round() as u32).clamp(1, FULL - 1)
    }
}

/// What a ramp does with one request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Decision {
    Admit,
    Shed,
    /// The ramp has reached its last step: admit the request and end the ramp.
    Finished,
}

/// Identifies one ramp, so a decision handed back after the circuit has started another is
/// ignored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RampId(pub(super) u64);

/// What one decision moved a ramp's credit by, for [`Ramp::refund`] to take back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Spend {
    ramp: RampId,
    credit: i64,
}

/// A ramp in progress.
///
/// A credit grows by the current step's share for each request and admits the request once it
/// holds a whole one, which passes exactly that share of every run of requests.
#[derive(Debug)]
pub(super) struct Ramp {
    id: RampId,
    started_at: Instant,
    // Signed, because a refunded shed can take back share that a later admission has
    // already spent.
    credit: i64,
}

impl Ramp {
    /// Start ramp `id` at `now`. Returns `None` when the schedule has no step below 1.0.
    ///
    /// The ramp starts with the credit to admit the request that starts it, and counts its runs
    /// from that request, so at 5% the next 19 are shed and the 20th admitted.
    pub(super) fn start(id: RampId, now: Instant, schedule: &Schedule) -> Option<Self> {
        schedule.share_at(Duration::ZERO).map(|share| Self {
            id,
            started_at: now,
            credit: i64::from(FULL - share),
        })
    }

    /// Whether this ramp made the decision that spent `spend`.
    pub(super) fn made(&self, spend: Spend) -> bool {
        spend.ramp == self.id
    }

    /// Decide one request at `now`, under `schedule`, returning the decision and what it spent.
    pub(super) fn decide(&mut self, now: Instant, schedule: &Schedule) -> (Decision, Spend) {
        let Some(share) = schedule.share_at(now.duration_since(self.started_at)) else {
            return (Decision::Finished, self.spend(0));
        };
        let share = i64::from(share);
        if self.credit + share >= i64::from(FULL) {
            (Decision::Admit, self.spend(share - i64::from(FULL)))
        } else {
            (Decision::Shed, self.spend(share))
        }
    }

    /// Take back a decision whose request never reached the inner service, as though it had
    /// never been asked for. Ignores a decision made by another ramp.
    pub(super) fn refund(&mut self, spend: Spend) {
        if self.made(spend) {
            self.credit -= spend.credit;
        }
    }

    fn spend(&mut self, credit: i64) -> Spend {
        self.credit += credit;
        Spend {
            ramp: self.id,
            credit,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schedule(steps: &[f64], step_duration: Duration) -> Schedule {
        Schedule::new(&RampConfig {
            steps: steps.to_vec(),
            step_duration: step_duration.into(),
        })
    }

    fn secs(secs: u64) -> Duration {
        Duration::from_secs(secs)
    }

    /// Decide `requests` requests at `at`, returning how many were admitted.
    fn admitted(ramp: &mut Ramp, at: Instant, schedule: &Schedule, requests: usize) -> usize {
        (0..requests)
            .filter(|_| ramp.decide(at, schedule).0 == Decision::Admit)
            .count()
    }

    #[test]
    fn shares_are_whole_parts_per_million() {
        let schedule = schedule(&[0.05, 0.15, 0.333_333_4, 1.0], secs(30));
        assert_eq!(&*schedule.shares, &[50_000, 150_000, 333_333]);
        assert_eq!(
            share(0.000_000_1),
            1,
            "a tiny step still admits some requests"
        );
    }

    #[test]
    fn a_step_just_below_one_does_not_end_the_ramp() {
        let schedule = schedule(&[0.25, 0.999_999_5, 1.0], secs(10));
        assert_eq!(&*schedule.shares, &[250_000, 999_999]);
    }

    #[test]
    fn admits_exactly_its_share_starting_with_the_request_that_starts_it() {
        let schedule = schedule(&[0.05, 1.0], secs(30));
        let t0 = Instant::now();
        let mut ramp = Ramp::start(RampId(0), t0, &schedule).expect("a step below 1.0");

        // The starting request is admitted as the first of a run of 20; the next 19 are shed
        // and the one after starts the next run.
        assert_eq!(ramp.decide(t0, &schedule).0, Decision::Admit);
        for _ in 0..3 {
            for _ in 0..19 {
                assert_eq!(ramp.decide(t0, &schedule).0, Decision::Shed);
            }
            assert_eq!(ramp.decide(t0, &schedule).0, Decision::Admit);
        }
    }

    #[test]
    fn steps_follow_the_time_since_the_ramp_started() {
        let schedule = schedule(&[0.25, 0.5, 1.0], secs(10));
        let t0 = Instant::now();
        let mut ramp = Ramp::start(RampId(0), t0, &schedule).expect("a step below 1.0");

        assert_eq!(admitted(&mut ramp, t0 + secs(9), &schedule, 100), 25);
        assert_eq!(admitted(&mut ramp, t0 + secs(10), &schedule, 100), 50);
        assert_eq!(ramp.decide(t0 + secs(20), &schedule).0, Decision::Finished);
    }

    #[test]
    fn the_spec_example_schedule_ends_after_210_s() {
        let schedule = schedule(&[0.05, 0.15, 0.25, 0.40, 0.55, 0.70, 0.85, 1.0], secs(30));
        let t0 = Instant::now();
        let mut ramp = Ramp::start(RampId(0), t0, &schedule).expect("a step below 1.0");

        let just_before = t0 + Duration::from_millis(209_999);
        assert_eq!(admitted(&mut ramp, just_before, &schedule, 100), 85);
        assert_eq!(ramp.decide(t0 + secs(210), &schedule).0, Decision::Finished);
    }

    #[test]
    fn a_schedule_with_only_the_last_step_has_no_ramp() {
        assert!(Ramp::start(RampId(0), Instant::now(), &schedule(&[1.0], secs(10))).is_none());
    }
}

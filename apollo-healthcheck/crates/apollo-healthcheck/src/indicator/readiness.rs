use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use quanta::{Clock, Instant};

use super::IndicatorStatus;

/// Indicator that gates whether a component can accept traffic.
///
/// Recovers automatically after a TTL elapses or on an explicit [`clear`](Self::clear).
/// Repeated [`set_unhealthy`](Self::set_unhealthy) calls reset the TTL window.
pub(crate) struct ReadinessIndicator {
    state: Mutex<State>,
    ttl: Duration,
    clock: Clock,
}

enum State {
    Healthy,
    Unhealthy {
        reason: String,
        since: SystemTime,
        deadline: Instant,
    },
}

impl ReadinessIndicator {
    pub(crate) fn new(ttl: Duration) -> Self {
        Self {
            state: Mutex::new(State::Healthy),
            ttl,
            clock: Clock::new(),
        }
    }

    #[cfg(test)]
    pub(crate) fn with_clock(ttl: Duration, clock: Clock) -> Self {
        Self {
            state: Mutex::new(State::Healthy),
            ttl,
            clock,
        }
    }

    pub(crate) fn set_unhealthy(&self, reason: impl Into<String>) {
        let mut state = self
            .state
            .lock()
            .expect("readiness indicator lock poisoned");
        *state = State::Unhealthy {
            reason: reason.into(),
            since: SystemTime::now(),
            deadline: self.clock.now() + self.ttl,
        };
    }

    pub(crate) fn clear(&self) {
        let mut state = self
            .state
            .lock()
            .expect("readiness indicator lock poisoned");
        *state = State::Healthy;
    }

    pub(crate) fn status(&self) -> IndicatorStatus {
        let mut state = self
            .state
            .lock()
            .expect("readiness indicator lock poisoned");
        if let State::Unhealthy { deadline, .. } = &*state
            && self.clock.now() >= *deadline
        {
            *state = State::Healthy;
        }
        match &*state {
            State::Healthy => IndicatorStatus::Healthy,
            State::Unhealthy { reason, since, .. } => IndicatorStatus::Unhealthy {
                reason: reason.clone(),
                since: *since,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;
    use std::time::SystemTime;

    use quanta::Clock;

    use super::IndicatorStatus;
    use super::ReadinessIndicator;

    const TTL: Duration = Duration::from_secs(30);

    #[test]
    fn starts_healthy() {
        let indicator = ReadinessIndicator::new(TTL);
        assert_eq!(indicator.status(), IndicatorStatus::Healthy);
    }

    #[test]
    fn set_unhealthy_records_reason_and_timestamp() {
        let (clock, _mock) = Clock::mock();
        let indicator = ReadinessIndicator::with_clock(TTL, clock);

        let before = SystemTime::now();
        indicator.set_unhealthy("boom");

        match indicator.status() {
            IndicatorStatus::Unhealthy { reason, since } => {
                assert_eq!(reason, "boom");
                assert!(
                    since >= before,
                    "since should be captured at or after set_unhealthy (>= {before:?}), got {since:?}"
                );
            }
            other => panic!("expected Unhealthy, got {other:?}"),
        }
    }

    #[test]
    fn ttl_elapse_returns_to_healthy() {
        let (clock, mock) = Clock::mock();
        let indicator = ReadinessIndicator::with_clock(TTL, clock);

        indicator.set_unhealthy("boom");
        mock.increment(TTL);

        assert_eq!(indicator.status(), IndicatorStatus::Healthy);
        // Subsequent call still healthy — internal state was rewritten.
        assert_eq!(indicator.status(), IndicatorStatus::Healthy);
    }

    #[test]
    fn ttl_not_yet_elapsed_stays_unhealthy() {
        let (clock, mock) = Clock::mock();
        let indicator = ReadinessIndicator::with_clock(TTL, clock);

        indicator.set_unhealthy("boom");
        mock.increment(TTL - Duration::from_millis(1));

        assert!(matches!(
            indicator.status(),
            IndicatorStatus::Unhealthy { .. }
        ));
    }

    #[test]
    fn repeated_set_unhealthy_resets_ttl() {
        let (clock, mock) = Clock::mock();
        let indicator = ReadinessIndicator::with_clock(TTL, clock);

        indicator.set_unhealthy("boom");
        mock.increment(TTL - Duration::from_millis(1));
        indicator.set_unhealthy("still broken");
        // Advance past the *original* deadline but not the new one.
        mock.increment(Duration::from_millis(2));

        assert!(matches!(
            indicator.status(),
            IndicatorStatus::Unhealthy { .. }
        ));
    }

    #[test]
    fn set_unhealthy_twice_records_latest_reason_and_timestamp() {
        let (clock, _mock) = Clock::mock();
        let indicator = ReadinessIndicator::with_clock(TTL, clock);

        indicator.set_unhealthy("oom");
        let mid = SystemTime::now();
        indicator.set_unhealthy("boom");

        match indicator.status() {
            IndicatorStatus::Unhealthy { reason, since } => {
                assert_eq!(reason, "boom");
                assert!(
                    since >= mid,
                    "since should reflect the second call (>= {mid:?}), got {since:?}"
                );
            }
            other => panic!("expected Unhealthy, got {other:?}"),
        }
    }

    #[test]
    fn clear_recovers_immediately() {
        let (clock, _mock) = Clock::mock();
        let indicator = ReadinessIndicator::with_clock(TTL, clock);

        indicator.set_unhealthy("boom");
        indicator.clear();

        assert_eq!(indicator.status(), IndicatorStatus::Healthy);
    }
}

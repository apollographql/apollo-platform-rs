use std::time::{Duration, SystemTime};

use quanta::{Clock, Instant};

use super::IndicatorStatus;

/// State machine for readiness — gates whether a component can accept traffic.
///
/// Recovers automatically after a TTL elapses or on an explicit [`clear`](Self::clear).
/// Repeated [`set_unhealthy`](Self::set_unhealthy) calls reset the TTL window.
pub(crate) struct ReadinessState {
    state: State,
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

impl ReadinessState {
    pub(crate) fn new(ttl: Duration) -> Self {
        Self {
            state: State::Healthy,
            ttl,
            clock: Clock::new(),
        }
    }

    #[cfg(test)]
    pub(crate) fn with_clock(ttl: Duration, clock: Clock) -> Self {
        Self {
            state: State::Healthy,
            ttl,
            clock,
        }
    }

    pub(crate) fn set_ttl(&mut self, ttl: Duration) {
        self.ttl = ttl;
    }

    pub(crate) fn set_unhealthy(&mut self, reason: impl Into<String>, since: SystemTime) {
        self.state = State::Unhealthy {
            reason: reason.into(),
            since,
            deadline: self.clock.now() + self.ttl,
        };
    }

    pub(crate) fn clear(&mut self) {
        self.state = State::Healthy;
    }

    pub(crate) fn status(&mut self) -> IndicatorStatus {
        if let State::Unhealthy { deadline, .. } = &self.state
            && self.clock.now() >= *deadline
        {
            self.state = State::Healthy;
        }
        match &self.state {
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
    use super::ReadinessState;

    const TTL: Duration = Duration::from_secs(30);

    #[test]
    fn starts_healthy() {
        let mut state = ReadinessState::new(TTL);
        assert_eq!(state.status(), IndicatorStatus::Healthy);
    }

    #[test]
    fn set_unhealthy_records_reason_and_timestamp() {
        let (clock, _mock) = Clock::mock();
        let mut state = ReadinessState::with_clock(TTL, clock);

        let before = SystemTime::now();
        state.set_unhealthy("boom", SystemTime::now());

        match state.status() {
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
        let mut state = ReadinessState::with_clock(TTL, clock);

        state.set_unhealthy("boom", SystemTime::now());
        mock.increment(TTL);

        assert_eq!(state.status(), IndicatorStatus::Healthy);
        // Subsequent call still healthy — internal state was rewritten.
        assert_eq!(state.status(), IndicatorStatus::Healthy);
    }

    #[test]
    fn ttl_not_yet_elapsed_stays_unhealthy() {
        let (clock, mock) = Clock::mock();
        let mut state = ReadinessState::with_clock(TTL, clock);

        state.set_unhealthy("boom", SystemTime::now());
        mock.increment(TTL - Duration::from_millis(1));

        assert!(matches!(state.status(), IndicatorStatus::Unhealthy { .. }));
    }

    #[test]
    fn repeated_set_unhealthy_resets_ttl() {
        let (clock, mock) = Clock::mock();
        let mut state = ReadinessState::with_clock(TTL, clock);

        state.set_unhealthy("boom", SystemTime::now());
        mock.increment(TTL - Duration::from_millis(1));
        state.set_unhealthy("still broken", SystemTime::now());
        // Advance past the *original* deadline but not the new one.
        mock.increment(Duration::from_millis(2));

        assert!(matches!(state.status(), IndicatorStatus::Unhealthy { .. }));
    }

    #[test]
    fn set_unhealthy_twice_records_latest_reason_and_timestamp() {
        let (clock, _mock) = Clock::mock();
        let mut state = ReadinessState::with_clock(TTL, clock);

        state.set_unhealthy("oom", SystemTime::now());
        let mid = SystemTime::now();
        state.set_unhealthy("boom", SystemTime::now());

        match state.status() {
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
        let mut state = ReadinessState::with_clock(TTL, clock);

        state.set_unhealthy("boom", SystemTime::now());
        state.clear();

        assert_eq!(state.status(), IndicatorStatus::Healthy);
    }
}

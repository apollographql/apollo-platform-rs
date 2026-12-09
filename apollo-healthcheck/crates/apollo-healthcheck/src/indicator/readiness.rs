use std::time::{Duration, SystemTime};

use tokio::time::Instant;

use super::IndicatorStatus;

/// State machine for readiness — gates whether a component can accept traffic.
///
/// Recovers automatically after a TTL elapses or on an explicit [`clear`](Self::clear).
/// Repeated [`set_unhealthy`](Self::set_unhealthy) calls reset the TTL window.
pub(crate) struct ReadinessState {
    state: State,
    ttl: Duration,
}

enum State {
    Healthy,
    Unhealthy {
        reason: String,
        since: SystemTime,
        /// `None` when the TTL reaches past the furthest instant the clock can represent: the
        /// state then recovers only on [`clear`](ReadinessState::clear).
        deadline: Option<Instant>,
    },
}

impl ReadinessState {
    pub(crate) fn new(ttl: Duration) -> Self {
        Self {
            state: State::Healthy,
            ttl,
        }
    }

    pub(crate) fn set_ttl(&mut self, ttl: Duration) {
        self.ttl = ttl;
    }

    /// The recovery window runs for the TTL from `reported_at`, not from `since`.
    pub(crate) fn set_unhealthy(
        &mut self,
        reason: impl Into<String>,
        since: SystemTime,
        reported_at: Instant,
    ) {
        self.state = State::Unhealthy {
            reason: reason.into(),
            since,
            deadline: reported_at.checked_add(self.ttl),
        };
    }

    pub(crate) fn clear(&mut self) {
        self.state = State::Healthy;
    }

    pub(crate) fn status(&mut self) -> IndicatorStatus {
        if let State::Unhealthy {
            deadline: Some(deadline),
            ..
        } = &self.state
            && Instant::now() >= *deadline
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

    use tokio::time::Instant;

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
        let mut state = ReadinessState::new(TTL);

        let before = SystemTime::now();
        state.set_unhealthy("boom", SystemTime::now(), Instant::now());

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

    #[tokio::test(start_paused = true)]
    async fn ttl_elapse_returns_to_healthy() {
        let mut state = ReadinessState::new(TTL);

        state.set_unhealthy("boom", SystemTime::now(), Instant::now());
        tokio::time::advance(TTL).await;

        assert_eq!(state.status(), IndicatorStatus::Healthy);
        // Subsequent call still healthy — internal state was rewritten.
        assert_eq!(state.status(), IndicatorStatus::Healthy);
    }

    #[tokio::test(start_paused = true)]
    async fn ttl_not_yet_elapsed_stays_unhealthy() {
        let mut state = ReadinessState::new(TTL);

        state.set_unhealthy("boom", SystemTime::now(), Instant::now());
        tokio::time::advance(TTL - Duration::from_millis(1)).await;

        assert!(matches!(state.status(), IndicatorStatus::Unhealthy { .. }));
    }

    #[tokio::test(start_paused = true)]
    async fn repeated_set_unhealthy_resets_ttl() {
        let mut state = ReadinessState::new(TTL);

        state.set_unhealthy("boom", SystemTime::now(), Instant::now());
        tokio::time::advance(TTL - Duration::from_millis(1)).await;
        state.set_unhealthy("still broken", SystemTime::now(), Instant::now());
        // Advance past the *original* deadline but not the new one.
        tokio::time::advance(Duration::from_millis(2)).await;

        assert!(matches!(state.status(), IndicatorStatus::Unhealthy { .. }));
    }

    #[test]
    fn set_unhealthy_twice_records_latest_reason_and_timestamp() {
        let mut state = ReadinessState::new(TTL);

        state.set_unhealthy("oom", SystemTime::now(), Instant::now());
        let mid = SystemTime::now();
        state.set_unhealthy("boom", SystemTime::now(), Instant::now());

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
        let mut state = ReadinessState::new(TTL);

        state.set_unhealthy("boom", SystemTime::now(), Instant::now());
        state.clear();

        assert_eq!(state.status(), IndicatorStatus::Healthy);
    }

    #[tokio::test(start_paused = true)]
    async fn unrepresentable_ttl_recovers_only_on_clear() {
        let mut state = ReadinessState::new(Duration::MAX);

        state.set_unhealthy("boom", SystemTime::now(), Instant::now());
        tokio::time::advance(Duration::from_secs(365 * 24 * 60 * 60)).await;
        assert!(matches!(state.status(), IndicatorStatus::Unhealthy { .. }));

        state.clear();
        assert_eq!(state.status(), IndicatorStatus::Healthy);
    }
}

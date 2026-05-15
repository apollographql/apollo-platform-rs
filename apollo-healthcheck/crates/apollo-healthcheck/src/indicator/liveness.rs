use std::sync::Mutex;
use std::time::SystemTime;

use super::IndicatorStatus;

/// Indicator that signals catastrophic component failure.
///
/// Transitions are manual only — there is no TTL-based recovery.
#[derive(Default)]
pub(crate) struct LivenessIndicator {
    state: Mutex<State>,
}

#[derive(Default)]
enum State {
    #[default]
    Healthy,
    Unhealthy {
        reason: String,
        since: SystemTime,
    },
}

impl LivenessIndicator {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn set_unhealthy(&self, reason: impl Into<String>) {
        let mut state = self.state.lock().expect("liveness indicator lock poisoned");
        *state = State::Unhealthy {
            reason: reason.into(),
            since: SystemTime::now(),
        };
    }

    pub(crate) fn set_healthy(&self) {
        let mut state = self.state.lock().expect("liveness indicator lock poisoned");
        *state = State::Healthy;
    }

    pub(crate) fn status(&self) -> IndicatorStatus {
        let state = self.state.lock().expect("liveness indicator lock poisoned");
        match &*state {
            State::Healthy => IndicatorStatus::Healthy,
            State::Unhealthy { reason, since } => IndicatorStatus::Unhealthy {
                reason: reason.clone(),
                since: *since,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use super::IndicatorStatus;
    use super::LivenessIndicator;

    #[test]
    fn starts_healthy() {
        let indicator = LivenessIndicator::new();
        assert_eq!(indicator.status(), IndicatorStatus::Healthy);
    }

    #[test]
    fn set_unhealthy_records_reason() {
        let indicator = LivenessIndicator::new();
        indicator.set_unhealthy("oom");

        match indicator.status() {
            IndicatorStatus::Unhealthy { reason, since: _ } => assert_eq!(reason, "oom"),
            other => panic!("expected Unhealthy, got {other:?}"),
        }
    }

    #[test]
    fn set_unhealthy_twice_records_latest_reason_and_timestamp() {
        let indicator = LivenessIndicator::new();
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
    fn set_healthy_recovers() {
        let indicator = LivenessIndicator::new();
        indicator.set_unhealthy("oom");
        indicator.set_healthy();

        assert_eq!(indicator.status(), IndicatorStatus::Healthy);
    }

    #[test]
    fn unhealthy_persists_across_status_reads() {
        let indicator = LivenessIndicator::new();
        indicator.set_unhealthy("oom");
        for _ in 0..3 {
            assert!(matches!(
                indicator.status(),
                IndicatorStatus::Unhealthy { .. }
            ));
        }
    }
}

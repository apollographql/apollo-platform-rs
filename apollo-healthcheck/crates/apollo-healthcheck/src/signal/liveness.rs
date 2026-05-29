use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use apollo_opentelemetry::metrics::TrackGuard;

use crate::indicator::IndicatorStatus;
use crate::telemetry::{IndicatorMetrics, LIVENESS_PROBE_TYPE};

#[derive(Clone)]
enum LivenessState {
    Healthy,
    Unhealthy { reason: String, since: SystemTime },
}

struct LivenessInner {
    state: LivenessState,
    guard: Option<TrackGuard<i64>>, // Some while unhealthy, dropping clears it
}

/// Write handle for a liveness indicator.
///
/// Call [`LivenessSignal::pair`] to create a paired write handle and indicator.
/// All clones of this handle drive the same underlying indicator.
///
/// Liveness tracks whether a process is alive and capable of making progress.
/// [`set_unhealthy`](Self::set_unhealthy) marks the indicator unhealthy. It stays unhealthy
/// until [`set_healthy`](Self::set_healthy) is called explicitly.
/// Use this for faults that require a process restart to recover from — deadlocks,
/// unrecoverable panics, and similar conditions where auto-recovery would mask a real problem.
///
/// # Example
///
/// ```rust
/// use apollo_healthcheck::{LivenessSignal, IndicatorStatus};
///
/// let (signal, indicator) = LivenessSignal::pair("process");
/// signal.set_unhealthy("deadlock detected");
/// assert!(matches!(indicator.status(), IndicatorStatus::Unhealthy { .. }));
///
/// signal.set_healthy();
/// assert_eq!(indicator.status(), IndicatorStatus::Healthy);
/// ```
#[derive(Clone)]
pub struct LivenessSignal {
    name: String,
    inner: Arc<Mutex<LivenessInner>>,
    metrics: IndicatorMetrics,
}

/// Read-side indicator produced by [`LivenessSignal::pair`].
///
/// Pass this to the probe service builder; query [`status`](Self::status) to
/// read the current health state.
#[derive(Clone)]
pub struct LivenessIndicator {
    name: String,
    inner: Arc<Mutex<LivenessInner>>,
}

impl LivenessSignal {
    /// Creates a paired write handle and indicator, both starting healthy.
    pub fn pair(name: impl Into<String>) -> (Self, LivenessIndicator) {
        let name = name.into();
        let inner = Arc::new(Mutex::new(LivenessInner {
            state: LivenessState::Healthy,
            guard: None,
        }));
        (
            LivenessSignal {
                name: name.clone(),
                inner: Arc::clone(&inner),
                metrics: IndicatorMetrics::new(),
            },
            LivenessIndicator { name, inner },
        )
    }

    /// Marks the component unhealthy, recording `reason`.
    pub fn set_unhealthy(&self, reason: impl Into<String>) {
        let reason = reason.into();
        let mut inner = self.inner.lock().expect("liveness lock poisoned");
        if !matches!(inner.state, LivenessState::Unhealthy { .. }) {
            self.metrics
                .record_transition(&self.name, LIVENESS_PROBE_TYPE, "healthy", "unhealthy");
            inner.guard = Some(
                self.metrics
                    .track_unhealthy(&self.name, LIVENESS_PROBE_TYPE),
            );
            self.metrics
                .log_unhealthy(&self.name, LIVENESS_PROBE_TYPE, &reason);
        }
        inner.state = LivenessState::Unhealthy {
            reason,
            since: SystemTime::now(),
        };
    }

    /// Marks the component healthy.
    pub fn set_healthy(&self) {
        let mut inner = self.inner.lock().expect("liveness lock poisoned");
        if matches!(inner.state, LivenessState::Unhealthy { .. }) {
            self.metrics
                .record_transition(&self.name, LIVENESS_PROBE_TYPE, "unhealthy", "healthy");
            inner.guard = None;
            self.metrics
                .log_recovered(&self.name, LIVENESS_PROBE_TYPE, "explicit");
        }
        inner.state = LivenessState::Healthy;
    }
}

impl LivenessIndicator {
    /// Returns the name this indicator was created with.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the current health state.
    pub fn status(&self) -> IndicatorStatus {
        let inner = self.inner.lock().expect("liveness lock poisoned");
        match &inner.state {
            LivenessState::Healthy => IndicatorStatus::Healthy,
            LivenessState::Unhealthy { reason, since } => IndicatorStatus::Unhealthy {
                reason: reason.clone(),
                since: *since,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_healthy() {
        let (_signal, indicator) = LivenessSignal::pair("test");
        assert_eq!(indicator.status(), IndicatorStatus::Healthy);
    }

    #[test]
    fn set_unhealthy_transitions_with_reason() {
        let (signal, indicator) = LivenessSignal::pair("test");
        signal.set_unhealthy("deadlock detected");
        match indicator.status() {
            IndicatorStatus::Unhealthy { reason, .. } => {
                assert_eq!(reason, "deadlock detected");
            }
            other => panic!("expected Unhealthy, got {other:?}"),
        }
    }

    #[test]
    fn set_healthy_recovers() {
        let (signal, indicator) = LivenessSignal::pair("test");
        signal.set_unhealthy("oom");
        signal.set_healthy();
        assert_eq!(indicator.status(), IndicatorStatus::Healthy);
    }

    #[test]
    fn unhealthy_persists_without_ttl_recovery() {
        let (signal, indicator) = LivenessSignal::pair("test");
        signal.set_unhealthy("oom");
        for _ in 0..3 {
            assert!(matches!(
                indicator.status(),
                IndicatorStatus::Unhealthy { .. }
            ));
        }
    }

    #[test]
    fn set_unhealthy_twice_records_latest_reason_and_timestamp() {
        let (signal, indicator) = LivenessSignal::pair("test");
        signal.set_unhealthy("first");
        let mid = SystemTime::now();
        signal.set_unhealthy("second");
        match indicator.status() {
            IndicatorStatus::Unhealthy { reason, since } => {
                assert_eq!(reason, "second");
                assert!(
                    since >= mid,
                    "since should reflect the second call (>= {mid:?}), got {since:?}"
                );
            }
            other => panic!("expected Unhealthy, got {other:?}"),
        }
    }

    #[test]
    fn dropped_signal_does_not_panic_on_status_query() {
        let (signal, indicator) = LivenessSignal::pair("test");
        signal.set_unhealthy("last message");
        drop(signal);
        assert!(matches!(
            indicator.status(),
            IndicatorStatus::Unhealthy { .. }
        ));
    }

    #[test]
    fn name_is_preserved() {
        let (_signal, indicator) = LivenessSignal::pair("process");
        assert_eq!(indicator.name(), "process");
    }
}

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use tokio::sync::watch;

use crate::indicator::IndicatorStatus;
use crate::telemetry::{GaugeGuard, IndicatorMetrics, LIVENESS_PROBE_TYPE};

#[derive(Clone)]
enum LivenessState {
    Healthy,
    Unhealthy { reason: String, since: SystemTime },
}

/// Write handle for a liveness indicator.
///
/// Call [`LivenessSignal::pair`] to create a paired write handle and indicator.
/// All clones of this handle drive the same underlying indicator.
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
    sender: Arc<watch::Sender<LivenessState>>,
}

/// Read-side indicator produced by [`LivenessSignal::pair`].
///
/// Pass this to the probe service builder; query [`status`](Self::status) to
/// read the current health state.
#[derive(Clone)]
pub struct LivenessIndicator {
    name: String,
    receiver: watch::Receiver<LivenessState>,
    /// Deduplicates transition metrics and logs across cloned indicators.
    previously_observed_unhealthy: Arc<AtomicBool>,
    metrics: IndicatorMetrics,
    /// Holds the +1 on `apollo.health.indicator.unhealthy`; shared across clones
    /// so the gauge is decremented exactly once when all clones are done.
    unhealthy_guard: Arc<Mutex<Option<GaugeGuard>>>,
}

impl LivenessSignal {
    /// Creates a paired write handle and indicator, both starting healthy.
    pub fn pair(name: impl Into<String>) -> (Self, LivenessIndicator) {
        let (tx, rx) = watch::channel(LivenessState::Healthy);
        (
            LivenessSignal {
                sender: Arc::new(tx),
            },
            LivenessIndicator {
                name: name.into(),
                receiver: rx,
                previously_observed_unhealthy: Arc::new(AtomicBool::new(false)),
                metrics: IndicatorMetrics::new(),
                unhealthy_guard: Arc::new(Mutex::new(None)),
            },
        )
    }

    /// Marks the component unhealthy, recording `reason`.
    pub fn set_unhealthy(&self, reason: impl Into<String>) {
        // Ignore error: all receivers dropped means the indicator was disposed.
        let _ = self.sender.send(LivenessState::Unhealthy {
            reason: reason.into(),
            since: SystemTime::now(),
        });
    }

    /// Marks the component healthy.
    pub fn set_healthy(&self) {
        // Ignore error: all receivers dropped means the indicator was disposed.
        let _ = self.sender.send(LivenessState::Healthy);
    }
}

impl LivenessIndicator {
    /// Returns the name this indicator was created with.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the current health state.
    ///
    /// Emits `apollo.health.indicator.transitions`, `apollo.health.indicator.unhealthy`,
    /// and a structured log whenever the state changes.
    pub fn status(&self) -> IndicatorStatus {
        let (is_now_unhealthy, reason) = {
            let borrowed = self.receiver.borrow();
            match &*borrowed {
                LivenessState::Healthy => (false, None),
                LivenessState::Unhealthy { reason, since } => {
                    (true, Some((reason.clone(), *since)))
                }
            }
        };

        let previously_observed_unhealthy =
            self.previously_observed_unhealthy.load(Ordering::Acquire);
        if is_now_unhealthy != previously_observed_unhealthy
            && self
                .previously_observed_unhealthy
                .compare_exchange(
                    previously_observed_unhealthy,
                    is_now_unhealthy,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                )
                .is_ok()
        {
            let name = self.name.as_str();
            if is_now_unhealthy {
                let reason = reason.as_ref().map(|(r, _)| r.as_str()).unwrap_or_default();
                self.metrics
                    .record_transition(name, LIVENESS_PROBE_TYPE, "healthy", "unhealthy");
                *self
                    .unhealthy_guard
                    .lock()
                    .expect("liveness unhealthy guard lock poisoned") =
                    Some(self.metrics.track_unhealthy(name, LIVENESS_PROBE_TYPE));
                log::warn!(
                    "apollo.health.indicator.name" = name,
                    "apollo.health.indicator.type" = LIVENESS_PROBE_TYPE,
                    "reason" = reason;
                    "indicator unhealthy"
                );
            } else {
                // Liveness has no TTL; recovery is always an explicit set_healthy() call.
                self.metrics
                    .record_transition(name, LIVENESS_PROBE_TYPE, "unhealthy", "healthy");
                *self
                    .unhealthy_guard
                    .lock()
                    .expect("liveness unhealthy guard lock poisoned") = None;
                log::info!(
                    "apollo.health.indicator.name" = name,
                    "apollo.health.indicator.type" = LIVENESS_PROBE_TYPE,
                    "recovery.method" = "explicit";
                    "indicator recovered"
                );
            }
        }

        match reason {
            None => IndicatorStatus::Healthy,
            Some((reason, since)) => IndicatorStatus::Unhealthy { reason, since },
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
        // Indicator must return last known state without panicking.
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

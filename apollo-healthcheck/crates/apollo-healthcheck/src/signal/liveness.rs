use std::sync::Arc;
use std::time::SystemTime;

use tokio::sync::watch;

use crate::indicator::IndicatorStatus;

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
    pub fn status(&self) -> IndicatorStatus {
        match &*self.receiver.borrow() {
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

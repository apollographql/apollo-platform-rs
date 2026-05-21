use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use tokio::sync::mpsc;

use crate::indicator::{IndicatorStatus, ReadinessState};

/// Default TTL applied when using [`ReadinessSignal::pair`].
const DEFAULT_READINESS_TTL: Duration = Duration::from_secs(30);

enum Cmd {
    SetUnhealthy { reason: String, since: SystemTime },
    Clear,
}

/// Write handle for a readiness indicator.
///
/// Call [`ReadinessSignal::pair`] to create a paired write handle and indicator.
/// All clones of this handle drive the same underlying indicator.
///
/// # Example
///
/// ```rust
/// use apollo_healthcheck::{ReadinessSignal, IndicatorStatus};
///
/// let (signal, indicator) = ReadinessSignal::pair("backpressure");
/// signal.report_unhealthy("queue depth exceeded");
/// assert!(matches!(indicator.status(), IndicatorStatus::Unhealthy { .. }));
///
/// signal.clear();
/// assert_eq!(indicator.status(), IndicatorStatus::Healthy);
/// ```
#[derive(Clone)]
pub struct ReadinessSignal {
    sender: mpsc::UnboundedSender<Cmd>,
}

/// Read-side indicator produced by [`ReadinessSignal::pair`].
///
/// Pass this to the probe service builder; query [`status`](Self::status) to
/// read the current health state.
pub struct ReadinessIndicator {
    name: String,
    inner: Mutex<ReadinessIndicatorInner>,
}

struct ReadinessIndicatorInner {
    receiver: mpsc::UnboundedReceiver<Cmd>,
    state: ReadinessState,
}

impl ReadinessSignal {
    /// Creates a paired write handle and indicator with a 30-second recovery TTL.
    pub fn pair(name: impl Into<String>) -> (Self, ReadinessIndicator) {
        Self::pair_with_ttl(name, DEFAULT_READINESS_TTL)
    }

    /// Creates a paired write handle and indicator with a custom recovery TTL.
    pub fn pair_with_ttl(name: impl Into<String>, ttl: Duration) -> (Self, ReadinessIndicator) {
        let (tx, rx) = mpsc::unbounded_channel();
        let indicator = ReadinessIndicator {
            name: name.into(),
            inner: Mutex::new(ReadinessIndicatorInner {
                receiver: rx,
                state: ReadinessState::new(ttl),
            }),
        };
        (ReadinessSignal { sender: tx }, indicator)
    }

    /// Creates a paired write handle and indicator with a custom TTL and clock.
    ///
    /// Intended for tests that need deterministic time control via [`quanta::Mock`].
    #[cfg(test)]
    pub(crate) fn pair_with_ttl_and_clock(
        name: impl Into<String>,
        ttl: Duration,
        clock: quanta::Clock,
    ) -> (Self, ReadinessIndicator) {
        let (tx, rx) = mpsc::unbounded_channel();
        let indicator = ReadinessIndicator {
            name: name.into(),
            inner: Mutex::new(ReadinessIndicatorInner {
                receiver: rx,
                state: ReadinessState::with_clock(ttl, clock),
            }),
        };
        (ReadinessSignal { sender: tx }, indicator)
    }

    /// Marks the component unhealthy, recording `reason` and resetting the recovery TTL.
    pub fn report_unhealthy(&self, reason: impl Into<String>) {
        // Capture the timestamp at the call site so that even if signals pile up
        // before the next status() drain, `since` reflects the actual failure time.
        let since = SystemTime::now();
        // Ignore error: receiver dropped means the indicator was disposed.
        let _ = self.sender.send(Cmd::SetUnhealthy {
            reason: reason.into(),
            since,
        });
    }

    /// Clears the unhealthy state, transitioning the indicator to healthy immediately.
    pub fn clear(&self) {
        // Ignore error: receiver dropped means the indicator was disposed.
        let _ = self.sender.send(Cmd::Clear);
    }
}

impl ReadinessIndicator {
    /// Returns the name this indicator was created with.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the current health state, processing any pending signals first.
    pub fn status(&self) -> IndicatorStatus {
        let mut inner = self
            .inner
            .lock()
            .expect("readiness indicator lock poisoned");
        // Drain all pending commands before computing status so every
        // report_unhealthy call is observed (important for TTL-reset semantics).
        while let Ok(cmd) = inner.receiver.try_recv() {
            match cmd {
                Cmd::SetUnhealthy { reason, since } => inner.state.set_unhealthy(reason, since),
                Cmd::Clear => inner.state.clear(),
            }
        }
        inner.state.status()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_healthy() {
        let (_signal, indicator) = ReadinessSignal::pair("test");
        assert_eq!(indicator.status(), IndicatorStatus::Healthy);
    }

    #[test]
    fn report_unhealthy_transitions_to_unhealthy_with_reason() {
        let (signal, indicator) = ReadinessSignal::pair("test");
        signal.report_unhealthy("queue depth exceeded");
        match indicator.status() {
            IndicatorStatus::Unhealthy { reason, .. } => {
                assert_eq!(reason, "queue depth exceeded");
            }
            other => panic!("expected Unhealthy, got {other:?}"),
        }
    }

    #[test]
    fn clear_transitions_to_healthy_immediately() {
        let (signal, indicator) = ReadinessSignal::pair("test");
        signal.report_unhealthy("boom");
        signal.clear();
        assert_eq!(indicator.status(), IndicatorStatus::Healthy);
    }

    #[test]
    fn multiple_clones_drive_the_same_indicator() {
        let (signal, indicator) = ReadinessSignal::pair("test");
        let clone_a = signal.clone();
        let clone_b = signal.clone();

        clone_a.report_unhealthy("from a");
        assert!(matches!(
            indicator.status(),
            IndicatorStatus::Unhealthy { .. }
        ));

        clone_b.clear();
        assert_eq!(indicator.status(), IndicatorStatus::Healthy);
    }

    #[test]
    fn dropped_signal_does_not_panic_on_status_query() {
        let (signal, indicator) = ReadinessSignal::pair("test");
        signal.report_unhealthy("last message");
        drop(signal);
        // Indicator must return last known state without panicking.
        assert!(matches!(
            indicator.status(),
            IndicatorStatus::Unhealthy { .. }
        ));
        // Subsequent calls also stable.
        assert!(matches!(
            indicator.status(),
            IndicatorStatus::Unhealthy { .. }
        ));
    }

    #[test]
    fn name_is_preserved() {
        let (_signal, indicator) = ReadinessSignal::pair("backpressure");
        assert_eq!(indicator.name(), "backpressure");
    }
}

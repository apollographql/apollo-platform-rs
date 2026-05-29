use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tokio::sync::watch;

use crate::indicator::IndicatorStatus;
use crate::telemetry::{GaugeGuard, IndicatorMetrics, STARTUP_PROBE_TYPE};

/// Write handle for a startup indicator.
///
/// Call [`StartupLatch::pair`] to create a paired write handle and indicator.
/// All clones of this handle drive the same underlying indicator.
///
/// Once [`mark_started`](Self::mark_started) is called the indicator reports
/// [`Healthy`](crate::IndicatorStatus::Healthy) permanently.
///
/// # Example
///
/// ```rust
/// use apollo_healthcheck::{StartupLatch, IndicatorStatus};
///
/// let (latch, indicator) = StartupLatch::pair("init");
/// assert_eq!(indicator.status(), IndicatorStatus::Pending);
///
/// latch.mark_started();
/// assert_eq!(indicator.status(), IndicatorStatus::Healthy);
/// ```
#[derive(Clone)]
pub struct StartupLatch {
    sender: Arc<watch::Sender<bool>>,
}

/// Read-side indicator produced by [`StartupLatch::pair`].
///
/// Pass this to the probe service builder; query [`status`](Self::status) to
/// read the current startup state.
#[derive(Clone)]
pub struct StartupIndicator {
    name: String,
    receiver: watch::Receiver<bool>,
    /// Deduplicates startup completion metrics and logs across cloned indicators.
    startup_recorded: Arc<AtomicBool>,
    metrics: IndicatorMetrics,
    /// Holds the +1 on `apollo.health.indicator.pending`; shared across clones
    /// and cleared when the latch fires or all indicators are dropped.
    pending_guard: Arc<Mutex<Option<GaugeGuard>>>,
}

impl StartupLatch {
    /// Creates a paired write handle and indicator, both starting in `Pending`.
    ///
    /// Emits the initial `apollo.health.indicator.pending = 1` gauge on creation.
    pub fn pair(name: impl Into<String>) -> (Self, StartupIndicator) {
        let (tx, rx) = watch::channel(false);
        let name = name.into();
        let metrics = IndicatorMetrics::new();
        let pending_guard = Arc::new(Mutex::new(Some(metrics.track_pending(&name))));
        (
            StartupLatch {
                sender: Arc::new(tx),
            },
            StartupIndicator {
                name,
                receiver: rx,
                startup_recorded: Arc::new(AtomicBool::new(false)),
                metrics,
                pending_guard,
            },
        )
    }

    /// Permanently transitions the indicator to [`Healthy`](crate::IndicatorStatus::Healthy).
    ///
    /// Calling this more than once has no effect.
    pub fn mark_started(&self) {
        // Ignore error: all receivers dropped means the indicator was disposed.
        let _ = self.sender.send(true);
    }
}

impl StartupIndicator {
    /// Returns the name this indicator was created with.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns [`IndicatorStatus::Healthy`] once started, [`IndicatorStatus::Pending`] before.
    ///
    /// Emits `apollo.health.indicator.transitions`, `apollo.health.indicator.pending`,
    /// and a structured log when the latch fires.
    pub fn status(&self) -> IndicatorStatus {
        let is_now_started = *self.receiver.borrow();

        let was_started = self.startup_recorded.load(Ordering::Acquire);
        if is_now_started
            && !was_started
            && self
                .startup_recorded
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        {
            let name = self.name.as_str();
            self.metrics
                .record_transition(name, STARTUP_PROBE_TYPE, "pending", "started");
            *self
                .pending_guard
                .lock()
                .expect("startup pending guard lock poisoned") = None;
            log::info!(
                "apollo.health.indicator.name" = name,
                "apollo.health.indicator.type" = STARTUP_PROBE_TYPE,
                "recovery.method" = "explicit";
                "startup latch fired"
            );
        }

        if is_now_started {
            IndicatorStatus::Healthy
        } else {
            IndicatorStatus::Pending
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_pending() {
        let (_latch, indicator) = StartupLatch::pair("test");
        assert_eq!(indicator.status(), IndicatorStatus::Pending);
    }

    #[test]
    fn mark_started_transitions_to_healthy() {
        let (latch, indicator) = StartupLatch::pair("test");
        latch.mark_started();
        assert_eq!(indicator.status(), IndicatorStatus::Healthy);
    }

    #[test]
    fn mark_started_is_idempotent() {
        let (latch, indicator) = StartupLatch::pair("test");
        latch.mark_started();
        latch.mark_started();
        assert_eq!(indicator.status(), IndicatorStatus::Healthy);
    }

    #[test]
    fn dropped_latch_does_not_panic_on_status_query() {
        let (latch, indicator) = StartupLatch::pair("test");
        latch.mark_started();
        drop(latch);
        // Indicator must return last known state without panicking.
        assert_eq!(indicator.status(), IndicatorStatus::Healthy);
    }

    #[test]
    fn name_is_preserved() {
        let (_latch, indicator) = StartupLatch::pair("init");
        assert_eq!(indicator.name(), "init");
    }
}

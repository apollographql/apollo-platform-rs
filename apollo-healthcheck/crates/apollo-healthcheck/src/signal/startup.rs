use std::sync::{Arc, Mutex};

use apollo_opentelemetry::metrics::TrackGuard;

use crate::indicator::IndicatorStatus;
use crate::telemetry::{IndicatorMetrics, STARTUP_PROBE_TYPE};

struct StartupInner {
    started: bool,
    // Some while pending — dropping clears the gauge.
    pending_guard: Option<TrackGuard<i64>>,
}

/// Write handle for a startup indicator.
///
/// Call [`StartupLatch::pair`] to create a paired write handle and indicator.
/// All clones of this handle drive the same underlying indicator.
///
/// The indicator starts as [`Pending`](crate::IndicatorStatus::Pending) and transitions
/// permanently to [`Healthy`](crate::IndicatorStatus::Healthy) the first time
/// [`mark_started`](Self::mark_started) is called. Kubernetes withholds traffic until
/// the probe returns healthy; the probe service returns `503` while the indicator is
/// pending. Calling `mark_started` more than once has no effect.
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
    name: String,
    inner: Arc<Mutex<StartupInner>>,
    metrics: IndicatorMetrics,
}

/// Read-side indicator produced by [`StartupLatch::pair`].
///
/// Pass this to the probe service builder; query [`status`](Self::status) to
/// read the current startup state.
#[derive(Clone)]
pub struct StartupIndicator {
    name: String,
    inner: Arc<Mutex<StartupInner>>,
}

impl StartupLatch {
    /// Creates a paired write handle and indicator, both starting in `Pending`.
    pub fn pair(name: impl Into<String>) -> (Self, StartupIndicator) {
        let name = name.into();
        let metrics = IndicatorMetrics::new();
        let pending_guard = Some(metrics.track_pending(&name));
        let inner = Arc::new(Mutex::new(StartupInner {
            started: false,
            pending_guard,
        }));
        (
            StartupLatch {
                name: name.clone(),
                inner: Arc::clone(&inner),
                metrics,
            },
            StartupIndicator { name, inner },
        )
    }

    /// Permanently transitions the indicator to [`Healthy`](crate::IndicatorStatus::Healthy).
    ///
    /// Calling this more than once has no effect.
    pub fn mark_started(&self) {
        let mut inner = self.inner.lock().expect("startup lock poisoned");
        if !inner.started {
            self.metrics
                .record_transition(&self.name, STARTUP_PROBE_TYPE, "pending", "started");
            inner.pending_guard = None;
            self.metrics.log_startup_fired(&self.name);
            inner.started = true;
        }
    }
}

impl StartupIndicator {
    /// Returns the name this indicator was created with.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns [`IndicatorStatus::Healthy`] once started, [`IndicatorStatus::Pending`] before.
    pub fn status(&self) -> IndicatorStatus {
        let inner = self.inner.lock().expect("startup lock poisoned");
        if inner.started {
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
        assert_eq!(indicator.status(), IndicatorStatus::Healthy);
    }

    #[test]
    fn name_is_preserved() {
        let (_latch, indicator) = StartupLatch::pair("init");
        assert_eq!(indicator.name(), "init");
    }
}

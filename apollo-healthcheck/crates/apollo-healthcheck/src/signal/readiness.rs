use std::mem;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use tokio::time::Instant;

use crate::indicator::{IndicatorStatus, ReadinessState};
use apollo_opentelemetry::metrics::TrackGuard;

use crate::telemetry::{IndicatorMetrics, READINESS_PROBE_TYPE};

/// Default TTL applied when using [`ReadinessSignal::pair`].
const DEFAULT_READINESS_TTL: Duration = Duration::from_secs(30);

#[derive(Default)]
enum Cmd {
    #[default]
    None,
    SetUnhealthy {
        reason: String,
        since: SystemTime,
        reported_at: Instant,
    },
    Clear,
}

/// Write handle for a readiness indicator.
///
/// Call [`ReadinessSignal::pair`] to create a paired write handle and indicator.
/// All clones of this handle drive the same underlying indicator.
///
/// Readiness tracks whether a component can accept traffic. After
/// [`report_unhealthy`](Self::report_unhealthy) is called, the indicator stays unhealthy
/// for the duration of the TTL. Each subsequent `report_unhealthy` call resets the window.
/// Once the TTL elapses with no further signal the indicator auto-recovers to healthy.
/// Call [`clear`](Self::clear) to recover immediately without waiting.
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
    pending: Arc<Mutex<Cmd>>,
}

/// Read-side indicator produced by [`ReadinessSignal::pair`].
///
/// Pass this to the probe service builder; query [`status`](Self::status) to
/// read the current health state.
pub struct ReadinessIndicator {
    name: String,
    pending: Arc<Mutex<Cmd>>,
    state: Mutex<ReadinessState>,
    metrics: IndicatorMetrics,
    telemetry: Mutex<ReadinessTelemetry>,
}

struct ReadinessTelemetry {
    previously_observed_unhealthy: bool,
    unhealthy_guard: Option<TrackGuard<i64>>,
}

impl ReadinessSignal {
    /// Creates a paired write handle and indicator with the default recovery TTL of 30 seconds.
    pub fn pair(name: impl Into<String>) -> (Self, ReadinessIndicator) {
        Self::pair_with_ttl(name, DEFAULT_READINESS_TTL)
    }

    /// Creates a paired write handle and indicator with a custom recovery TTL.
    ///
    /// Each `report_unhealthy` call resets the recovery window to `ttl` from now.
    pub(crate) fn pair_with_ttl(
        name: impl Into<String>,
        ttl: Duration,
    ) -> (Self, ReadinessIndicator) {
        let pending = Arc::new(Mutex::new(Cmd::default()));
        let indicator = ReadinessIndicator {
            name: name.into(),
            pending: Arc::clone(&pending),
            state: Mutex::new(ReadinessState::new(ttl)),
            metrics: IndicatorMetrics::new(),
            telemetry: Mutex::new(ReadinessTelemetry {
                previously_observed_unhealthy: false,
                unhealthy_guard: None,
            }),
        };
        (ReadinessSignal { pending }, indicator)
    }

    /// Marks the component unhealthy, recording `reason` and resetting the recovery TTL.
    pub fn report_unhealthy(&self, reason: impl Into<String>) {
        *self.pending.lock().expect("readiness signal lock poisoned") = Cmd::SetUnhealthy {
            reason: reason.into(),
            since: SystemTime::now(),
            reported_at: Instant::now(),
        };
    }

    /// Clears the unhealthy state, transitioning the indicator to healthy immediately.
    pub fn clear(&self) {
        *self.pending.lock().expect("readiness signal lock poisoned") = Cmd::Clear;
    }
}

impl ReadinessIndicator {
    /// Returns the name this indicator was created with.
    pub fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn set_ttl(&self, ttl: std::time::Duration) {
        self.state
            .lock()
            .expect("readiness state lock poisoned")
            .set_ttl(ttl);
    }

    /// Returns the current health state.
    pub fn status(&self) -> IndicatorStatus {
        let cmd = mem::take(&mut *self.pending.lock().expect("readiness signal lock poisoned"));
        let was_cleared = matches!(cmd, Cmd::Clear);
        let mut reported_reason = None;
        let mut state = self.state.lock().expect("readiness state lock poisoned");
        match cmd {
            Cmd::SetUnhealthy {
                reason,
                since,
                reported_at,
            } => {
                reported_reason = Some(reason.clone());
                state.set_unhealthy(reason, since, reported_at);
            }
            Cmd::Clear => state.clear(),
            Cmd::None => {}
        }
        let status = state.status();
        drop(state);

        let mut tel = self
            .telemetry
            .lock()
            .expect("readiness telemetry lock poisoned");

        match (&status, tel.previously_observed_unhealthy) {
            (IndicatorStatus::Unhealthy { reason, .. }, false) => {
                self.observe_unhealthy(&mut tel, reason);
            }
            (IndicatorStatus::Unhealthy { .. }, true) => {}
            (_, true) => {
                // Recovery method: a Clear command in this cycle = explicit; otherwise TTL.
                let recovery = if was_cleared { "explicit" } else { "ttl" };
                self.observe_recovered(&mut tel, recovery);
            }
            (_, false) => {
                // The report's recovery window ended before this check, so it is already
                // healthy. Record the episode anyway: it is the only trace operators get.
                if let Some(reason) = reported_reason {
                    self.observe_unhealthy(&mut tel, &reason);
                    self.observe_recovered(&mut tel, "ttl");
                }
            }
        }

        status
    }

    fn observe_unhealthy(&self, tel: &mut ReadinessTelemetry, reason: &str) {
        let name = self.name.as_str();
        self.metrics
            .record_transition(name, READINESS_PROBE_TYPE, "healthy", "unhealthy");
        tel.unhealthy_guard = Some(self.metrics.track_unhealthy(name, READINESS_PROBE_TYPE));
        self.metrics
            .log_unhealthy(name, READINESS_PROBE_TYPE, reason);
        tel.previously_observed_unhealthy = true;
    }

    fn observe_recovered(&self, tel: &mut ReadinessTelemetry, recovery: &'static str) {
        let name = self.name.as_str();
        self.metrics
            .record_transition(name, READINESS_PROBE_TYPE, "unhealthy", "healthy");
        tel.unhealthy_guard = None;
        self.metrics
            .log_recovered(name, READINESS_PROBE_TYPE, recovery);
        tel.previously_observed_unhealthy = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use apollo_opentelemetry_test::{TelemetryContext, assert_log, assert_metric};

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
        assert!(matches!(
            indicator.status(),
            IndicatorStatus::Unhealthy { .. }
        ));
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

    #[tokio::test(start_paused = true)]
    async fn ttl_recovery_emits_recovery_method_ttl_log() {
        let ctx = TelemetryContext::new();
        let ttl = Duration::from_millis(30);
        let (signal, indicator) = ReadinessSignal::pair_with_ttl("backpressure", ttl);

        signal.report_unhealthy("overloaded");
        indicator.status(); // unhealthy — TTL has not yet elapsed

        tokio::time::advance(ttl + Duration::from_millis(1)).await;
        indicator.status(); // healthy — TTL elapsed, recovery.method = "ttl"

        assert_log!(
            ctx,
            "indicator recovered",
            level = log::Level::Info,
            "apollo.health.indicator.name" = "backpressure",
            "apollo.health.indicator.type" = "readiness",
            "apollo.health.indicator.recovery_method" = "ttl",
        );
    }

    #[tokio::test(start_paused = true)]
    async fn recovery_window_starts_at_the_report() {
        let ttl = Duration::from_secs(30);
        let (signal, indicator) = ReadinessSignal::pair_with_ttl("probe", ttl);

        signal.report_unhealthy("overloaded");
        tokio::time::advance(ttl).await;

        assert_eq!(indicator.status(), IndicatorStatus::Healthy);
    }

    #[tokio::test(start_paused = true)]
    async fn report_expired_before_the_next_check_is_still_recorded() {
        let ctx = TelemetryContext::new();
        let (signal, indicator) = ReadinessSignal::pair_with_ttl("probe", Duration::from_secs(5));

        signal.report_unhealthy("overloaded");
        tokio::time::advance(Duration::from_secs(10)).await;

        assert_eq!(indicator.status(), IndicatorStatus::Healthy);
        for (from, to) in [("healthy", "unhealthy"), ("unhealthy", "healthy")] {
            assert_metric!(
                ctx,
                "apollo.health.indicator.transitions",
                "apollo.health.indicator.name" = "probe",
                "apollo.health.indicator.type" = "readiness",
                "apollo.health.indicator.state.from" = from,
                "apollo.health.indicator.state.to" = to,
            );
        }
        assert_metric!(
            ctx,
            "apollo.health.indicator.states",
            value: 0_i64,
            "apollo.health.indicator.name" = "probe",
            "apollo.health.indicator.type" = "readiness",
            "apollo.health.indicator.state" = "unhealthy",
        );
        assert_log!(
            ctx,
            "indicator unhealthy",
            level = log::Level::Warn,
            "apollo.health.indicator.name" = "probe",
            "apollo.health.indicator.reason" = "overloaded",
        );
        assert_log!(
            ctx,
            "indicator recovered",
            level = log::Level::Info,
            "apollo.health.indicator.name" = "probe",
            "apollo.health.indicator.recovery_method" = "ttl",
        );
    }

    #[test]
    fn successive_report_unhealthy_keeps_only_the_latest_reason() {
        let (signal, indicator) = ReadinessSignal::pair("test");
        signal.report_unhealthy("first");
        signal.report_unhealthy("second");
        signal.report_unhealthy("third");
        match indicator.status() {
            IndicatorStatus::Unhealthy { reason, .. } => assert_eq!(reason, "third"),
            other => panic!("expected Unhealthy, got {other:?}"),
        }
    }

    #[test]
    fn report_unhealthy_after_clear_without_polling_wins() {
        let (signal, indicator) = ReadinessSignal::pair("test");
        signal.clear();
        signal.report_unhealthy("late");
        assert!(matches!(
            indicator.status(),
            IndicatorStatus::Unhealthy { .. }
        ));
    }
}

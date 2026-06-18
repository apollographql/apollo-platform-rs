//! Circuit breaker state machine.
//!
//! [`Circuit`] tracks the three standard states — Closed, Open, and HalfOpen —
//! using a count-based sliding window for the failure-rate trip and a separate
//! counter for the consecutive-failure fast path. Wrap in a `Mutex` to share
//! across threads.
//!
//! All time-sensitive transitions receive `now: Instant` from the caller,
//! keeping the struct free of wall-clock calls and straightforward to test.

use std::sync::Arc;
use std::time::{Duration, Instant};

use apollo_opentelemetry::default_instrumentation_scope;
use opentelemetry::metrics::{Counter, Gauge};
use opentelemetry::trace::TraceContextExt as _;
use opentelemetry::{Context, KeyValue};

const STATE_GAUGE: &str = "apollo.qos.circuit_breaker.state";
const STATE_TRANSITIONS_COUNTER: &str = "apollo.qos.circuit_breaker.state.transitions";
const ATTR_NAME: &str = "apollo.qos.circuit_breaker.name";
const ATTR_STATE_FROM: &str = "apollo.qos.circuit_breaker.state.from";
const ATTR_STATE_TO: &str = "apollo.qos.circuit_breaker.state.to";
const STATE_CHANGED_EVENT: &str = "apollo.qos.circuit_breaker.state.changed";

/// Source of the current time, injected by the caller.
pub(crate) trait Clock: Send + Sync + 'static {
    fn now(&self) -> Instant;
}

/// Production clock backed by [`Instant::now`].
pub(crate) struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }
}

/// Manually-advanced clock for tests.
#[cfg(test)]
pub(crate) struct ManualClock(std::sync::Mutex<Instant>);

#[cfg(test)]
impl ManualClock {
    pub(crate) fn new() -> Self {
        Self(std::sync::Mutex::new(Instant::now()))
    }

    pub(crate) fn advance(&self, d: Duration) {
        *self.0.lock().unwrap() += d;
    }
}

#[cfg(test)]
impl Clock for ManualClock {
    fn now(&self) -> Instant {
        *self.0.lock().unwrap()
    }
}

/// Outcome of [`Circuit::try_permit`].
pub(crate) enum Permit {
    /// Request forwarded to the inner service; circuit is closed.
    Allowed,
    /// Request forwarded as a half-open probe.
    Probe,
    Rejected {
        /// Ceiling of the remaining wait, in whole seconds.
        retry_after_secs: u64,
    },
}

/// Observable state of the circuit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CircuitState {
    Closed,
    Open,
    HalfOpen,
}

impl CircuitState {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            CircuitState::Closed => "closed",
            CircuitState::Open => "open",
            CircuitState::HalfOpen => "half_open",
        }
    }

    fn gauge_value(self) -> u64 {
        match self {
            CircuitState::Closed => 0,
            CircuitState::HalfOpen => 1,
            CircuitState::Open => 2,
        }
    }
}

/// Circuit breaker state machine.
///
/// Transitions are triggered by three calls:
/// - [`try_permit`](Circuit::try_permit): gate each incoming request.
/// - [`record_success`](Circuit::record_success): call after a successful response.
/// - [`record_failure`](Circuit::record_failure): call after an error response.
///
/// The circuit opens when either:
/// - `consecutive_failures_threshold` consecutive failures occur (fast path); or
/// - `min_requests` have been seen and the failure rate ≥ `failure_rate_threshold`.
///
/// After `open_duration`, one probe is allowed through. A successful probe
/// closes the circuit; a failed probe restarts the timer.
pub(crate) struct Circuit {
    state: CircuitState,
    // Count-based sliding window; reset on state transitions to/from Open.
    // Both fields use saturating arithmetic. Saturation at u32::MAX is unreachable in
    // practice because the consecutive-failure threshold trips the circuit well before
    // 4 billion in-window requests accumulate without a state transition.
    failure_count: u32,
    total_count: u32,
    // Consecutive-failure fast path; reset on any success.
    consecutive_failures: u32,
    // Set when transitioning to Open; used to compute the probe deadline.
    opened_at: Option<Instant>,
    // True once a probe has been dispatched in HalfOpen.
    probe_in_flight: bool,
    // Config (copied in at construction).
    min_requests: u32,
    failure_rate_threshold: f64,
    consecutive_failures_threshold: u32,
    open_duration: Duration,
    // Telemetry instruments, updated on every state transition.
    name: Arc<str>,
    state_gauge: Gauge<u64>,
    transition_counter: Counter<u64>,
}

impl Circuit {
    pub(crate) fn new(
        name: &str,
        min_requests: u32,
        failure_rate_threshold: f64,
        consecutive_failures_threshold: u32,
        open_duration: Duration,
    ) -> Self {
        let meter =
            opentelemetry::global::meter_with_scope(default_instrumentation_scope!().clone());
        let state_gauge = meter.u64_gauge(STATE_GAUGE).build();
        let transition_counter = meter
            .u64_counter(STATE_TRANSITIONS_COUNTER)
            .with_unit("{transition}")
            .build();
        Self {
            state: CircuitState::Closed,
            failure_count: 0,
            total_count: 0,
            consecutive_failures: 0,
            opened_at: None,
            probe_in_flight: false,
            min_requests,
            failure_rate_threshold,
            consecutive_failures_threshold,
            open_duration,
            name: Arc::from(name),
            state_gauge,
            transition_counter,
        }
    }

    pub(crate) fn state(&self) -> CircuitState {
        self.state
    }

    /// Returns `true` when the next [`try_permit`] call would produce [`Permit::Rejected`].
    ///
    /// Used by [`poll_ready`] to avoid acquiring inner-service readiness for requests that
    /// will be fast-failed by the circuit, preserving the Tower contract that every
    /// successful `poll_ready` is paired with exactly one `call`.
    pub(crate) fn would_reject(&self, now: Instant) -> bool {
        match self.state {
            CircuitState::Closed => false,
            CircuitState::HalfOpen => self.probe_in_flight,
            CircuitState::Open => {
                let opened_at = self.opened_at.expect("opened_at set when Open");
                now.duration_since(opened_at) < self.open_duration
            }
        }
    }

    /// Attempt to acquire a permit for one request.
    ///
    /// When the circuit is Open and `open_duration` has elapsed, transitions to
    /// HalfOpen and allows the current request through as the probe.
    pub(crate) fn try_permit(&mut self, now: Instant) -> Permit {
        match self.state {
            CircuitState::Closed => Permit::Allowed,

            CircuitState::Open => {
                let opened_at = self.opened_at.expect("opened_at set when Open");
                let elapsed = now.duration_since(opened_at);
                if elapsed >= self.open_duration {
                    self.enter_half_open();
                    Permit::Probe
                } else {
                    let remaining = self.open_duration.saturating_sub(elapsed);
                    Permit::Rejected {
                        retry_after_secs: remaining.as_secs()
                            + u64::from(remaining.subsec_nanos() > 0),
                    }
                }
            }

            CircuitState::HalfOpen => {
                if !self.probe_in_flight {
                    self.probe_in_flight = true;
                    Permit::Probe
                } else {
                    // A probe is already in flight. The actual wait is however long that
                    // probe takes — potentially milliseconds — so returning open_duration
                    // would massively over-estimate. Use 1 s as the smallest honest hint.
                    Permit::Rejected {
                        retry_after_secs: 1,
                    }
                }
            }
        }
    }

    /// Record a successful call.
    ///
    /// In HalfOpen: closes the circuit and resets the failure window.
    pub(crate) fn record_success(&mut self) {
        self.consecutive_failures = 0;
        match self.state {
            CircuitState::Closed => {
                self.total_count = self.total_count.saturating_add(1);
            }
            CircuitState::HalfOpen => {
                self.enter_closed();
            }
            CircuitState::Open => {}
        }
    }

    /// Record a failed call.
    ///
    /// In Closed: increments counters and opens if either trip condition is met.
    /// In HalfOpen: reopens the circuit and restarts the open timer.
    pub(crate) fn record_failure(&mut self, now: Instant) {
        self.consecutive_failures = self.consecutive_failures.saturating_add(1);
        match self.state {
            CircuitState::Closed => {
                self.failure_count = self.failure_count.saturating_add(1);
                self.total_count = self.total_count.saturating_add(1);
                if self.should_open() {
                    self.enter_open(now);
                }
            }
            CircuitState::HalfOpen => {
                self.enter_open(now);
            }
            CircuitState::Open => {}
        }
    }

    fn should_open(&self) -> bool {
        if self.consecutive_failures >= self.consecutive_failures_threshold {
            return true;
        }
        self.total_count >= self.min_requests && {
            let rate = self.failure_count as f64 / self.total_count as f64;
            rate >= self.failure_rate_threshold
        }
    }

    fn enter_open(&mut self, now: Instant) {
        let from = self.state;
        self.state = CircuitState::Open;
        self.opened_at = Some(now);
        self.probe_in_flight = false;
        self.record_transition(from);
    }

    fn enter_half_open(&mut self) {
        let from = self.state;
        self.state = CircuitState::HalfOpen;
        // Reset the window so re-entry to Closed starts fresh.
        self.failure_count = 0;
        self.total_count = 0;
        self.consecutive_failures = 0;
        self.probe_in_flight = true;
        self.record_transition(from);
    }

    fn enter_closed(&mut self) {
        let from = self.state;
        self.state = CircuitState::Closed;
        self.opened_at = None;
        self.probe_in_flight = false;
        self.failure_count = 0;
        self.total_count = 0;
        self.consecutive_failures = 0;
        self.record_transition(from);
    }

    fn record_transition(&self, from: CircuitState) {
        let from_str = from.as_str();
        let to_str = self.state.as_str();

        self.state_gauge.record(
            self.state.gauge_value(),
            &[KeyValue::new(ATTR_NAME, self.name.clone())],
        );
        self.transition_counter.add(
            1,
            &[
                KeyValue::new(ATTR_NAME, self.name.clone()),
                KeyValue::new(ATTR_STATE_FROM, from_str),
                KeyValue::new(ATTR_STATE_TO, to_str),
            ],
        );
        Context::current().span().add_event(
            STATE_CHANGED_EVENT,
            vec![
                KeyValue::new(ATTR_NAME, self.name.clone()),
                KeyValue::new(ATTR_STATE_FROM, from_str),
                KeyValue::new(ATTR_STATE_TO, to_str),
            ],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    fn open_duration() -> Duration {
        Duration::from_secs(30)
    }

    /// Circuit with a rate-based trip (min_requests=3, threshold=0.5) and a high consecutive
    /// threshold (100) so the rate path governs.
    fn rate_circuit() -> Circuit {
        Circuit::new("test", 3, 0.5, 100, open_duration())
    }

    /// Circuit with a consecutive-failure trip (threshold=3) and a high min_requests (1000) so
    /// the consecutive path governs.
    fn consecutive_circuit() -> Circuit {
        Circuit::new("test", 1000, 0.5, 3, open_duration())
    }

    // ── Closed state ─────────────────────────────────────────────────────────

    #[test]
    fn closed_stays_closed_below_min_requests() {
        let mut c = rate_circuit(); // min_requests=3
        let t = Instant::now();
        c.record_failure(t);
        c.record_failure(t);
        assert_eq!(c.state(), CircuitState::Closed);
    }

    #[test]
    fn closed_opens_when_rate_meets_threshold_at_min_requests() {
        let mut c = rate_circuit(); // min_requests=3, threshold=0.5
        let t = Instant::now();
        c.record_failure(t); // 1/1, total < 3
        c.record_failure(t); // 2/2, total < 3
        assert_eq!(c.state(), CircuitState::Closed);
        c.record_failure(t); // 3/3 = 100% >= 50%, total == min_requests → Open
        assert_eq!(c.state(), CircuitState::Open);
    }

    #[test]
    fn closed_stays_closed_when_rate_below_threshold() {
        // 1 failure + 3 successes = 25% < 50% threshold, at 4 total == min_requests
        let mut c = Circuit::new("test", 4, 0.5, 100, open_duration());
        let t = Instant::now();
        c.record_failure(t);
        c.record_success();
        c.record_success();
        c.record_success(); // 4 total, 25% failure rate
        assert_eq!(c.state(), CircuitState::Closed);
    }

    // ── Open state ───────────────────────────────────────────────────────────

    #[test]
    fn open_rejects_before_duration_elapses() {
        let mut c = Circuit::new("test", 1, 0.5, 100, open_duration());
        let t = Instant::now();
        c.record_failure(t);
        assert_eq!(c.state(), CircuitState::Open);

        assert!(matches!(
            c.try_permit(t + Duration::from_secs(15)),
            Permit::Rejected { .. }
        ));
    }

    #[test]
    fn open_allows_probe_after_duration_and_transitions_to_half_open() {
        let mut c = Circuit::new("test", 1, 0.5, 100, open_duration());
        let t = Instant::now();
        c.record_failure(t);

        assert!(matches!(
            c.try_permit(t + Duration::from_secs(31)),
            Permit::Probe
        ));
        assert_eq!(c.state(), CircuitState::HalfOpen);
    }

    #[test]
    fn open_rejects_second_request_while_probe_is_in_flight() {
        let mut c = Circuit::new("test", 1, 0.5, 100, open_duration());
        let t = Instant::now();
        c.record_failure(t);

        let t_after = t + Duration::from_secs(31);
        assert!(matches!(c.try_permit(t_after), Permit::Probe));
        assert!(matches!(c.try_permit(t_after), Permit::Rejected { .. }));
    }

    // ── HalfOpen state ───────────────────────────────────────────────────────

    #[test]
    fn half_open_closes_on_probe_success() {
        let mut c = Circuit::new("test", 1, 0.5, 100, open_duration());
        let t = Instant::now();
        c.record_failure(t);
        c.try_permit(t + Duration::from_secs(31)); // → HalfOpen, probe dispatched
        c.record_success(); // → Closed
        assert_eq!(c.state(), CircuitState::Closed);
    }

    #[test]
    fn failure_window_resets_after_successful_probe() {
        // min_requests=3; need 3 failures to trip after recovery
        let mut c = Circuit::new("test", 3, 0.5, 100, open_duration());
        let t = Instant::now();
        for _ in 0..3 {
            c.record_failure(t);
        }
        c.try_permit(t + Duration::from_secs(31)); // → HalfOpen
        c.record_success(); // → Closed, window reset

        // Only 2 failures after reset: below min_requests(3), no trip
        c.record_failure(t);
        c.record_failure(t);
        assert_eq!(c.state(), CircuitState::Closed);
    }

    #[test]
    fn half_open_reopens_on_probe_failure_and_restarts_timer() {
        let mut c = Circuit::new("test", 1, 0.5, 100, open_duration());
        let t0 = Instant::now();
        c.record_failure(t0); // Open at t0

        let t1 = t0 + Duration::from_secs(31);
        c.try_permit(t1); // → HalfOpen
        c.record_failure(t1); // → Open, timer restarts at t1

        assert_eq!(c.state(), CircuitState::Open);
        // Still rejected before the new open_duration elapses from t1
        assert!(matches!(
            c.try_permit(t1 + Duration::from_secs(15)),
            Permit::Rejected { .. }
        ));
        // Probe allowed once the new open_duration elapses
        assert!(matches!(
            c.try_permit(t1 + Duration::from_secs(31)),
            Permit::Probe
        ));
    }

    // ── Consecutive-failure fast path ─────────────────────────────────────────

    #[test]
    fn trips_immediately_on_consecutive_failures() {
        let mut c = consecutive_circuit(); // threshold=3
        let t = Instant::now();
        c.record_failure(t); // 1 consecutive
        c.record_failure(t); // 2 consecutive
        assert_eq!(c.state(), CircuitState::Closed);
        c.record_failure(t); // 3 >= threshold → Open
        assert_eq!(c.state(), CircuitState::Open);
    }

    #[test]
    fn success_resets_consecutive_counter() {
        let mut c = consecutive_circuit(); // threshold=3
        let t = Instant::now();
        c.record_failure(t);
        c.record_failure(t);
        c.record_success(); // resets to 0
        c.record_failure(t); // 1 after reset
        c.record_failure(t); // 2
        assert_eq!(c.state(), CircuitState::Closed); // only 2 consecutive
        c.record_failure(t); // 3 → Open
        assert_eq!(c.state(), CircuitState::Open);
    }

    // ── Concurrency ──────────────────────────────────────────────────────────

    #[test]
    fn concurrent_access_is_safe() {
        let circuit = Arc::new(Mutex::new(Circuit::new(
            "test",
            10,
            0.5,
            5,
            Duration::from_secs(1),
        )));
        let handles: Vec<_> = (0..8)
            .map(|i| {
                let c = Arc::clone(&circuit);
                std::thread::spawn(move || {
                    for _ in 0..100 {
                        let now = Instant::now();
                        let mut locked = c.lock().unwrap();
                        let _ = locked.try_permit(now);
                        if i % 2 == 0 {
                            locked.record_failure(now);
                        } else {
                            locked.record_success();
                        }
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().expect("thread should not panic");
        }
    }
}

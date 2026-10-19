//! Circuit breaker state machine.
//!
//! [`Circuit`] tracks the three standard states — Closed, Open, and HalfOpen —
//! using a count-based sliding window for the failure-rate trip and a separate
//! counter for the consecutive-failure fast path. Wrap in a `Mutex` to share
//! across threads.
//!
//! All time-sensitive transitions receive `now: Instant` from the caller,
//! keeping the struct free of wall-clock calls and straightforward to test.
//! The instant is a [`tokio::time::Instant`], so tests that drive the layer
//! can move time with [`tokio::time::advance`].

mod window;

use std::sync::Arc;
use std::time::Duration;

use tokio::time::Instant;
use window::SlidingWindow;

use apollo_opentelemetry::default_instrumentation_scope;
use apollo_opentelemetry::metrics::{TrackGuard, UpDownCounterExt as _};
use opentelemetry::metrics::Counter;
use opentelemetry::trace::TraceContextExt as _;
use opentelemetry::{Context, KeyValue};

use super::{ATTR_NAME, CircuitBreakerConfig, STATE};

const TRANSITIONS_COUNTER: &str = "apollo.qos.circuit_breaker.transitions";
const ATTR_TRANSITION_FROM: &str = "apollo.qos.circuit_breaker.transition.from";
const ATTR_TRANSITION_TO: &str = "apollo.qos.circuit_breaker.transition.to";
const TRANSITION_EVENT: &str = "apollo.qos.circuit_breaker.transition";

/// Identifies the epoch a permit was issued in.
///
/// Every state transition starts a new epoch, as does a dropped probe, so an outcome
/// reported against a stale generation belongs to a request the circuit has already moved
/// on from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Generation(u64);

/// Outcome of [`Circuit::try_permit`].
pub(crate) enum Permit {
    /// Request forwarded to the inner service; circuit is closed.
    Allowed(Generation),
    /// Request forwarded as a half-open probe.
    Probe(Generation),
    Rejected {
        /// Ceiling of the remaining wait, in whole seconds.
        retry_after_secs: u64,
    },
}

/// A state change waiting to be recorded on the span covering the request that caused it.
///
/// The circuit itself has no span to write to: a transition taken while admitting a request
/// happens before that request's span exists, so the caller attaches the event once it does.
pub(crate) struct StateChange {
    attributes: Vec<KeyValue>,
}

impl StateChange {
    /// Add the change as an event on the currently active span.
    pub(crate) fn record_on_current_span(self) {
        Context::current()
            .span()
            .add_event(TRANSITION_EVENT, self.attributes);
    }
}

/// Ceiling of `remaining` in whole seconds, never below one — a `Retry-After: 0` invites an
/// immediate retry the circuit would only reject again.
fn retry_after_secs(remaining: Duration) -> u64 {
    (remaining.as_secs() + u64::from(remaining.subsec_nanos() > 0)).max(1)
}

/// Lock the circuit, recovering from a mutex poisoned by an unrelated panic.
///
/// A panic cannot leave the circuit inconsistent — at worst a single outcome went
/// unrecorded — so aborting the process would be a far worse outcome than carrying on.
pub(crate) fn lock(circuit: &std::sync::Mutex<Circuit>) -> std::sync::MutexGuard<'_, Circuit> {
    circuit
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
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
/// closes the circuit. A failed probe reopens the circuit and restarts the
/// timer, as does one still in flight `open_duration` after dispatch. The probe
/// decides alone, so no counter feeds either, and the deadline is what stops a
/// hang stranding the circuit in HalfOpen. A probe dropped before it reports
/// says nothing about the dependency, so it releases its permit instead: the
/// circuit stays HalfOpen and the next request becomes the probe.
pub(crate) struct Circuit {
    state: CircuitState,
    // Most recent outcomes; cleared whenever the circuit re-enters HalfOpen or Closed, so a
    // recovered circuit is judged on fresh traffic only.
    window: SlidingWindow,
    // Consecutive-failure fast path; reset on any success.
    consecutive_failures: u32,
    // Bumped on every transition and dropped probe, so outcomes from a superseded epoch can
    // be discarded.
    generation: Generation,
    // In Open, when the circuit opened, dating the probe deadline. In HalfOpen, when the
    // outstanding probe was dispatched, or `None` once a dropped probe has released its
    // permit. Always `None` while Closed.
    state_since: Option<Instant>,
    // Most recent transition, until the caller takes it for the request's span.
    pending_state_change: Option<StateChange>,
    // Config (copied in at construction).
    min_requests: u32,
    failure_rate_threshold: f64,
    consecutive_failures_threshold: u32,
    open_duration: Duration,
    // Telemetry, updated on every state transition.
    name: Arc<str>,
    // Holds the state the circuit is in at 1 and the other two at 0, and drops all three to 0
    // when the circuit is torn down.
    state_tracker: TrackGuard<i64>,
    transition_counter: Counter<u64>,
}

impl Circuit {
    pub(crate) fn new(name: &str, config: &CircuitBreakerConfig) -> Self {
        let meter =
            opentelemetry::global::meter_with_scope(default_instrumentation_scope!().clone());
        let transition_counter = meter
            .u64_counter(TRANSITIONS_COUNTER)
            .with_description("Number of circuit breaker state transitions")
            .with_unit("{transition}")
            .build();
        let name: Arc<str> = Arc::from(name);
        let state_counter = meter
            .i64_up_down_counter(STATE)
            .with_description("Whether a circuit breaker is in the labelled state")
            .with_unit("1")
            .build();
        // Report the states the circuit is not in as zero from the start, so a consumer summing
        // by state sees all three from the first export rather than only once the circuit has
        // been in them.
        for state in [CircuitState::Open, CircuitState::HalfOpen] {
            state_counter.add(
                0,
                &[
                    KeyValue::new(ATTR_NAME, name.clone()),
                    KeyValue::new(STATE, state.as_str()),
                ],
            );
        }
        let state_tracker = state_counter.track([
            KeyValue::new(ATTR_NAME, name.clone()),
            KeyValue::new(STATE, CircuitState::Closed.as_str()),
        ]);
        Self {
            state: CircuitState::Closed,
            window: SlidingWindow::new(config.window_size),
            consecutive_failures: 0,
            generation: Generation(0),
            state_since: None,
            pending_state_change: None,
            min_requests: config.min_requests.get(),
            failure_rate_threshold: config.failure_rate_threshold,
            consecutive_failures_threshold: config.consecutive_failures.get(),
            open_duration: *config.open_duration,
            name,
            state_tracker,
            transition_counter,
        }
    }

    pub(crate) fn state(&self) -> CircuitState {
        self.state
    }

    /// Returns `true` when the next [`try_permit`] call would produce [`Permit::Rejected`].
    ///
    /// Lets the caller skip acquiring inner-service readiness for requests the circuit will
    /// fast-fail. A caller that skips it must then reject the request with [`reject`] rather
    /// than calling [`try_permit`]: the circuit may have moved on in the meantime, and
    /// dispatching to an inner service that never saw a paired `poll_ready` breaks the Tower
    /// contract.
    ///
    /// [`reject`]: Circuit::reject
    /// [`try_permit`]: Circuit::try_permit
    pub(crate) fn would_reject(&self, now: Instant) -> bool {
        match self.state {
            CircuitState::Closed => false,
            // A probe is in flight, or is stranded past its deadline. Either way the request
            // is rejected, so there is nothing to gain from acquiring inner readiness first —
            // `reject` moves a stranded probe on without needing it. Once a dropped probe has
            // released its permit, the next request becomes the probe.
            CircuitState::HalfOpen => self.state_since.is_some(),
            CircuitState::Open => {
                let opened_at = self.state_since.expect("state_since set when Open");
                now.duration_since(opened_at) < self.open_duration
            }
        }
    }

    /// Rejection for a request the inner service must not receive.
    ///
    /// Reopens the circuit when the outstanding probe has passed its deadline; otherwise
    /// leaves the circuit untouched.
    pub(crate) fn reject(&mut self, now: Instant) -> Permit {
        self.expire_stranded_probe(now);
        let remaining = match (self.state, self.state_since) {
            (CircuitState::Open, Some(opened_at)) => self
                .open_duration
                .saturating_sub(now.duration_since(opened_at)),
            _ => Duration::ZERO,
        };
        Permit::Rejected {
            retry_after_secs: retry_after_secs(remaining),
        }
    }

    /// Attempt to acquire a permit for one request.
    ///
    /// When the circuit is Open and `open_duration` has elapsed, transitions to
    /// HalfOpen and allows the current request through as the probe. In HalfOpen with no
    /// probe outstanding, allows the current request through as the probe. When a probe has
    /// been outstanding for `open_duration` without reporting, reopens the circuit.
    pub(crate) fn try_permit(&mut self, now: Instant) -> Permit {
        self.expire_stranded_probe(now);
        match self.state {
            CircuitState::Closed => Permit::Allowed(self.generation),

            CircuitState::Open => {
                let opened_at = self.state_since.expect("state_since set when Open");
                let elapsed = now.duration_since(opened_at);
                if elapsed >= self.open_duration {
                    self.enter_half_open(now);
                    Permit::Probe(self.generation)
                } else {
                    Permit::Rejected {
                        retry_after_secs: retry_after_secs(
                            self.open_duration.saturating_sub(elapsed),
                        ),
                    }
                }
            }

            // A probe is already in flight. The actual wait is however long that probe
            // takes — potentially milliseconds — so returning open_duration would massively
            // over-estimate. Use 1 s as the smallest honest hint.
            CircuitState::HalfOpen if self.state_since.is_some() => Permit::Rejected {
                retry_after_secs: 1,
            },

            // A dropped probe released its permit, so this request takes it over.
            CircuitState::HalfOpen => {
                self.state_since = Some(now);
                Permit::Probe(self.generation)
            }
        }
    }

    /// Reopen the circuit when the outstanding probe has passed its deadline.
    ///
    /// The probe has neither reported nor been dropped, so no outcome is ever going to
    /// arrive for it. Reopen rather than leaving the circuit in HalfOpen with no route out.
    fn expire_stranded_probe(&mut self, now: Instant) {
        if let (CircuitState::HalfOpen, Some(dispatched_at)) = (self.state, self.state_since)
            && now.duration_since(dispatched_at) >= self.open_duration
        {
            self.enter_open(now);
        }
    }

    /// Record a successful call made under `generation`.
    ///
    /// In HalfOpen the caller holds the probe, so this closes the circuit.
    pub(crate) fn record_success(&mut self, generation: Generation) {
        if generation != self.generation {
            return;
        }
        self.consecutive_failures = 0;
        match self.state {
            CircuitState::Closed => self.window.record(false),
            CircuitState::HalfOpen => self.enter_closed(),
            // Permits are only issued in Closed or HalfOpen, and every
            // transition bumps the generation, so a current generation rules Open out.
            CircuitState::Open => {}
        }
    }

    /// Record a failed call made under `generation`.
    ///
    /// In Closed: records the outcome and opens if either trip condition is met.
    /// In HalfOpen the caller holds the probe, so this reopens the circuit and restarts
    /// the open timer.
    pub(crate) fn record_failure(&mut self, now: Instant, generation: Generation) {
        if generation != self.generation {
            return;
        }
        match self.state {
            CircuitState::Closed => {
                self.consecutive_failures = self.consecutive_failures.saturating_add(1);
                self.window.record(true);
                if self.should_open() {
                    self.enter_open(now);
                }
            }
            // The probe decides on its own, so no counter feeds this transition.
            CircuitState::HalfOpen => self.enter_open(now),
            // Permits are only issued in Closed or HalfOpen, and every
            // transition bumps the generation, so a current generation rules Open out.
            CircuitState::Open => {}
        }
    }

    /// Release the permit of a call that ends without an outcome: dropped before it reported,
    /// or answered with a response its classifier ignored.
    ///
    /// Neither says anything about the dependency. The Closed state therefore ignores it
    /// entirely, and in HalfOpen the circuit stays put, with no transition, and hands the probe
    /// to the next request. The generation still advances, so nothing the call reports later
    /// can decide the next trial.
    pub(crate) fn release_probe(&mut self, generation: Generation) {
        if self.state != CircuitState::HalfOpen || generation != self.generation {
            return;
        }
        self.state_since = None;
        self.advance_generation();
    }

    /// Take the transition recorded by the most recent call, for the caller to attach to the
    /// span covering the request that caused it.
    ///
    /// Call this under the same lock acquisition as the call that may have transitioned, so a
    /// change cannot be attributed to a concurrent request.
    pub(crate) fn take_state_change(&mut self) -> Option<StateChange> {
        self.pending_state_change.take()
    }

    fn should_open(&self) -> bool {
        if self.consecutive_failures >= self.consecutive_failures_threshold {
            return true;
        }
        self.window.len() >= self.min_requests
            && self.window.failure_rate() >= self.failure_rate_threshold
    }

    fn enter_open(&mut self, now: Instant) {
        let from = self.state;
        self.state = CircuitState::Open;
        self.state_since = Some(now);
        self.record_transition(from);
    }

    fn enter_half_open(&mut self, now: Instant) {
        let from = self.state;
        self.state = CircuitState::HalfOpen;
        self.state_since = Some(now);
        // Discard the pre-trip window so re-entry to Closed starts fresh.
        self.window.clear();
        self.consecutive_failures = 0;
        self.record_transition(from);
    }

    fn enter_closed(&mut self) {
        let from = self.state;
        self.state = CircuitState::Closed;
        self.state_since = None;
        self.window.clear();
        self.consecutive_failures = 0;
        self.record_transition(from);
    }

    fn advance_generation(&mut self) {
        self.generation = Generation(self.generation.0.wrapping_add(1));
    }

    fn record_transition(&mut self, from: CircuitState) {
        self.advance_generation();

        let from_str = from.as_str();
        let to_str = self.state.as_str();

        self.state_tracker.set(KeyValue::new(STATE, to_str));
        self.transition_counter.add(
            1,
            &[
                KeyValue::new(ATTR_NAME, self.name.clone()),
                KeyValue::new(ATTR_TRANSITION_FROM, from_str),
                KeyValue::new(ATTR_TRANSITION_TO, to_str),
            ],
        );
        self.pending_state_change = Some(StateChange {
            attributes: vec![
                KeyValue::new(ATTR_NAME, self.name.clone()),
                KeyValue::new(ATTR_TRANSITION_FROM, from_str),
                KeyValue::new(ATTR_TRANSITION_TO, to_str),
            ],
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::num::NonZeroU32;
    use std::sync::{Arc, Mutex};

    fn nz(value: u32) -> NonZeroU32 {
        NonZeroU32::new(value).expect("non-zero")
    }

    /// Config with an explicit window, so tests state exactly what governs the trip.
    fn config(
        window_size: u32,
        min_requests: u32,
        consecutive_failures: u32,
    ) -> CircuitBreakerConfig {
        CircuitBreakerConfig {
            failure_rate_threshold: 0.5,
            window_size: nz(window_size),
            min_requests: nz(min_requests),
            open_duration: std::time::Duration::from_secs(30).into(),
            consecutive_failures: nz(consecutive_failures),
        }
    }

    fn circuit(window_size: u32, min_requests: u32, consecutive_failures: u32) -> Circuit {
        Circuit::new(
            "test",
            &config(window_size, min_requests, consecutive_failures),
        )
    }

    /// Record against the circuit's current epoch, as an in-flight request from that epoch
    /// would. Tests that care about staleness pass a generation explicitly.
    impl Circuit {
        fn record_success_now(&mut self) {
            self.record_success(self.generation);
        }

        fn record_failure_now(&mut self, now: Instant) {
            self.record_failure(now, self.generation);
        }
    }

    /// Circuit with a rate-based trip (min_requests=3, threshold=0.5) and a high consecutive
    /// threshold (100) so the rate path governs.
    fn rate_circuit() -> Circuit {
        circuit(100, 3, 100)
    }

    /// Circuit with a consecutive-failure trip (threshold=3) and a high min_requests (1000) so
    /// the consecutive path governs.
    fn consecutive_circuit() -> Circuit {
        circuit(1000, 1000, 3)
    }

    // ── Closed state ─────────────────────────────────────────────────────────

    #[test]
    fn closed_stays_closed_below_min_requests() {
        let mut c = rate_circuit(); // min_requests=3
        let t = Instant::now();
        c.record_failure_now(t);
        c.record_failure_now(t);
        assert_eq!(c.state(), CircuitState::Closed);
    }

    #[test]
    fn closed_opens_when_rate_meets_threshold_at_min_requests() {
        let mut c = rate_circuit(); // min_requests=3, threshold=0.5
        let t = Instant::now();
        c.record_failure_now(t); // 1/1, total < 3
        c.record_failure_now(t); // 2/2, total < 3
        assert_eq!(c.state(), CircuitState::Closed);
        c.record_failure_now(t); // 3/3 = 100% >= 50%, total == min_requests → Open
        assert_eq!(c.state(), CircuitState::Open);
    }

    #[test]
    fn closed_stays_closed_when_rate_below_threshold() {
        // 1 failure + 3 successes = 25% < 50% threshold, at 4 total == min_requests
        let mut c = circuit(100, 4, 100);
        let t = Instant::now();
        c.record_failure_now(t);
        c.record_success_now();
        c.record_success_now();
        c.record_success_now(); // 4 total, 25% failure rate
        assert_eq!(c.state(), CircuitState::Closed);
    }

    // ── Open state ───────────────────────────────────────────────────────────

    #[test]
    fn open_rejects_before_duration_elapses() {
        let mut c = circuit(100, 1, 100);
        let t = Instant::now();
        c.record_failure_now(t);
        assert_eq!(c.state(), CircuitState::Open);

        assert!(matches!(
            c.try_permit(t + Duration::from_secs(15)),
            Permit::Rejected { .. }
        ));
    }

    #[test]
    fn open_allows_probe_after_duration_and_transitions_to_half_open() {
        let mut c = circuit(100, 1, 100);
        let t = Instant::now();
        c.record_failure_now(t);

        assert!(matches!(
            c.try_permit(t + Duration::from_secs(31)),
            Permit::Probe(_)
        ));
        assert_eq!(c.state(), CircuitState::HalfOpen);
    }

    #[test]
    fn open_rejects_second_request_while_probe_is_in_flight() {
        let mut c = circuit(100, 1, 100);
        let t = Instant::now();
        c.record_failure_now(t);

        let t_after = t + Duration::from_secs(31);
        assert!(matches!(c.try_permit(t_after), Permit::Probe(_)));
        assert!(matches!(c.try_permit(t_after), Permit::Rejected { .. }));
    }

    // ── HalfOpen state ───────────────────────────────────────────────────────

    #[test]
    fn half_open_closes_on_probe_success() {
        let mut c = circuit(100, 1, 100);
        let t = Instant::now();
        c.record_failure_now(t);
        c.try_permit(t + Duration::from_secs(31)); // → HalfOpen, probe dispatched
        c.record_success_now(); // → Closed
        assert_eq!(c.state(), CircuitState::Closed);
    }

    #[test]
    fn failure_window_resets_after_successful_probe() {
        // min_requests=3; need 3 failures to trip after recovery
        let mut c = circuit(100, 3, 100);
        let t = Instant::now();
        for _ in 0..3 {
            c.record_failure_now(t);
        }
        c.try_permit(t + Duration::from_secs(31)); // → HalfOpen
        c.record_success_now(); // → Closed, window reset

        // Only 2 failures after reset: below min_requests(3), no trip
        c.record_failure_now(t);
        c.record_failure_now(t);
        assert_eq!(c.state(), CircuitState::Closed);
    }

    #[test]
    fn half_open_reopens_on_probe_failure_and_restarts_timer() {
        let mut c = circuit(100, 1, 100);
        let t0 = Instant::now();
        c.record_failure_now(t0); // Open at t0

        let t1 = t0 + Duration::from_secs(31);
        c.try_permit(t1); // → HalfOpen
        c.record_failure_now(t1); // → Open, timer restarts at t1

        assert_eq!(c.state(), CircuitState::Open);
        // Still rejected before the new open_duration elapses from t1
        assert!(matches!(
            c.try_permit(t1 + Duration::from_secs(15)),
            Permit::Rejected { .. }
        ));
        // Probe allowed once the new open_duration elapses
        assert!(matches!(
            c.try_permit(t1 + Duration::from_secs(31)),
            Permit::Probe(_)
        ));
    }

    /// Drives a circuit to HalfOpen with a probe that never reports and is never dropped.
    /// Without a deadline the circuit would sit in HalfOpen rejecting every request for the
    /// rest of the process's life. Returns the circuit and the instant the probe was
    /// dispatched; its deadline is `open_duration` (30s) later.
    fn circuit_with_stranded_probe() -> (Circuit, Instant) {
        let mut c = circuit(100, 1, 100);
        let t0 = Instant::now();
        c.record_failure_now(t0); // → Open at t0

        let dispatched = t0 + Duration::from_secs(31);
        assert!(matches!(c.try_permit(dispatched), Permit::Probe(_)));
        (c, dispatched)
    }

    #[test]
    fn stranded_probe_reopens_the_circuit_on_the_reject_path() {
        let (mut c, dispatched) = circuit_with_stranded_probe();
        let expired = dispatched + Duration::from_secs(30);

        assert!(
            c.would_reject(expired),
            "the request is rejected either way, so inner readiness must still be skipped"
        );
        let Permit::Rejected { retry_after_secs } = c.reject(expired) else {
            panic!("a stranded probe still rejects");
        };
        assert_eq!(c.state(), CircuitState::Open, "the probe counts as failed");
        assert_eq!(retry_after_secs, 30, "the open timer restarted");

        // A fresh probe follows open_duration after the expiry.
        assert!(matches!(
            c.try_permit(expired + Duration::from_secs(31)),
            Permit::Probe(_)
        ));
    }

    #[test]
    fn stranded_probe_reopens_the_circuit_on_the_try_permit_path() {
        let (mut c, dispatched) = circuit_with_stranded_probe();

        let expired = dispatched + Duration::from_secs(30);
        assert!(matches!(c.try_permit(expired), Permit::Rejected { .. }));
        assert_eq!(c.state(), CircuitState::Open, "the probe counts as failed");
    }

    #[test]
    fn probe_in_flight_within_its_deadline_is_left_alone() {
        let (mut c, dispatched) = circuit_with_stranded_probe();
        let in_flight = dispatched + Duration::from_secs(29);

        assert!(c.would_reject(in_flight));
        assert!(matches!(c.reject(in_flight), Permit::Rejected { .. }));
        assert_eq!(c.state(), CircuitState::HalfOpen);
    }

    #[test]
    fn dropped_probe_hands_the_probe_to_the_next_request() {
        let (mut c, dispatched) = circuit_with_stranded_probe();
        let dropped = c.generation;
        drop(c.take_state_change()); // the Open → HalfOpen transition

        c.release_probe(dropped);
        assert_eq!(c.state(), CircuitState::HalfOpen, "no transition on a drop");
        assert!(c.take_state_change().is_none(), "no transition on a drop");
        assert!(
            !c.would_reject(dispatched),
            "the next request needs inner readiness to probe"
        );

        // With no time advanced, the next request takes the probe over under a new epoch.
        let Permit::Probe(next) = c.try_permit(dispatched) else {
            panic!("the released permit goes to the next request");
        };
        assert_ne!(next, dropped, "the dropped call's epoch is spent");
        assert!(
            matches!(c.try_permit(dispatched), Permit::Rejected { .. }),
            "still one probe at a time"
        );
    }

    #[test]
    fn dropped_probe_reporting_late_does_not_decide_the_next_trial() {
        let (mut c, dispatched) = circuit_with_stranded_probe();
        let dropped = c.generation;
        c.release_probe(dropped);
        let Permit::Probe(next) = c.try_permit(dispatched) else {
            panic!("the released permit goes to the next request");
        };

        // The inner call behind the dropped probe completes after the new probe started.
        c.record_success(dropped);
        c.record_failure(dispatched, dropped);
        c.release_probe(dropped);
        assert_eq!(c.state(), CircuitState::HalfOpen);
        assert!(
            c.would_reject(dispatched),
            "the new probe is still outstanding"
        );

        // The new probe alone decides.
        c.record_success(next);
        assert_eq!(c.state(), CircuitState::Closed);
    }

    #[test]
    fn replacement_probe_has_its_own_deadline() {
        let (mut c, dispatched) = circuit_with_stranded_probe();
        c.release_probe(c.generation);

        let replaced = dispatched + Duration::from_secs(20);
        assert!(matches!(c.try_permit(replaced), Permit::Probe(_)));

        // The first probe's deadline has passed, but the replacement's has not.
        let first_deadline = dispatched + Duration::from_secs(30);
        assert!(matches!(c.reject(first_deadline), Permit::Rejected { .. }));
        assert_eq!(c.state(), CircuitState::HalfOpen);

        // The replacement strands in turn, and reopens the circuit.
        let Permit::Rejected { retry_after_secs } = c.reject(replaced + Duration::from_secs(30))
        else {
            panic!("a stranded probe still rejects");
        };
        assert_eq!(c.state(), CircuitState::Open);
        assert_eq!(retry_after_secs, 30, "the open timer restarted");
    }

    #[test]
    fn dropping_a_closed_request_does_not_record_a_failure() {
        let mut c = consecutive_circuit(); // threshold=3
        let t = Instant::now();
        let Permit::Allowed(generation) = c.try_permit(t) else {
            panic!("a closed circuit admits");
        };
        c.release_probe(generation);
        c.record_failure_now(t);
        c.record_failure_now(t);
        assert_eq!(c.state(), CircuitState::Closed);
    }

    // ── Consecutive-failure fast path ─────────────────────────────────────────

    #[test]
    fn trips_immediately_on_consecutive_failures() {
        let mut c = consecutive_circuit(); // threshold=3
        let t = Instant::now();
        c.record_failure_now(t); // 1 consecutive
        c.record_failure_now(t); // 2 consecutive
        assert_eq!(c.state(), CircuitState::Closed);
        c.record_failure_now(t); // 3 >= threshold → Open
        assert_eq!(c.state(), CircuitState::Open);
    }

    #[test]
    fn success_resets_consecutive_counter() {
        let mut c = consecutive_circuit(); // threshold=3
        let t = Instant::now();
        c.record_failure_now(t);
        c.record_failure_now(t);
        c.record_success_now(); // resets to 0
        c.record_failure_now(t); // 1 after reset
        c.record_failure_now(t); // 2
        assert_eq!(c.state(), CircuitState::Closed); // only 2 consecutive
        c.record_failure_now(t); // 3 → Open
        assert_eq!(c.state(), CircuitState::Open);
    }

    // ── Outcome attribution ──────────────────────────────────────────────────

    #[test]
    fn stale_success_does_not_close_a_half_open_circuit() {
        let mut c = circuit(100, 1, 100);
        let t = Instant::now();

        // A request admitted while closed, before anything trips.
        let stale = c.generation;
        c.record_failure_now(t); // → Open
        assert_eq!(c.state(), CircuitState::Open);

        c.try_permit(t + Duration::from_secs(31)); // → HalfOpen, probe dispatched

        // The long-running request from the closed epoch finally succeeds. It says nothing
        // about the downstream's health now, so it must not stand in for the probe.
        c.record_success(stale);
        assert_eq!(c.state(), CircuitState::HalfOpen);
    }

    #[test]
    fn stale_failure_does_not_reopen_a_half_open_circuit() {
        let mut c = circuit(100, 1, 100);
        let t = Instant::now();

        let stale = c.generation;
        c.record_failure_now(t); // → Open

        let t1 = t + Duration::from_secs(31);
        c.try_permit(t1); // → HalfOpen, probe dispatched

        c.record_failure(t1, stale);
        assert_eq!(
            c.state(),
            CircuitState::HalfOpen,
            "the probe is still outstanding"
        );

        // The probe itself still decides the outcome.
        let probe_generation = c.generation;
        c.record_success(probe_generation);
        assert_eq!(c.state(), CircuitState::Closed);
    }

    // ── Window eviction ──────────────────────────────────────────────────────

    #[test]
    fn degraded_downstream_trips_after_a_long_healthy_history() {
        // Defaults: window 100, min_requests 10, threshold 0.5, consecutive 5.
        let mut c = circuit(100, 10, 5);
        let t = Instant::now();

        for _ in 0..10_000 {
            c.record_success_now();
        }

        // 80% failures, but never five in a row, so only the rate path can trip. A window
        // that accumulated for the lifetime of the process would sit far below 50% and
        // leave the circuit closed forever.
        for _ in 0..100 {
            for _ in 0..4 {
                c.record_failure_now(t);
            }
            c.record_success_now();
        }

        assert_eq!(c.state(), CircuitState::Open);
    }

    #[test]
    fn recovered_downstream_does_not_trip_on_aged_out_failures() {
        // Window of 10 with threshold 0.5: four old failures must age out before the rate
        // can drop back below the threshold.
        let mut c = circuit(10, 10, 100);
        let t = Instant::now();
        for _ in 0..4 {
            c.record_failure_now(t);
        }
        for _ in 0..6 {
            c.record_success_now();
        }
        assert_eq!(
            c.state(),
            CircuitState::Closed,
            "40% is below the threshold"
        );

        // Ten more successes evict every failure.
        for _ in 0..10 {
            c.record_success_now();
        }
        c.record_failure_now(t);
        assert_eq!(
            c.state(),
            CircuitState::Closed,
            "a lone failure in a healthy window must not trip the circuit"
        );
    }

    // ── Retry-After hint ─────────────────────────────────────────────────────

    #[test]
    fn retry_after_rounds_up_to_whole_seconds() {
        assert_eq!(retry_after_secs(Duration::from_millis(1_001)), 2);
        assert_eq!(retry_after_secs(Duration::from_secs(30)), 30);
    }

    #[test]
    fn retry_after_never_invites_an_immediate_retry() {
        // A `Retry-After: 0` would bring the client straight back to a circuit that is still
        // open, so sub-second remainders — and none at all — still ask for one second.
        assert_eq!(retry_after_secs(Duration::ZERO), 1);
        assert_eq!(retry_after_secs(Duration::from_millis(1)), 1);
    }

    #[test]
    fn open_circuit_reports_the_remaining_wait() {
        let mut c = circuit(100, 1, 100);
        let t = Instant::now();
        c.record_failure_now(t); // → Open at t, open_duration 30s

        let Permit::Rejected { retry_after_secs } = c.try_permit(t + Duration::from_secs(10))
        else {
            panic!("an open circuit rejects");
        };
        assert_eq!(retry_after_secs, 20);
    }

    // ── Concurrency ──────────────────────────────────────────────────────────

    #[test]
    fn concurrent_failures_trip_the_circuit() {
        // Eight threads drive the circuit the way the layer does: ask for a permit, and record
        // an outcome only when one is granted.
        let shared = Arc::new(Mutex::new(circuit(100, 10, 5)));
        let rejections = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let handles: Vec<_> = (0..8)
            .map(|_| {
                let c = Arc::clone(&shared);
                let rejections = Arc::clone(&rejections);
                std::thread::spawn(move || {
                    for _ in 0..100 {
                        let now = Instant::now();
                        let mut locked = c.lock().expect("circuit not poisoned");
                        match locked.try_permit(now) {
                            Permit::Allowed(generation) | Permit::Probe(generation) => {
                                locked.record_failure(now, generation);
                            }
                            Permit::Rejected { .. } => {
                                rejections.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            }
                        }
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().expect("thread should not panic");
        }

        let tripped = shared.lock().expect("circuit not poisoned");
        assert_eq!(
            tripped.state(),
            CircuitState::Open,
            "five consecutive failures must trip the circuit under contention too"
        );
        assert!(
            rejections.load(std::sync::atomic::Ordering::Relaxed) > 0,
            "requests arriving after the trip must be rejected"
        );
    }
}

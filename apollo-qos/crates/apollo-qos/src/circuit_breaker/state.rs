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

mod evaluation;
mod ramp;
mod window;

use std::time::Duration;

use evaluation::{Evaluation, TrialId, TrialRule, Verdict};
pub(crate) use ramp::Spend;
use ramp::{Decision, Ramp, RampId, Schedule};
use tokio::time::Instant;
use window::SlidingWindow;

use super::{CircuitBreakerConfig, Mode};

/// Identifies the epoch a closed-circuit permit was issued in.
///
/// Every state transition starts a new epoch, so an outcome reported against a stale
/// generation belongs to a request the circuit has already moved on from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Generation(u64);

/// Where a forwarded request was admitted. It is handed back with the request's outcome, so
/// the circuit counts that outcome only while it still belongs to what the circuit is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Origin {
    /// Admitted while closed; counts only while the circuit is still in that epoch.
    Closed(Generation),
    /// Admitted as a half-open trial; counts only while that trial is outstanding.
    Trial(TrialId),
}

/// Outcome of [`Circuit::try_permit`].
pub(crate) enum Permit {
    /// Request forwarded to the inner service, while closed or as a half-open trial.
    Allowed(Origin),
    Rejected {
        /// Ceiling of the remaining wait, in whole seconds.
        retry_after_secs: u64,
    },
    /// Request turned away by the ramp; the next one may be admitted at any moment.
    Throttled,
    /// Request a measuring circuit forwards in place of a rejection, without recording its
    /// outcome. Counted as `rejected`.
    WouldReject,
    /// Request a measuring circuit forwards in place of a throttle, without recording its
    /// outcome. Counted as `throttled`.
    WouldThrottle,
}

impl Permit {
    /// This permit, or what a request running in `mode` gets instead when its inner service
    /// is ready: measuring turns a rejection or a throttle into a forward that records nothing,
    /// as the refusal would have recorded nothing.
    ///
    /// Also returns the mode the request runs in: always `Enforce` when its inner service was
    /// never readied, since such a request cannot be forwarded.
    pub(crate) fn apply_mode(self, mode: Mode, inner_ready: bool) -> (Self, Mode) {
        if !inner_ready || mode != Mode::Measure {
            return (self, Mode::Enforce);
        }
        let permit = match self {
            Permit::Rejected { .. } => Permit::WouldReject,
            Permit::Throttled => Permit::WouldThrottle,
            admitted => admitted,
        };
        (permit, Mode::Measure)
    }
}

/// A move from one state to another, waiting for the request that caused it to report it.
///
/// The circuit reports nothing itself. The layer the request came through records the
/// transition in its own instruments and on the request's span.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Transition {
    pub(crate) from: CircuitState,
    pub(crate) to: CircuitState,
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

/// The state of a circuit, as [`CircuitBreaker::state`](super::CircuitBreaker::state) and the
/// `apollo.qos.circuit_breaker.state` metric report it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CircuitState {
    /// Requests reach the dependency, and their outcomes count towards opening the circuit.
    Closed,
    /// The circuit turns requests away until `open_duration` has passed; a measuring circuit
    /// forwards them.
    Open,
    /// The circuit admits trial requests to test whether the dependency has recovered.
    HalfOpen,
}

impl CircuitState {
    pub(crate) const ALL: [CircuitState; 3] = [
        CircuitState::Closed,
        CircuitState::Open,
        CircuitState::HalfOpen,
    ];

    /// The state's value on the `apollo.qos.circuit_breaker.state` attribute: `"closed"`,
    /// `"open"` or `"half_open"`.
    pub fn as_str(&self) -> &'static str {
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
/// With `max_sample_age`, both count only recent evidence: outcomes at least that old leave
/// the window, and the consecutive count restarts once its latest failure is that old.
///
/// After `open_duration`, the circuit admits up to `recovery.trials` trials, which may
/// run at once, and judges them against `recovery.failure_rate_threshold`, or
/// `failure_rate_threshold` when that is absent. It reopens, restarting
/// the timer, as soon as enough trials have failed to reach the threshold, and closes as
/// soon as enough have succeeded that the rest can no longer reach it. A trial still in
/// flight `open_duration` after it was sent counts as a failure, which stops a hang
/// stranding the circuit in HalfOpen. A trial dropped before it reports, or answered
/// `Ignored`, says nothing about the dependency, so it frees its slot for the next request
/// instead.
///
/// With a `ramp`, the first request after the cooldown starts admitting only a growing share of
/// requests, checked by [`ramp_admits`](Circuit::ramp_admits), so trials come only from that
/// share. The ramp outlives the evaluation into Closed, ends at its last step, and is discarded
/// when the circuit opens.
///
/// A measuring circuit decides exactly as an enforcing one; only
/// [`Permit::apply_mode`] differs, turning a refusal into a forward that records
/// nothing.
pub(crate) struct Circuit {
    state: CircuitState,
    // Most recent outcomes; cleared whenever the circuit re-enters HalfOpen or Closed, so a
    // recovered circuit is judged on fresh traffic only. Also holds `max_sample_age`.
    window: SlidingWindow,
    // Consecutive-failure fast path; reset on any success, and restarted by a failure that
    // finds no earlier one left in the window, because `max_sample_age` dropped it.
    consecutive_failures: u32,
    // Bumped on every transition, so outcomes from a superseded epoch can be discarded.
    generation: Generation,
    // When the circuit opened, while it is Open; `None` otherwise.
    opened_at: Option<Instant>,
    // Trials of the half-open evaluation; empty outside HalfOpen.
    evaluation: Evaluation,
    // The ramp in progress, from the first request after the cooldown until its last step or
    // the next trip.
    ramp: Option<Ramp>,
    // Whether the first request after the cooldown is still to start a ramp; set on opening.
    ramp_due: bool,
    // Numbers each ramp this circuit starts, so a refund from an earlier ramp is ignored.
    ramps_started: u64,
    // Most recent transition, until the caller takes it to report.
    pending_transition: Option<Transition>,
    // Config (copied in at construction).
    min_requests: u32,
    failure_rate_threshold: f64,
    consecutive_failures_threshold: u32,
    open_duration: Duration,
    trial_rule: TrialRule,
    ramp_schedule: Option<Schedule>,
    mode: Mode,
}

impl Circuit {
    pub(crate) fn new(config: &CircuitBreakerConfig) -> Self {
        Self {
            state: CircuitState::Closed,
            window: SlidingWindow::new(config.window_size, max_sample_age(config)),
            consecutive_failures: 0,
            generation: Generation(0),
            opened_at: None,
            evaluation: Evaluation::default(),
            pending_transition: None,
            min_requests: config.min_requests.get(),
            failure_rate_threshold: config.failure_rate_threshold,
            consecutive_failures_threshold: config.consecutive_failures.get(),
            open_duration: *config.open_duration,
            trial_rule: trial_rule(config),
            ramp: None,
            ramp_due: false,
            ramps_started: 0,
            ramp_schedule: ramp_schedule(config),
            mode: config.mode,
        }
    }

    pub(crate) fn state(&self) -> CircuitState {
        self.state
    }

    pub(crate) fn mode(&self) -> Mode {
        self.mode
    }

    /// Change the mode. The state, the window, outstanding trials and a ramp in progress are
    /// kept. Each layer's state reading follows at its next request.
    pub(crate) fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
    }

    /// Whether the circuit forwards the requests it would reject or throttle, so every request's
    /// inner service must be readied.
    pub(crate) fn measures(&self) -> bool {
        self.mode == Mode::Measure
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
            // Judged as `try_permit` would, without changing anything: trials past their
            // deadline count as failures. A reopening circuit rejects, and `reject` reopens it
            // without needing inner readiness.
            CircuitState::HalfOpen => {
                let failures =
                    self.evaluation.failures() + self.evaluation.expired(now, self.open_duration);
                match self
                    .trial_rule
                    .verdict(failures, self.evaluation.successes())
                {
                    Some(Verdict::Reopen) => true,
                    Some(Verdict::Close) => false,
                    None => !self.evaluation.has_room(self.trial_rule.trials()),
                }
            }
            CircuitState::Open => {
                let opened_at = self.opened_at.expect("opened_at set when Open");
                now.duration_since(opened_at) < self.open_duration
            }
        }
    }

    /// Rejection for a request the inner service must not receive.
    ///
    /// Settles a half-open evaluation that trials past their deadline have decided; otherwise
    /// leaves the circuit untouched.
    pub(crate) fn reject(&mut self, now: Instant) -> Permit {
        self.settle_half_open(now);
        let remaining = match (self.state, self.opened_at) {
            (CircuitState::Open, Some(opened_at)) => self
                .open_duration
                .saturating_sub(now.duration_since(opened_at)),
            _ => Duration::ZERO,
        };
        Permit::Rejected {
            retry_after_secs: retry_after_secs(remaining),
        }
    }

    /// Whether the ramp admits a request at `now`, and what deciding spent; always admits,
    /// spending nothing, without a ramp in progress.
    ///
    /// The first request after the cooldown starts the ramp, and is admitted.
    ///
    /// Spends the ramp's share, so ask once per request, and only for one
    /// [`would_reject`](Circuit::would_reject) has let through. A request it turns away must be
    /// answered with [`throttle`](Circuit::throttle). A request that will not reach `call`
    /// hands its spend back with [`refund_ramp`](Circuit::refund_ramp). Never transitions.
    pub(crate) fn ramp_admits(&mut self, now: Instant) -> (bool, Option<Spend>) {
        self.start_due_ramp(now);
        let (Some(ramp), Some(schedule)) = (&mut self.ramp, &self.ramp_schedule) else {
            return (true, None);
        };
        match ramp.decide(now, schedule) {
            (Decision::Admit, spend) => (true, Some(spend)),
            (Decision::Shed, spend) => (false, Some(spend)),
            (Decision::Finished, _) => {
                self.ramp = None;
                (true, None)
            }
        }
    }

    /// Whether an admission that spent `spend` still holds at `now`, and what it spends now.
    ///
    /// An admission made by the ramp in progress holds. One made before that ramp started, by an
    /// earlier ramp or with none, asks it again, as [`ramp_admits`](Circuit::ramp_admits)
    /// would, so a request readied before a trip does not pass the next ramp uncounted.
    pub(crate) fn readmit(&mut self, spend: Option<Spend>, now: Instant) -> (bool, Option<Spend>) {
        self.start_due_ramp(now);
        match (&self.ramp, spend) {
            (Some(ramp), Some(spend)) if ramp.made(spend) => (true, Some(spend)),
            (Some(_), _) => self.ramp_admits(now),
            (None, _) => (true, None),
        }
    }

    /// Take back a ramp decision whose request never reached `call`, so the ramp counts only
    /// the requests that did.
    ///
    /// Does nothing once that ramp has ended or been replaced by a later one.
    pub(crate) fn refund_ramp(&mut self, spend: Spend) {
        if let Some(ramp) = &mut self.ramp {
            ramp.refund(spend);
        }
    }

    /// Turn away a request the ramp did not admit.
    ///
    /// Settles a half-open evaluation as [`reject`](Circuit::reject) does. A circuit that has
    /// reopened since the ramp's decision, and is still cooling down, rejects the request
    /// instead, with the cooldown left.
    ///
    /// Throttles even if the ramp has ended since it turned the request away.
    pub(crate) fn throttle(&mut self, now: Instant) -> Permit {
        self.settle_half_open(now);
        // The ramp starts while the circuit is still open, so only a running cooldown means the
        // circuit reopened after the ramp's decision.
        if self.cooling_down(now) {
            return self.reject(now);
        }
        Permit::Throttled
    }

    /// Attempt to acquire a permit for one request.
    ///
    /// When the circuit is Open and `open_duration` has elapsed, transitions to HalfOpen and
    /// admits the current request as the first trial. In HalfOpen, first settles an
    /// evaluation that is already decided, then admits the request as a trial while a slot
    /// is free.
    pub(crate) fn try_permit(&mut self, now: Instant) -> Permit {
        self.settle_half_open(now);
        match self.state {
            CircuitState::Closed => Permit::Allowed(Origin::Closed(self.generation)),

            CircuitState::Open => {
                let opened_at = self.opened_at.expect("opened_at set when Open");
                let elapsed = now.duration_since(opened_at);
                if elapsed >= self.open_duration {
                    self.enter_half_open();
                    self.admit_trial(now)
                } else {
                    Permit::Rejected {
                        retry_after_secs: retry_after_secs(
                            self.open_duration.saturating_sub(elapsed),
                        ),
                    }
                }
            }

            CircuitState::HalfOpen if self.evaluation.has_room(self.trial_rule.trials()) => {
                self.admit_trial(now)
            }

            // Every slot is taken. A trial can report at any moment, so open_duration would
            // overstate the wait; 1 s is the shortest Retry-After.
            CircuitState::HalfOpen => Permit::Rejected {
                retry_after_secs: 1,
            },
        }
    }

    fn cooling_down(&self, now: Instant) -> bool {
        self.state == CircuitState::Open
            && self
                .opened_at
                .is_some_and(|opened_at| now.duration_since(opened_at) < self.open_duration)
    }

    /// Start the ramp, if the circuit has opened since the last one started and its cooldown has
    /// passed.
    fn start_due_ramp(&mut self, now: Instant) {
        if !self.ramp_due || self.cooling_down(now) {
            return;
        }
        self.ramp_due = false;
        self.ramps_started += 1;
        let id = RampId(self.ramps_started);
        self.ramp = self
            .ramp_schedule
            .as_ref()
            .and_then(|schedule| Ramp::start(id, now, schedule));
    }

    fn admit_trial(&mut self, now: Instant) -> Permit {
        Permit::Allowed(Origin::Trial(self.evaluation.admit(now)))
    }

    /// Count trials past their deadline as failures, then end the evaluation if it is
    /// decided.
    ///
    /// The trials past their deadline have neither reported nor been dropped, so no outcome
    /// is ever going to arrive for them. Counting them stops a hang leaving the circuit in
    /// HalfOpen with no route out.
    fn settle_half_open(&mut self, now: Instant) {
        if self.state == CircuitState::HalfOpen {
            self.evaluation.expire(now, self.open_duration);
            self.apply_verdict(now);
        }
    }

    /// Reopen or close a half-open circuit whose evaluation is decided.
    fn apply_verdict(&mut self, now: Instant) {
        let verdict = self
            .trial_rule
            .verdict(self.evaluation.failures(), self.evaluation.successes());
        match verdict {
            Some(Verdict::Reopen) => self.enter_open(now),
            Some(Verdict::Close) => self.enter_closed(),
            None => {}
        }
    }

    /// Record a successful call admitted with `origin`.
    ///
    /// In HalfOpen it counts towards the evaluation, which it may decide.
    pub(crate) fn record_success(&mut self, now: Instant, origin: Origin) {
        self.record(now, origin, false);
    }

    /// Record a failed call admitted with `origin`.
    ///
    /// In Closed: records the outcome and opens if either trip condition is met. In HalfOpen
    /// it counts towards the evaluation, which it may decide.
    pub(crate) fn record_failure(&mut self, now: Instant, origin: Origin) {
        self.record(now, origin, true);
    }

    fn record(&mut self, now: Instant, origin: Origin, failed: bool) {
        match (self.state, origin) {
            (CircuitState::Closed, Origin::Closed(generation)) if generation == self.generation => {
                let held_failure = self.window.record(now, failed);
                if failed {
                    // A run's previous failure stays in the window until it is
                    // `max_sample_age` old: a success restarts the run before the window can
                    // fill past it. So a failure that finds none left starts a new run, aged
                    // by the window's own measure.
                    self.consecutive_failures = if held_failure {
                        self.consecutive_failures.saturating_add(1)
                    } else {
                        1
                    };
                    if self.should_open() {
                        self.enter_open(now);
                    }
                } else {
                    self.consecutive_failures = 0;
                }
            }
            (CircuitState::HalfOpen, Origin::Trial(id)) if self.evaluation.report(id, failed) => {
                self.apply_verdict(now);
            }
            // From an epoch or evaluation the circuit has moved on from.
            _ => {}
        }
    }

    /// Release the permit of a call that ends without an outcome: dropped before it reported,
    /// or answered with a response its classifier ignored.
    ///
    /// Neither says anything about the dependency. The Closed state therefore ignores it
    /// entirely, and in HalfOpen the trial frees its slot for the next request, with no
    /// transition and no effect on the other trials. Nothing the call reports later counts.
    pub(crate) fn release(&mut self, origin: Origin) {
        if let (CircuitState::HalfOpen, Origin::Trial(id)) = (self.state, origin) {
            self.evaluation.release(id);
        }
    }

    /// Take the transition made by the most recent call, for the caller to report as caused by
    /// its request.
    ///
    /// Call this under the same lock acquisition as the call that may have transitioned, so a
    /// change cannot be attributed to a concurrent request.
    pub(crate) fn take_transition(&mut self) -> Option<Transition> {
        self.pending_transition.take()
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
        self.opened_at = Some(now);
        self.evaluation.restart();
        self.ramp = None;
        self.ramp_due = true;
        self.record_transition(from);
    }

    fn enter_half_open(&mut self) {
        let from = self.state;
        self.state = CircuitState::HalfOpen;
        self.opened_at = None;
        // Discard the pre-trip window so re-entry to Closed starts fresh.
        self.window.clear();
        self.consecutive_failures = 0;
        self.record_transition(from);
    }

    fn enter_closed(&mut self) {
        let from = self.state;
        self.state = CircuitState::Closed;
        self.evaluation.restart();
        self.window.clear();
        self.consecutive_failures = 0;
        self.record_transition(from);
    }

    fn record_transition(&mut self, from: CircuitState) {
        self.generation = Generation(self.generation.0.wrapping_add(1));
        self.pending_transition = Some(Transition {
            from,
            to: self.state,
        });
    }
}

fn max_sample_age(config: &CircuitBreakerConfig) -> Option<Duration> {
    config.max_sample_age.map(|age| *age)
}

fn ramp_schedule(config: &CircuitBreakerConfig) -> Option<Schedule> {
    config.recovery.ramp.as_ref().map(Schedule::new)
}

fn trial_rule(config: &CircuitBreakerConfig) -> TrialRule {
    TrialRule::new(
        config.recovery.trials.get(),
        config
            .recovery
            .failure_rate_threshold
            .unwrap_or(config.failure_rate_threshold),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::circuit_breaker::RecoveryConfig;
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
            recovery: RecoveryConfig::default(),
            max_sample_age: None,
            mode: Mode::Enforce,
        }
    }

    fn circuit(window_size: u32, min_requests: u32, consecutive_failures: u32) -> Circuit {
        Circuit::new(&config(window_size, min_requests, consecutive_failures))
    }

    /// Record against the circuit's current epoch, or its newest trial, as the request
    /// admitted most recently would. Tests that care about staleness pass an origin explicitly.
    impl Circuit {
        /// The origin of the request admitted most recently: the newest outstanding trial
        /// while half-open, otherwise a closed-circuit request from the current epoch.
        fn origin(&self) -> Origin {
            match self.evaluation.newest() {
                Some(id) if self.state == CircuitState::HalfOpen => Origin::Trial(id),
                _ => Origin::Closed(self.generation),
            }
        }

        fn record_success_now(&mut self) {
            self.record_success(Instant::now(), self.origin());
        }

        fn record_failure_now(&mut self, now: Instant) {
            self.record_failure(now, self.origin());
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
            Permit::Allowed(Origin::Trial(_))
        ));
        assert_eq!(c.state(), CircuitState::HalfOpen);
    }

    #[test]
    fn open_rejects_second_request_while_probe_is_in_flight() {
        let mut c = circuit(100, 1, 100);
        let t = Instant::now();
        c.record_failure_now(t);

        let t_after = t + Duration::from_secs(31);
        assert!(matches!(
            c.try_permit(t_after),
            Permit::Allowed(Origin::Trial(_))
        ));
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
            Permit::Allowed(Origin::Trial(_))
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
        assert!(matches!(
            c.try_permit(dispatched),
            Permit::Allowed(Origin::Trial(_))
        ));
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
            Permit::Allowed(Origin::Trial(_))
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
        let dropped = c.origin();
        assert_eq!(
            c.take_transition(),
            Some(Transition {
                from: CircuitState::Open,
                to: CircuitState::HalfOpen,
            }),
            "admitting the probe moved the circuit to half-open"
        );

        c.release(dropped);
        assert_eq!(c.state(), CircuitState::HalfOpen, "no transition on a drop");
        assert!(c.take_transition().is_none(), "no transition on a drop");
        assert!(
            !c.would_reject(dispatched),
            "the next request needs inner readiness to probe"
        );

        // With no time advanced, the next request takes the probe over under a new epoch.
        let Permit::Allowed(next @ Origin::Trial(_)) = c.try_permit(dispatched) else {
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
        let dropped = c.origin();
        c.release(dropped);
        let Permit::Allowed(next @ Origin::Trial(_)) = c.try_permit(dispatched) else {
            panic!("the released permit goes to the next request");
        };

        // The inner call behind the dropped probe completes after the new probe started.
        c.record_success(dispatched, dropped);
        c.record_failure(dispatched, dropped);
        c.release(dropped);
        assert_eq!(c.state(), CircuitState::HalfOpen);
        assert!(
            c.would_reject(dispatched),
            "the new probe is still outstanding"
        );

        // The new probe alone decides.
        c.record_success(dispatched, next);
        assert_eq!(c.state(), CircuitState::Closed);
    }

    #[test]
    fn replacement_probe_has_its_own_deadline() {
        let (mut c, dispatched) = circuit_with_stranded_probe();
        c.release(c.origin());

        let replaced = dispatched + Duration::from_secs(20);
        assert!(matches!(
            c.try_permit(replaced),
            Permit::Allowed(Origin::Trial(_))
        ));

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
        let Permit::Allowed(origin) = c.try_permit(t) else {
            panic!("a closed circuit admits");
        };
        c.release(origin);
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
        let stale = c.origin();
        c.record_failure_now(t); // → Open
        assert_eq!(c.state(), CircuitState::Open);

        c.try_permit(t + Duration::from_secs(31)); // → HalfOpen, probe dispatched

        // The long-running request from the closed epoch finally succeeds. It says nothing
        // about the downstream's health now, so it must not stand in for the probe.
        c.record_success(t, stale);
        assert_eq!(c.state(), CircuitState::HalfOpen);
    }

    #[test]
    fn stale_failure_does_not_reopen_a_half_open_circuit() {
        let mut c = circuit(100, 1, 100);
        let t = Instant::now();

        let stale = c.origin();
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
        let probe = c.origin();
        c.record_success(t1, probe);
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

    // ── Several trials ───────────────────────────────────────────────────────

    fn with_trials(
        config: CircuitBreakerConfig,
        trials: u32,
        failure_rate_threshold: f64,
    ) -> CircuitBreakerConfig {
        CircuitBreakerConfig {
            recovery: RecoveryConfig {
                trials: nz(trials),
                ..config.recovery
            },
            failure_rate_threshold,
            ..config
        }
    }

    /// A circuit opened by one failure at the returned instant, recovering on
    /// `trials` trials. Its cooldown ends 30s after that instant.
    fn opened_circuit(trials: u32, failure_rate_threshold: f64) -> (Circuit, Instant) {
        let config = with_trials(config(100, 1, 100), trials, failure_rate_threshold);
        let mut c = Circuit::new(&config);
        let opened = Instant::now();
        c.record_failure_now(opened);
        (c, opened)
    }

    /// Admit `count` trials at `now`, which must all find a slot.
    fn admit_trials(c: &mut Circuit, now: Instant, count: u32) -> Vec<Origin> {
        (0..count)
            .map(|_| match c.try_permit(now) {
                Permit::Allowed(origin @ Origin::Trial(_)) => origin,
                _ => panic!("a slot is free"),
            })
            .collect()
    }

    #[test]
    fn up_to_the_configured_trials_run_at_once() {
        let (mut c, opened) = opened_circuit(3, 0.5);
        let recovering = opened + Duration::from_secs(30);
        admit_trials(&mut c, recovering, 3);

        assert!(c.would_reject(recovering));
        let Permit::Rejected { retry_after_secs } = c.try_permit(recovering) else {
            panic!("every slot is taken");
        };
        assert_eq!(retry_after_secs, 1);
        assert_eq!(c.state(), CircuitState::HalfOpen);
    }

    #[test]
    fn reopens_as_soon_as_failures_reach_the_threshold() {
        let (mut c, opened) = opened_circuit(10, 0.5); // reopens after 5 failures
        let recovering = opened + Duration::from_secs(30);
        let trials = admit_trials(&mut c, recovering, 10);

        for &trial in &trials[..4] {
            c.record_failure(recovering, trial);
        }
        assert_eq!(c.state(), CircuitState::HalfOpen);
        c.record_failure(recovering, trials[4]);
        assert_eq!(
            c.state(),
            CircuitState::Open,
            "five trials still outstanding"
        );

        // A late report from the abandoned evaluation changes nothing.
        c.record_success(recovering, trials[5]);
        assert_eq!(c.state(), CircuitState::Open);
        let Permit::Rejected { retry_after_secs } = c.try_permit(recovering) else {
            panic!("the cooldown restarted");
        };
        assert_eq!(retry_after_secs, 30);
    }

    #[test]
    fn closes_as_soon_as_the_rest_cannot_reach_the_threshold() {
        let (mut c, opened) = opened_circuit(10, 0.5); // closes after 6 successes
        let recovering = opened + Duration::from_secs(30);
        let trials = admit_trials(&mut c, recovering, 10);

        for &trial in &trials[..4] {
            c.record_failure(recovering, trial);
        }
        for &trial in &trials[4..9] {
            c.record_success(recovering, trial);
        }
        assert_eq!(
            c.state(),
            CircuitState::HalfOpen,
            "4 failures and 5 successes decide nothing"
        );

        c.record_success(recovering, trials[9]);
        assert_eq!(c.state(), CircuitState::Closed);
    }

    #[test]
    fn a_late_trial_report_after_closing_is_not_a_closed_outcome() {
        let (mut c, opened) = opened_circuit(3, 0.5); // closes after 2 successes
        let recovering = opened + Duration::from_secs(30);
        let trials = admit_trials(&mut c, recovering, 3);
        c.record_success(recovering, trials[0]);
        c.record_success(recovering, trials[1]);
        assert_eq!(c.state(), CircuitState::Closed);

        // With min_requests 1, a failure that counted in the window would trip the circuit.
        c.record_failure(recovering, trials[2]);
        assert_eq!(c.state(), CircuitState::Closed);
    }

    #[test]
    fn a_released_trial_frees_its_slot_without_counting() {
        let (mut c, opened) = opened_circuit(2, 0.5); // one failure reopens
        let recovering = opened + Duration::from_secs(30);
        let trials = admit_trials(&mut c, recovering, 2);

        c.release(trials[0]);
        assert!(
            !c.would_reject(recovering),
            "the freed slot takes a request"
        );
        admit_trials(&mut c, recovering, 1);
        assert!(matches!(c.try_permit(recovering), Permit::Rejected { .. }));

        // A late report from the released trial is discarded.
        c.record_failure(recovering, trials[0]);
        assert_eq!(c.state(), CircuitState::HalfOpen);
    }

    #[test]
    fn a_trial_outstanding_for_open_duration_counts_as_a_failure() {
        let (mut c, opened) = opened_circuit(3, 0.5); // two failures reopen
        let first = opened + Duration::from_secs(30);
        let later = first + Duration::from_secs(10);
        let trials = admit_trials(&mut c, first, 2);
        admit_trials(&mut c, later, 1);
        c.record_failure(first, trials[0]);

        let expired = first + Duration::from_secs(30);
        assert!(
            c.would_reject(expired),
            "judged as if the expiry had counted"
        );
        assert_eq!(
            c.state(),
            CircuitState::HalfOpen,
            "would_reject changes nothing"
        );
        assert!(matches!(c.reject(expired), Permit::Rejected { .. }));
        assert_eq!(
            c.state(),
            CircuitState::Open,
            "the expired trial is the second failure"
        );
    }

    // ── Recovery threshold ───────────────────────────────────────────────────

    fn with_recovery_threshold(
        config: CircuitBreakerConfig,
        threshold: f64,
    ) -> CircuitBreakerConfig {
        CircuitBreakerConfig {
            recovery: RecoveryConfig {
                failure_rate_threshold: Some(threshold),
                ..config.recovery
            },
            ..config
        }
    }

    /// Ten trials at a recovery threshold of 0.2 under a closed threshold of 0.5.
    fn strict_recovery_config() -> CircuitBreakerConfig {
        with_recovery_threshold(with_trials(config(100, 1, 100), 10, 0.5), 0.2)
    }

    #[test]
    fn the_recovery_threshold_reopens_on_fewer_failures() {
        let mut c = Circuit::new(&strict_recovery_config());
        let opened = Instant::now();
        c.record_failure_now(opened);
        let recovering = opened + Duration::from_secs(30);
        let trials = admit_trials(&mut c, recovering, 10);

        c.record_failure(recovering, trials[0]);
        assert_eq!(c.state(), CircuitState::HalfOpen);
        c.record_failure(recovering, trials[1]);
        assert_eq!(c.state(), CircuitState::Open, "2 of 10 reach 0.2");
    }

    #[test]
    fn the_recovery_threshold_closes_on_nine_successes_of_ten() {
        let mut c = Circuit::new(&strict_recovery_config());
        let opened = Instant::now();
        c.record_failure_now(opened);
        let recovering = opened + Duration::from_secs(30);
        let trials = admit_trials(&mut c, recovering, 10);

        for &trial in &trials[..8] {
            c.record_success(recovering, trial);
        }
        assert_eq!(c.state(), CircuitState::HalfOpen);
        c.record_success(recovering, trials[8]);
        assert_eq!(c.state(), CircuitState::Closed);
    }

    // ── Flapping ─────────────────────────────────────────────────────────────

    /// A target that fails a fixed share of its calls at random. The draws come from a
    /// seeded splitmix64, so every run sees the same sequence of outcomes.
    struct FlakyTarget {
        state: u64,
        failure_rate: f64,
    }

    impl FlakyTarget {
        fn new(failure_rate: f64) -> Self {
            Self {
                state: 0x5EED,
                failure_rate,
            }
        }

        fn fails(&mut self) -> bool {
            self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = self.state;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^= z >> 31;
            let draw = (z >> 11) as f64 / (1u64 << 53) as f64;
            draw < self.failure_rate
        }
    }

    #[derive(Debug, Default)]
    struct Cycles {
        /// Times the circuit went half-open.
        recoveries: u32,
        /// Times a recovery closed the circuit.
        closes: u32,
        /// Times a closed circuit tripped again after a recovery closed it.
        trips_after_close: u32,
    }

    /// Open a circuit, then send `calls` sequential calls to `target`, each reported before
    /// the next is sent. The clock is the test's own: each call takes 10ms, and a rejected
    /// call moves it on by the `Retry-After` the circuit gave.
    fn run_against(config: &CircuitBreakerConfig, mut target: FlakyTarget, calls: u32) -> Cycles {
        let mut c = Circuit::new(config);
        let mut now = Instant::now();
        for _ in 0..config.min_requests.get() {
            c.record_failure_now(now);
        }
        assert_eq!(c.state(), CircuitState::Open);

        let mut cycles = Cycles::default();
        for _ in 0..calls {
            now += Duration::from_millis(10);
            let before = c.state();
            let origin = match c.try_permit(now) {
                Permit::Allowed(origin) => origin,
                Permit::Rejected { retry_after_secs } => {
                    now += Duration::from_secs(retry_after_secs);
                    continue;
                }
                Permit::Throttled => unreachable!("try_permit never throttles"),
                Permit::WouldReject | Permit::WouldThrottle => {
                    unreachable!("try_permit never applies a mode")
                }
            };
            if before == CircuitState::Open {
                cycles.recoveries += 1;
            }

            let before = c.state();
            if target.fails() {
                c.record_failure(now, origin);
            } else {
                c.record_success(now, origin);
            }
            match (before, c.state()) {
                (CircuitState::HalfOpen, CircuitState::Closed) => cycles.closes += 1,
                (CircuitState::Closed, CircuitState::Open) => cycles.trips_after_close += 1,
                _ => {}
            }
        }
        cycles
    }

    /// Trips at 50% over at least 10 outcomes and recovers on 10 trials. The consecutive rule
    /// is set out of reach so the failure rate alone decides.
    fn flapping_config() -> CircuitBreakerConfig {
        with_trials(config(100, 10, 100), 10, 0.5)
    }

    #[test]
    fn a_target_well_below_the_threshold_stays_closed_after_one_recovery() {
        let cycles = run_against(&flapping_config(), FlakyTarget::new(0.1), 20_000);
        assert_eq!(cycles.recoveries, 1, "{cycles:?}");
        assert_eq!(cycles.closes, 1, "{cycles:?}");
        assert_eq!(cycles.trips_after_close, 0, "{cycles:?}");
    }

    #[test]
    fn a_target_near_the_threshold_flaps_when_recovery_uses_the_trip_threshold() {
        // A 45% target closes about half its recoveries, and most closes trip again.
        let cycles = run_against(&flapping_config(), FlakyTarget::new(0.45), 20_000);
        assert!(cycles.recoveries >= 100, "{cycles:?}");
        assert!(cycles.closes * 3 >= cycles.recoveries, "{cycles:?}");
        assert!(cycles.trips_after_close * 2 >= cycles.closes, "{cycles:?}");
    }

    #[test]
    fn a_lower_recovery_threshold_keeps_a_target_near_the_trip_threshold_open() {
        // At 0.2 over ten trials, a 45% target closes about 2% of its recoveries.
        let config = with_recovery_threshold(flapping_config(), 0.2);
        let cycles = run_against(&config, FlakyTarget::new(0.45), 20_000);
        assert!(cycles.recoveries >= 100, "{cycles:?}");
        assert!(cycles.closes * 10 <= cycles.recoveries, "{cycles:?}");
    }

    #[test]
    fn each_evaluation_starts_empty() {
        let (mut c, opened) = opened_circuit(3, 0.5);
        let first = opened + Duration::from_secs(30);
        let trials = admit_trials(&mut c, first, 2);
        c.record_failure(first, trials[0]);
        c.record_failure(first, trials[1]);
        assert_eq!(c.state(), CircuitState::Open);

        // The next evaluation has all three slots, and its first failure decides nothing.
        let second = first + Duration::from_secs(30);
        let trials = admit_trials(&mut c, second, 3);
        c.record_failure(second, trials[0]);
        assert_eq!(c.state(), CircuitState::HalfOpen);
    }

    // ── Sample age ───────────────────────────────────────────────────────────

    const SECOND: Duration = Duration::from_secs(1);
    const MINUTE: Duration = Duration::from_secs(60);

    fn with_max_sample_age(config: CircuitBreakerConfig, age: Duration) -> CircuitBreakerConfig {
        CircuitBreakerConfig {
            max_sample_age: Some(age.into()),
            ..config
        }
    }

    /// Record a closed-circuit outcome at `now`.
    fn record_at(c: &mut Circuit, now: Instant, failed: bool) {
        let origin = c.origin();
        if failed {
            c.record_failure(now, origin);
        } else {
            c.record_success(now, origin);
        }
    }

    #[test]
    fn min_requests_counts_only_outcomes_in_date() {
        // Ten outcomes reach min_requests; 9 stale successes must not make up the number.
        let mut c = Circuit::new(&with_max_sample_age(config(100, 10, 100), MINUTE));
        let t0 = Instant::now();
        for _ in 0..9 {
            record_at(&mut c, t0, false);
        }
        record_at(&mut c, t0 + MINUTE, true);
        assert_eq!(
            c.state(),
            CircuitState::Closed,
            "one fresh failure is not a 100% failure rate over ten requests"
        );
    }

    #[test]
    fn the_failure_rate_ignores_stale_outcomes() {
        let mut c = Circuit::new(&with_max_sample_age(config(100, 4, 100), MINUTE));
        let t0 = Instant::now();
        for _ in 0..4 {
            record_at(&mut c, t0, false);
        }
        let later = t0 + 2 * MINUTE;
        for _ in 0..3 {
            record_at(&mut c, later, true);
        }
        assert_eq!(
            c.state(),
            CircuitState::Closed,
            "3 fresh outcomes are below min_requests"
        );
        record_at(&mut c, later, false);
        assert_eq!(
            c.state(),
            CircuitState::Closed,
            "3 of 4 fresh outcomes failed: 75%"
        );
        record_at(&mut c, later, true);
        assert_eq!(c.state(), CircuitState::Open);
    }

    #[test]
    fn the_consecutive_count_restarts_once_its_latest_failure_is_stale() {
        // Four failures in the morning and one in the afternoon are not five in a row.
        let mut c = Circuit::new(&with_max_sample_age(config(1000, 1000, 5), MINUTE));
        let morning = Instant::now();
        for _ in 0..4 {
            record_at(&mut c, morning, true);
        }
        record_at(&mut c, morning + 6 * 60 * MINUTE, true);
        assert_eq!(c.state(), CircuitState::Closed);
    }

    #[test]
    fn a_slow_steady_run_of_failures_still_trips() {
        // A failure every 30 s under a 60 s limit: each failure is fresh when the next arrives.
        let mut c = Circuit::new(&with_max_sample_age(config(1000, 1000, 5), MINUTE));
        let t0 = Instant::now();
        for i in 0..4 {
            record_at(&mut c, t0 + i * 30 * SECOND, true);
        }
        assert_eq!(c.state(), CircuitState::Closed);
        record_at(&mut c, t0 + 4 * 30 * SECOND, true);
        assert_eq!(
            c.state(),
            CircuitState::Open,
            "the fifth failure, 2 minutes after the first"
        );
    }

    #[test]
    fn a_failure_exactly_max_sample_age_old_is_stale() {
        let mut c = Circuit::new(&with_max_sample_age(config(1000, 1000, 2), MINUTE));
        let t0 = Instant::now();
        record_at(&mut c, t0, true);
        record_at(&mut c, t0 + MINUTE, true);
        assert_eq!(c.state(), CircuitState::Closed);
    }

    #[test]
    fn the_consecutive_count_ages_out_with_the_window() {
        // 1500us rounds up to 2ms in the window; the count must follow the same limit.
        let age = Duration::from_micros(1500);
        let t0 = Instant::now();

        let mut c = Circuit::new(&with_max_sample_age(config(1000, 1000, 2), age));
        record_at(&mut c, t0, true);
        record_at(&mut c, t0 + Duration::from_micros(1600), true);
        assert_eq!(c.window.len(), 2, "the window keeps the first failure");
        assert_eq!(c.state(), CircuitState::Open, "so it is still in the run");

        let mut c = Circuit::new(&with_max_sample_age(config(1000, 1000, 2), age));
        record_at(&mut c, t0, true);
        record_at(&mut c, t0 + Duration::from_millis(2), true);
        assert_eq!(c.window.len(), 1, "the window drops the first failure");
        assert_eq!(c.state(), CircuitState::Closed, "so the run restarts");
    }

    #[test]
    fn half_open_trials_are_not_aged() {
        let config = with_max_sample_age(with_trials(config(100, 1, 100), 3, 0.5), SECOND);
        let mut c = Circuit::new(&config);
        let opened = Instant::now();
        c.record_failure_now(opened);
        let recovering = opened + Duration::from_secs(30);
        let trials = admit_trials(&mut c, recovering, 3);

        c.record_failure(recovering, trials[0]);
        c.record_failure(recovering + Duration::from_secs(20), trials[1]);
        assert_eq!(c.state(), CircuitState::Open, "both failed trials count");
    }

    // ── Ramp ─────────────────────────────────────────────────────────────────

    fn with_ramp(
        config: CircuitBreakerConfig,
        steps: &[f64],
        step_duration: Duration,
    ) -> CircuitBreakerConfig {
        let mut recovery = config.recovery.clone();
        recovery.ramp = Some(crate::circuit_breaker::RampConfig {
            steps: steps.to_vec(),
            step_duration: step_duration.into(),
        });
        CircuitBreakerConfig { recovery, ..config }
    }

    /// One failure opens it, and it recovers on 10 trials with a ramp of 25% for 10 s, then
    /// 100%. Returns the circuit and the instant its cooldown ends.
    fn ramping_circuit() -> (Circuit, Instant) {
        let config = with_ramp(
            with_trials(config(100, 1, 1), 10, 0.5),
            &[0.25, 1.0],
            Duration::from_secs(10),
        );
        let mut c = Circuit::new(&config);
        let opened = Instant::now();
        c.record_failure_now(opened);
        (c, opened + Duration::from_secs(30))
    }

    fn ramp_admitted(c: &mut Circuit, now: Instant, count: usize) -> usize {
        (0..count).filter(|_| c.ramp_admits(now).0).count()
    }

    /// Send the first request after the cooldown as the layer does: it starts the ramp, which
    /// admits it, then enters half-open as the first trial.
    fn recover(c: &mut Circuit, now: Instant) -> Origin {
        assert!(
            c.ramp_admits(now).0,
            "the request that starts the ramp is admitted"
        );
        match c.try_permit(now) {
            Permit::Allowed(origin @ Origin::Trial(_)) => origin,
            _ => panic!("the first trial is admitted"),
        }
    }

    /// Recover and close the circuit on six successful trials, with the ramp at 25%.
    fn ramping_after_close() -> (Circuit, Instant) {
        let (mut c, recovering) = ramping_circuit();
        let first = recover(&mut c, recovering);
        for trial in std::iter::once(first).chain(admit_trials(&mut c, recovering, 5)) {
            c.record_success(recovering, trial);
        }
        assert_eq!(c.state(), CircuitState::Closed);
        (c, recovering)
    }

    #[test]
    fn the_first_request_after_the_cooldown_starts_the_ramp_while_the_circuit_is_open() {
        let (mut c, recovering) = ramping_circuit();
        let cooling_down = recovering - Duration::from_secs(1);
        assert_eq!(c.readmit(None, cooling_down), (true, None));
        assert!(c.ramp.is_none(), "no ramp starts during the cooldown");

        // Requests readied before any is sent: only the ramp's share passes, starting with the
        // first, and the circuit stays open until one is sent.
        let admitted: Vec<bool> = (0..8).map(|_| c.ramp_admits(recovering).0).collect();
        assert_eq!(
            admitted,
            [true, false, false, false, true, false, false, false]
        );
        assert_eq!(c.state(), CircuitState::Open);

        assert!(matches!(
            c.try_permit(recovering),
            Permit::Allowed(Origin::Trial(_))
        ));
        assert_eq!(c.state(), CircuitState::HalfOpen);
        assert!(
            c.ramp_admits(recovering).0,
            "entering half-open keeps the ramp and its count"
        );
    }

    #[test]
    fn a_throttled_request_takes_no_trial_slot() {
        let (mut c, recovering) = ramping_circuit();
        recover(&mut c, recovering);
        assert!(!c.ramp_admits(recovering).0);

        assert!(matches!(c.throttle(recovering), Permit::Throttled));
        assert_eq!(c.state(), CircuitState::HalfOpen);
        admit_trials(&mut c, recovering, 9);
    }

    #[test]
    fn the_ramp_continues_after_close_and_ends_at_its_last_step() {
        let (mut c, recovering) = ramping_after_close();

        assert_eq!(ramp_admitted(&mut c, recovering, 100), 25);
        let last_step = recovering + Duration::from_secs(10);
        assert_eq!(ramp_admitted(&mut c, last_step, 100), 100);
        assert!(c.ramp.is_none(), "the last step ends the ramp");
    }

    #[test]
    fn the_ramp_carries_on_after_a_recovery_judged_on_its_own_threshold() {
        let config = with_ramp(
            strict_recovery_config(),
            &[0.25, 1.0],
            Duration::from_secs(10),
        );
        let mut c = Circuit::new(&config);
        let opened = Instant::now();
        c.record_failure_now(opened);
        let recovering = opened + Duration::from_secs(30);
        let mut trials = vec![recover(&mut c, recovering)];
        trials.extend(admit_trials(&mut c, recovering, 9));

        c.record_failure(recovering, trials[0]);
        for &trial in &trials[1..9] {
            c.record_success(recovering, trial);
        }
        assert_eq!(
            c.state(),
            CircuitState::HalfOpen,
            "at 0.5 these trials would already have closed it; at 0.2 the last one decides"
        );
        c.record_success(recovering, trials[9]);
        assert_eq!(c.state(), CircuitState::Closed);

        assert_eq!(ramp_admitted(&mut c, recovering, 100), 25);
    }

    #[test]
    fn a_trip_discards_the_ramp_and_the_next_recovery_starts_it_again() {
        let (mut c, recovering) = ramping_after_close();
        let tripped = recovering + Duration::from_secs(5);
        c.record_failure_now(tripped);
        assert_eq!(c.state(), CircuitState::Open);
        assert!(c.ramp.is_none());

        // Past the first ramp's last step, the new one is back at 25%.
        let recovering_again = tripped + Duration::from_secs(30);
        recover(&mut c, recovering_again);
        assert_eq!(ramp_admitted(&mut c, recovering_again, 100), 25);
    }

    #[test]
    fn refunded_decisions_leave_the_ramp_as_though_never_asked() {
        let (mut c, recovering) = ramping_circuit();
        recover(&mut c, recovering);

        // Each counted request is followed by one asked about and then refunded, whether the
        // ramp shed it or admitted it.
        let mut counted = Vec::new();
        for _ in 0..8 {
            counted.push(c.ramp_admits(recovering).0);
            let (_, spend) = c.ramp_admits(recovering);
            c.refund_ramp(spend.expect("a ramp in progress spends"));
        }
        assert_eq!(
            counted,
            [false, false, false, true, false, false, false, true]
        );
    }

    /// From a closed circuit ramping at 25%, the last of four decisions: an admission.
    fn an_admission(c: &mut Circuit, now: Instant) -> Option<Spend> {
        let (admitted, spend) = (0..4)
            .map(|_| c.ramp_admits(now))
            .last()
            .expect("four decisions");
        assert!(admitted, "the fourth of a run is admitted");
        spend
    }

    #[test]
    fn a_refund_from_an_earlier_ramp_is_ignored() {
        let (mut c, recovering) = ramping_after_close();
        let admitted = an_admission(&mut c, recovering);

        // Trip and recover: the old admission handed back must give the new ramp no credit.
        let tripped = recovering + Duration::from_secs(5);
        c.record_failure_now(tripped);
        let recovering_again = tripped + Duration::from_secs(30);
        recover(&mut c, recovering_again);
        c.refund_ramp(admitted.expect("a ramp in progress spends"));

        let decisions: Vec<bool> = (0..4).map(|_| c.ramp_admits(recovering_again).0).collect();
        assert_eq!(decisions, [false, false, false, true]);
    }

    #[test]
    fn an_admission_by_the_ramp_in_progress_holds() {
        let (mut c, recovering) = ramping_after_close();
        let admitted = an_admission(&mut c, recovering);

        assert_eq!(c.readmit(admitted, recovering), (true, admitted));
        assert!(
            !c.ramp_admits(recovering).0,
            "holding it spent nothing, so the next request starts a new run"
        );
    }

    #[test]
    fn an_admission_made_before_the_ramp_started_asks_it_again() {
        // Readied while the circuit was closed with no ramp: once the cooldown ends, each asks
        // the ramp, and the first starts it.
        let (mut c, recovering) = ramping_circuit();
        let readmitted: Vec<bool> = (0..5).map(|_| c.readmit(None, recovering).0).collect();
        assert_eq!(readmitted, [true, false, false, false, true]);

        // Admitted by a ramp the circuit has since discarded.
        let (mut c, recovering) = ramping_after_close();
        let admitted = an_admission(&mut c, recovering);
        let tripped = recovering + Duration::from_secs(5);
        c.record_failure_now(tripped);
        let recovering_again = tripped + Duration::from_secs(30);
        recover(&mut c, recovering_again);
        assert!(
            !c.readmit(admitted, recovering_again).0,
            "the new ramp sheds it as the second of its run"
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
                            Permit::Allowed(origin) => {
                                locked.record_failure(now, origin);
                            }
                            Permit::Rejected { .. } => {
                                rejections.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            }
                            Permit::Throttled | Permit::WouldReject | Permit::WouldThrottle => {
                                unreachable!("try_permit only admits or rejects")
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

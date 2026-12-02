//! Metric instruments a circuit-breaker layer reports through.

use std::sync::{Arc, Mutex, PoisonError};

use apollo_opentelemetry::default_instrumentation_scope;
use apollo_opentelemetry::metrics::{TrackGuard, UpDownCounterExt as _};
use opentelemetry::metrics::{Counter, UpDownCounter};
use opentelemetry::trace::TraceContextExt as _;
use opentelemetry::{Context, KeyValue};

use super::state::{CircuitState, Transition};
use super::{ATTR_MODE, ATTR_NAME, Mode, STATE};
use crate::metrics::CircuitBreakerCounter;

const TRANSITIONS_COUNTER: &str = "apollo.qos.circuit_breaker.transitions";
const ATTR_TRANSITION_FROM: &str = "apollo.qos.circuit_breaker.transition.from";
const ATTR_TRANSITION_TO: &str = "apollo.qos.circuit_breaker.transition.to";
const TRANSITION_EVENT: &str = "apollo.qos.circuit_breaker.transition";

/// One layer's instruments, taken from the global meter provider when the layer is built.
///
/// Every service and response future built from the layer shares them.
pub(super) struct Instruments {
    /// The layer's name, carried by every metric, span and transition event it reports.
    name: Arc<str>,
    /// Counts each request by how the circuit handled it.
    requests: CircuitBreakerCounter,
    /// The state metric, kept so the tracker can start new series whenever the state or mode it
    /// shows changes.
    state_counter: UpDownCounter<i64>,
    /// Holds the circuit's state at 1 and the other two at 0, under the mode, as this layer last
    /// saw it. Drops all three to 0 once the layer and everything built from it are gone.
    state_tracker: Mutex<StateTracker>,
    transitions: Counter<u64>,
}

impl Instruments {
    /// Instruments reporting under `name`, starting with the circuit in `state`.
    pub(super) fn new(name: &str, state: CircuitState, mode: Mode) -> Self {
        let name = Arc::<str>::from(name);
        let meter =
            opentelemetry::global::meter_with_scope(default_instrumentation_scope!().clone());
        let transitions = meter
            .u64_counter(TRANSITIONS_COUNTER)
            .with_description("Number of circuit breaker state transitions")
            .with_unit("{transition}")
            .build();
        let state_counter = meter
            .i64_up_down_counter(STATE)
            .with_description("Whether a circuit breaker is in the labelled state")
            .with_unit("1")
            .build();
        let guard = Self::track_state(&state_counter, &name, state, mode);
        Self {
            requests: CircuitBreakerCounter::new(&name),
            state_counter,
            state_tracker: Mutex::new(StateTracker {
                guard,
                shown: (state, mode),
            }),
            transitions,
            name,
        }
    }

    /// Hold `state` at 1 under `mode`, and the circuit's other states at 0 under it.
    ///
    /// The zeros mean a consumer summing by state sees all three from the first export rather
    /// than only once the circuit has been in them.
    fn track_state(
        counter: &UpDownCounter<i64>,
        name: &Arc<str>,
        state: CircuitState,
        mode: Mode,
    ) -> TrackGuard<i64> {
        let series = |state: CircuitState| {
            [
                KeyValue::new(ATTR_NAME, name.clone()),
                KeyValue::new(ATTR_MODE, mode.as_str()),
                KeyValue::new(STATE, state.as_str()),
            ]
        };
        for other in CircuitState::ALL
            .into_iter()
            .filter(|other| *other != state)
        {
            counter.add(0, &series(other));
        }
        counter.track(series(state))
    }

    /// The counter each request through the layer is recorded in.
    pub(super) fn requests(&self) -> &CircuitBreakerCounter {
        &self.requests
    }

    /// Record a transition that a request through this layer drove, and return the event for
    /// that request's span.
    ///
    /// Call it while still holding the circuit lock the transition was taken under, so the
    /// state tracker follows the circuit's transitions in the order they happened.
    pub(super) fn record_transition(&self, transition: Transition, mode: Mode) -> StateChange {
        let from = transition.from.as_str();
        let to = transition.to.as_str();
        self.show_state(transition.to, mode);
        let attributes = vec![
            KeyValue::new(ATTR_NAME, self.name.clone()),
            KeyValue::new(ATTR_TRANSITION_FROM, from),
            KeyValue::new(ATTR_TRANSITION_TO, to),
        ];
        let mut counted = attributes.clone();
        counted.insert(1, KeyValue::new(ATTR_MODE, mode.as_str()));
        self.transitions.add(1, &counted);
        StateChange { attributes }
    }

    /// Show the circuit in `state` and `mode`, without counting a transition.
    ///
    /// A request through another layer sharing the circuit may have moved it, or changed its
    /// mode, since this layer last looked: `set_mode` has no request, so it cannot update any
    /// layer's instruments. Call it while holding the circuit lock both were read under.
    pub(super) fn show_state(&self, state: CircuitState, mode: Mode) {
        let mut tracker = self
            .state_tracker
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if tracker.shown != (state, mode) {
            // The new series count before the old ones drop, so the state never reads 0 in
            // between; the old mode's series stay exported at 0.
            tracker.guard = Self::track_state(&self.state_counter, &self.name, state, mode);
            tracker.shown = (state, mode);
        }
    }
}

/// The state series a layer holds at 1, and the state and mode it stands for.
struct StateTracker {
    guard: TrackGuard<i64>,
    shown: (CircuitState, Mode),
}

/// A state change waiting to be recorded on the span covering the request that caused it.
///
/// A transition taken while admitting a request happens before that request's span exists, so
/// the caller attaches the event once it does.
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

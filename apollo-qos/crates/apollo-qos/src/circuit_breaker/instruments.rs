//! Metric instruments a circuit reports through.

use std::sync::Arc;

use apollo_opentelemetry::default_instrumentation_scope;
use apollo_opentelemetry::metrics::{TrackGuard, UpDownCounterExt as _};
use opentelemetry::metrics::Counter;
use opentelemetry::trace::TraceContextExt as _;
use opentelemetry::{Context, KeyValue};

use super::state::CircuitState;
use super::{ATTR_NAME, STATE};
use crate::metrics::CircuitBreakerCounter;

const TRANSITIONS_COUNTER: &str = "apollo.qos.circuit_breaker.transitions";
pub(super) const ATTR_TRANSITION_FROM: &str = "apollo.qos.circuit_breaker.transition.from";
pub(super) const ATTR_TRANSITION_TO: &str = "apollo.qos.circuit_breaker.transition.to";
const TRANSITION_EVENT: &str = "apollo.qos.circuit_breaker.transition";

/// The circuit's instruments, taken from the global meter provider.
pub(super) struct Instruments {
    /// The name every metric, span and transition event of the circuit carries.
    pub(super) name: Arc<str>,
    /// Counts each request by how the circuit handled it.
    pub(super) requests: CircuitBreakerCounter,
    /// Holds the state the circuit is in at 1 and the other two at 0, and drops all three to 0
    /// when the circuit is torn down.
    pub(super) state_tracker: TrackGuard<i64>,
    pub(super) transitions: Counter<u64>,
}

impl Instruments {
    /// Instruments for the circuit named `name`, reporting it in `state`.
    pub(super) fn new(name: Arc<str>, state: CircuitState) -> Self {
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
        // Report the states the circuit is not in as zero from the start, so a consumer summing
        // by state sees all three from the first export rather than only once the circuit has
        // been in them.
        for other in CircuitState::ALL
            .into_iter()
            .filter(|other| *other != state)
        {
            state_counter.add(
                0,
                &[
                    KeyValue::new(ATTR_NAME, name.clone()),
                    KeyValue::new(STATE, other.as_str()),
                ],
            );
        }
        let state_tracker = state_counter.track([
            KeyValue::new(ATTR_NAME, name.clone()),
            KeyValue::new(STATE, state.as_str()),
        ]);
        Self {
            requests: CircuitBreakerCounter::new(&name),
            state_tracker,
            transitions,
            name,
        }
    }
}

/// A state change waiting to be recorded on the span covering the request that caused it.
///
/// The circuit itself has no span to write to: a transition taken while admitting a request
/// happens before that request's span exists, so the caller attaches the event once it does.
pub(crate) struct StateChange {
    pub(super) attributes: Vec<KeyValue>,
}

impl StateChange {
    /// Add the change as an event on the currently active span.
    pub(crate) fn record_on_current_span(self) {
        Context::current()
            .span()
            .add_event(TRANSITION_EVENT, self.attributes);
    }
}

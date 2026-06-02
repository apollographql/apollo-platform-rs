use apollo_opentelemetry::default_instrumentation_scope;
use apollo_opentelemetry::metrics::{TrackGuard, UpDownCounterExt as _};
use opentelemetry::metrics::{Counter, UpDownCounter};
use opentelemetry::{KeyValue, global};

pub(crate) const LIVENESS_PROBE_TYPE: &str = "liveness";
pub(crate) const READINESS_PROBE_TYPE: &str = "readiness";
pub(crate) const STARTUP_PROBE_TYPE: &str = "startup";

const INDICATOR_TRANSITIONS: &str = "apollo.health.indicator.transitions";
const INDICATOR_STATES: &str = "apollo.health.indicator.states";
const PROBE_REQUESTS: &str = "apollo.health.probe.requests";

const ATTR_INDICATOR_NAME: &str = "apollo.health.indicator.name";
const ATTR_INDICATOR_TYPE: &str = "apollo.health.indicator.type";
const ATTR_INDICATOR_STATE: &str = "apollo.health.indicator.state";
const ATTR_FROM_STATE: &str = "apollo.health.indicator.state.from";
const ATTR_TO_STATE: &str = "apollo.health.indicator.state.to";
const ATTR_PROBE_TYPE: &str = "apollo.health.probe.type";
const ATTR_HTTP_RESPONSE_STATUS_CODE: &str = "http.response.status_code";

/// Metric instruments shared by a single health indicator.
///
/// The indicator owns one instance and calls these methods when its observed
/// state changes.
#[derive(Clone)]
pub(crate) struct IndicatorMetrics {
    transitions: Counter<u64>,
    states: UpDownCounter<i64>,
}

impl IndicatorMetrics {
    pub(crate) fn new() -> Self {
        let meter = global::meter_with_scope(default_instrumentation_scope!().clone());
        Self {
            transitions: meter
                .u64_counter(INDICATOR_TRANSITIONS)
                .with_description("Number of health indicator state transitions.")
                .with_unit("{transition}")
                .build(),
            states: meter
                .i64_up_down_counter(INDICATOR_STATES)
                .with_description("1 while an indicator is in the named state, 0 otherwise.")
                .build(),
        }
    }

    /// Records a state transition on `apollo.health.indicator.transitions`.
    pub(crate) fn record_transition(
        &self,
        indicator_name: &str,
        indicator_type: &'static str,
        from_state: &'static str,
        to_state: &'static str,
    ) {
        self.transitions.add(
            1,
            &[
                KeyValue::new(ATTR_INDICATOR_NAME, indicator_name.to_owned()),
                KeyValue::new(ATTR_INDICATOR_TYPE, indicator_type),
                KeyValue::new(ATTR_FROM_STATE, from_state),
                KeyValue::new(ATTR_TO_STATE, to_state),
            ],
        );
    }

    /// Increments `apollo.health.indicator.states` for `state="unhealthy"` and returns a guard
    /// that decrements it when dropped.
    pub(crate) fn track_unhealthy(
        &self,
        indicator_name: &str,
        indicator_type: &'static str,
    ) -> TrackGuard<i64> {
        self.states.track([
            KeyValue::new(ATTR_INDICATOR_NAME, indicator_name.to_owned()),
            KeyValue::new(ATTR_INDICATOR_TYPE, indicator_type),
            KeyValue::new(ATTR_INDICATOR_STATE, "unhealthy"),
        ])
    }

    /// Increments `apollo.health.indicator.states` for `state="pending"` and returns a guard
    /// that decrements it when dropped.
    pub(crate) fn track_pending(&self, indicator_name: &str) -> TrackGuard<i64> {
        self.states.track([
            KeyValue::new(ATTR_INDICATOR_NAME, indicator_name.to_owned()),
            KeyValue::new(ATTR_INDICATOR_TYPE, STARTUP_PROBE_TYPE),
            KeyValue::new(ATTR_INDICATOR_STATE, "pending"),
        ])
    }

    /// Emits a `WARN` log when an indicator transitions to unhealthy.
    pub(crate) fn log_unhealthy(
        &self,
        indicator_name: &str,
        indicator_type: &'static str,
        reason: &str,
    ) {
        log::warn!(
            "apollo.health.indicator.name" = indicator_name,
            "apollo.health.indicator.type" = indicator_type,
            "apollo.health.indicator.reason" = reason;
            "indicator unhealthy"
        );
    }

    /// Emits an `INFO` log when a readiness or liveness indicator recovers.
    pub(crate) fn log_recovered(
        &self,
        indicator_name: &str,
        indicator_type: &'static str,
        recovery_method: &'static str,
    ) {
        log::info!(
            "apollo.health.indicator.name" = indicator_name,
            "apollo.health.indicator.type" = indicator_type,
            "apollo.health.indicator.recovery_method" = recovery_method;
            "indicator recovered"
        );
    }

    /// Emits an `INFO` log when a startup latch fires.
    pub(crate) fn log_startup_fired(&self, indicator_name: &str) {
        log::info!(
            "apollo.health.indicator.name" = indicator_name,
            "apollo.health.indicator.type" = STARTUP_PROBE_TYPE,
            "apollo.health.indicator.recovery_method" = "explicit";
            "startup latch fired"
        );
    }
}

/// Metrics shared by the health probe HTTP handlers.
pub(crate) struct ProbeEndpointMetrics {
    requests: Counter<u64>,
}

impl ProbeEndpointMetrics {
    pub(crate) fn new() -> Self {
        let meter = global::meter_with_scope(default_instrumentation_scope!().clone());
        Self {
            requests: meter
                .u64_counter(PROBE_REQUESTS)
                .with_description("Number of health probe endpoint requests.")
                .with_unit("{request}")
                .build(),
        }
    }

    /// Records one request on `apollo.health.probe.requests`.
    pub(crate) fn record(&self, probe_type: &'static str, status_code: i64) {
        self.requests.add(
            1,
            &[
                KeyValue::new(ATTR_PROBE_TYPE, probe_type),
                KeyValue::new(ATTR_HTTP_RESPONSE_STATUS_CODE, status_code),
            ],
        );
    }
}

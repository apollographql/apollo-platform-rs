use apollo_opentelemetry::default_instrumentation_scope;
use opentelemetry::metrics::{Counter, UpDownCounter};
use opentelemetry::{KeyValue, global};

pub(crate) const LIVENESS_PROBE_TYPE: &str = "liveness";
pub(crate) const READINESS_PROBE_TYPE: &str = "readiness";
pub(crate) const STARTUP_PROBE_TYPE: &str = "startup";

const INDICATOR_TRANSITIONS: &str = "apollo.health.indicator.transitions";
const INDICATOR_UNHEALTHY: &str = "apollo.health.indicator.unhealthy";
const INDICATOR_PENDING: &str = "apollo.health.indicator.pending";
const PROBE_REQUESTS: &str = "apollo.health.probe.requests";

const ATTR_INDICATOR_NAME: &str = "apollo.health.indicator.name";
const ATTR_INDICATOR_TYPE: &str = "apollo.health.indicator.type";
const ATTR_FROM_STATE: &str = "apollo.health.indicator.state.from";
const ATTR_TO_STATE: &str = "apollo.health.indicator.state.to";
const ATTR_PROBE_TYPE: &str = "apollo.health.probe.type";
const ATTR_HTTP_RESPONSE_STATUS_CODE: &str = "http.response.status_code";

const INDICATOR_TYPE_STARTUP: &str = "startup";

/// Holds a +1 delta on an [`UpDownCounter`] and emits the matching -1 when dropped.
///
/// Obtain via [`IndicatorMetrics::track_unhealthy`] or [`IndicatorMetrics::track_pending`].
/// Drop (or set the holding `Option` to `None`) to clear the gauge.
pub(crate) struct GaugeGuard {
    counter: UpDownCounter<i64>,
    attrs: Vec<KeyValue>,
}

impl Drop for GaugeGuard {
    fn drop(&mut self) {
        self.counter.add(-1, &self.attrs);
    }
}

/// Metric instruments shared by a single health indicator.
///
/// The indicator owns one instance and calls these methods when its observed
/// state changes.
#[derive(Clone)]
pub(crate) struct IndicatorMetrics {
    transitions: Counter<u64>,
    unhealthy: UpDownCounter<i64>,
    pending: UpDownCounter<i64>,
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
            unhealthy: meter
                .i64_up_down_counter(INDICATOR_UNHEALTHY)
                .with_description("1 when the indicator is unhealthy, 0 when healthy.")
                .build(),
            pending: meter
                .i64_up_down_counter(INDICATOR_PENDING)
                .with_description("1 while a startup latch is pending, 0 once started.")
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

    /// Increments `apollo.health.indicator.unhealthy` and returns a guard that
    /// decrements it when dropped.
    pub(crate) fn track_unhealthy(
        &self,
        indicator_name: &str,
        indicator_type: &'static str,
    ) -> GaugeGuard {
        let attrs = vec![
            KeyValue::new(ATTR_INDICATOR_NAME, indicator_name.to_owned()),
            KeyValue::new(ATTR_INDICATOR_TYPE, indicator_type),
        ];
        self.unhealthy.add(1, &attrs);
        GaugeGuard {
            counter: self.unhealthy.clone(),
            attrs,
        }
    }

    /// Increments `apollo.health.indicator.pending` and returns a guard that
    /// decrements it when dropped.
    pub(crate) fn track_pending(&self, indicator_name: &str) -> GaugeGuard {
        let attrs = vec![
            KeyValue::new(ATTR_INDICATOR_NAME, indicator_name.to_owned()),
            KeyValue::new(ATTR_INDICATOR_TYPE, INDICATOR_TYPE_STARTUP),
        ];
        self.pending.add(1, &attrs);
        GaugeGuard {
            counter: self.pending.clone(),
            attrs,
        }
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

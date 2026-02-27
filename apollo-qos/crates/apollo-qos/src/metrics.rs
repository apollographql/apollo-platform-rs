use apollo_opentelemetry::default_instrumentation_scope;
use opentelemetry::KeyValue;
use opentelemetry::metrics::Counter;
use std::sync::Arc;

const STATUS_ACCEPTED: &str = "accepted";
const STATUS_REJECTED: &str = "rejected";

/// A metric instrument to count possibly limited requests.
#[derive(Clone)]
pub(crate) struct LimitCounter {
    counter: Counter<u64>,
    kind: &'static str,
    scope: Arc<str>,
}

impl LimitCounter {
    /// Create a limit counter instrument with the given kind (eg: "rate", "concurrency") and scope
    /// (a user-provided label).
    pub(crate) fn new(kind: &'static str, scope: &str) -> Self {
        let counter =
            opentelemetry::global::meter_with_scope(default_instrumentation_scope!().clone())
                .u64_counter("apollo.platform.qos.limits.requests")
                .with_description("The number of requests processed by rate limiting layer")
                .with_unit("{request}")
                .build();

        let scope = Arc::from(scope);

        Self {
            counter,
            kind,
            scope,
        }
    }

    /// Return a guard that increments the counter when dropped. When using this, all code paths
    /// are guaranteed to actually increment the counter.
    pub(crate) fn request_guard(&self) -> LimitMetricGuard<'_> {
        LimitMetricGuard::new(&self.counter, &self.kind, &self.scope)
    }
}

/// A handle that, on drop, increments the counter, recording the status as an attribute.
///
/// By using this, all exit paths from a limiting layer's `call()` function are guaranteed to
/// increment the counter.
pub(crate) struct LimitMetricGuard<'a> {
    counter: &'a Counter<u64>,
    kind: &'static str,
    scope: &'a Arc<str>,
    status: &'static str,
}

impl<'a> LimitMetricGuard<'a> {
    fn new(counter: &'a Counter<u64>, kind: &'static str, scope: &'a Arc<str>) -> Self {
        Self {
            counter,
            kind,
            scope,
            status: STATUS_ACCEPTED,
        }
    }

    /// Mark the metric status as rejected.
    pub(crate) fn reject(mut self) {
        self.status = STATUS_REJECTED;

        // Drop `self` to record the addition.
    }
}

impl Drop for LimitMetricGuard<'_> {
    fn drop(&mut self) {
        self.counter.add(
            1,
            &[
                KeyValue::new("limit.kind", self.kind),
                KeyValue::new("limit.scope", self.scope.clone()),
                KeyValue::new("limit.status", self.status),
            ],
        );
    }
}

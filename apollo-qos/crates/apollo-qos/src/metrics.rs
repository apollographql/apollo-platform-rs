use apollo_opentelemetry::default_instrumentation_scope;
use apollo_opentelemetry::tower::TracedFuture;
use apollo_opentelemetry::tower::TracedFutureExt as _;
use opentelemetry::KeyValue;
use opentelemetry::metrics::Counter;
use opentelemetry::trace::SpanBuilder;
use std::future::Future;
use std::sync::Arc;

const STATUS_ACCEPTED: &str = "accepted";
const STATUS_REJECTED: &str = "rejected";

/// A metric instrument to count possibly limited requests.
#[derive(Clone, Debug)]
pub(crate) struct LimitCounter {
    counter: Counter<u64>,
    kind: &'static str,
    name: Arc<str>,
}

impl LimitCounter {
    /// Create a limit counter instrument with the given kind (eg: "rate", "concurrency") and name
    /// (a user-provided label).
    pub(crate) fn new(kind: &'static str, name: &str) -> Self {
        let counter =
            opentelemetry::global::meter_with_scope(default_instrumentation_scope!().clone())
                .u64_counter("apollo.platform.qos.limits.requests")
                .with_description("The number of requests processed by rate limiting layer")
                .with_unit("{request}")
                .build();

        let name = Arc::from(name);

        Self {
            counter,
            kind,
            name,
        }
    }

    /// Return a guard that increments the counter when dropped. When using this, all code paths
    /// are guaranteed to actually increment the counter.
    pub(crate) fn request_guard(&self) -> LimitMetricGuard {
        LimitMetricGuard::new(self.counter.clone(), self.kind, self.name.clone())
    }

    /// Wrap `response` in a [`TracedFuture`] that lazily opens a span named `span_name`
    /// tagged with the layer's name under `name_attr`, plus any caller-supplied attributes.
    pub(crate) fn instrument<F, I>(
        &self,
        response: F,
        span_name: &'static str,
        name_attr: &'static str,
        extra_attrs: I,
    ) -> TracedFuture<F>
    where
        F: Future,
        I: IntoIterator<Item = KeyValue>,
    {
        let span = SpanBuilder::from_name(span_name).with_attributes(
            std::iter::once(KeyValue::new(name_attr, self.name.clone())).chain(extra_attrs),
        );
        response.traced(default_instrumentation_scope!(), span)
    }
}

/// Lightweight span-only instrumenter for tower layers that do not need a request counter.
///
/// Prefer [`LimitCounter`] when a layer also needs to track request counts. Use this type
/// when only span creation is required.
#[derive(Clone, Debug)]
pub(crate) struct SpanInstrumenter {
    name: Arc<str>,
}

impl SpanInstrumenter {
    pub(crate) fn new(name: &str) -> Self {
        Self {
            name: Arc::from(name),
        }
    }

    /// Wrap `response` in a [`TracedFuture`] that lazily opens a span named `span_name`
    /// tagged with the layer's name under `name_attr`, plus any caller-supplied attributes.
    pub(crate) fn instrument<F, I>(
        &self,
        response: F,
        span_name: &'static str,
        name_attr: &'static str,
        extra_attrs: I,
    ) -> TracedFuture<F>
    where
        F: Future,
        I: IntoIterator<Item = KeyValue>,
    {
        let span = SpanBuilder::from_name(span_name).with_attributes(
            std::iter::once(KeyValue::new(name_attr, self.name.clone())).chain(extra_attrs),
        );
        response.traced(default_instrumentation_scope!(), span)
    }
}

/// A handle that, on drop, increments the counter, recording the status as an attribute.
///
/// By using this, all exit paths from a limiting layer's `call()` function are guaranteed to
/// increment the counter.
pub(crate) struct LimitMetricGuard {
    counter: Counter<u64>,
    kind: &'static str,
    name: Arc<str>,
    status: &'static str,
}

impl LimitMetricGuard {
    fn new(counter: Counter<u64>, kind: &'static str, name: Arc<str>) -> Self {
        Self {
            counter,
            kind,
            name,
            status: STATUS_ACCEPTED,
        }
    }

    /// Mark the metric status as rejected.
    pub(crate) fn reject(mut self) {
        self.status = STATUS_REJECTED;

        // Drop `self` to record the addition.
    }
}

impl Drop for LimitMetricGuard {
    fn drop(&mut self) {
        self.counter.add(
            1,
            &[
                KeyValue::new("limit.kind", self.kind),
                KeyValue::new("limit.name", self.name.clone()),
                KeyValue::new("limit.status", self.status),
            ],
        );
    }
}

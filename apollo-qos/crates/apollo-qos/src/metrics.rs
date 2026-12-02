use apollo_opentelemetry::default_instrumentation_scope;
use apollo_opentelemetry::tower::TracedFuture;
use apollo_opentelemetry::tower::TracedFutureExt as _;
use opentelemetry::KeyValue;
use opentelemetry::metrics::Counter;
use opentelemetry::trace::SpanBuilder;
use std::future::Future;
use std::sync::Arc;

use crate::body_read_timeout::TimeoutKind;
use crate::circuit_breaker::ATTR_NAME as CIRCUIT_BREAKER_NAME_ATTR;
use crate::circuit_breaker::state::{Origin, Permit};
use crate::circuit_breaker::{ATTR_MODE, Mode};

const STATUS_ACCEPTED: &str = "accepted";
const STATUS_REJECTED: &str = "rejected";
const STATUS_PROBE: &str = "probe";
const STATUS_THROTTLED: &str = "throttled";

const CIRCUIT_BREAKER_STATUS_ATTR: &str = "apollo.qos.circuit_breaker.status";

/// Which side of the HTTP exchange a body read timeout layer protects.
#[derive(Clone, Copy, Debug)]
pub(crate) enum ReadTimeoutDirection {
    /// Server-side: the layer protects against slow incoming request bodies.
    Request,
    /// Client-side: the layer detects stalled upstream response bodies.
    Response,
}

/// Counter that records body read timeout events.
///
/// Call [`ReadTimeoutCounter::record`] each time a read deadline terminates a body stream.
/// The counter emits `apollo.qos.body.read.timeout` with `direction` and `timeout.type`
/// attributes.
#[derive(Clone, Debug)]
pub(crate) struct ReadTimeoutCounter {
    counter: Counter<u64>,
    direction: ReadTimeoutDirection,
}

impl ReadTimeoutCounter {
    /// Creates a counter for the given direction.
    pub(crate) fn new(direction: ReadTimeoutDirection) -> Self {
        let counter =
            opentelemetry::global::meter_with_scope(default_instrumentation_scope!().clone())
                .u64_counter("apollo.qos.body.read.timeout")
                .with_description("Number of body reads terminated by a read deadline")
                .with_unit("{timeout}")
                .build();
        Self { counter, direction }
    }

    /// Increments the counter, recording which deadline fired.
    pub(crate) fn record(&self, kind: TimeoutKind) {
        let direction = match self.direction {
            ReadTimeoutDirection::Request => "request",
            ReadTimeoutDirection::Response => "response",
        };
        let timeout_type = match kind {
            TimeoutKind::PerChunk(_) => "per_chunk",
            TimeoutKind::Total(_) => "total",
        };
        self.counter.add(
            1,
            &[
                KeyValue::new("direction", direction),
                KeyValue::new("timeout.type", timeout_type),
            ],
        );
    }
}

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
        instrument_span(&self.name, response, span_name, name_attr, extra_attrs)
    }
}

/// Shared implementation behind the layers' `instrument` methods.
fn instrument_span<F, I>(
    name: &Arc<str>,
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
        std::iter::once(KeyValue::new(name_attr, name.clone())).chain(extra_attrs),
    );
    response.traced(default_instrumentation_scope!(), span)
}

/// Counter that records how a circuit breaker handled each request.
///
/// Call [`CircuitBreakerCounter::record`] once per request with the permit the circuit issued and
/// the mode the request ran in. The counter emits `apollo.qos.circuit_breaker.requests` with the
/// circuit's name, that mode and a status of `"accepted"`, `"rejected"`, `"probe"` or
/// `"throttled"`. A forwarded request counts as the refusal it stands in for, under mode
/// `"measure"`.
#[derive(Clone, Debug)]
pub(crate) struct CircuitBreakerCounter {
    counter: Counter<u64>,
    name: Arc<str>,
}

impl CircuitBreakerCounter {
    /// Creates a counter for the circuit named `name`.
    pub(crate) fn new(name: &str) -> Self {
        let counter =
            opentelemetry::global::meter_with_scope(default_instrumentation_scope!().clone())
                .u64_counter("apollo.qos.circuit_breaker.requests")
                .with_description("The number of requests processed by a circuit breaker")
                .with_unit("{request}")
                .build();

        Self {
            counter,
            name: Arc::from(name),
        }
    }

    /// Increments the counter, recording how the circuit handled the request.
    pub(crate) fn record(&self, permit: &Permit, mode: Mode) {
        let status = match permit {
            Permit::Allowed(Origin::Closed(_)) => STATUS_ACCEPTED,
            Permit::Allowed(Origin::Trial(_)) => STATUS_PROBE,
            Permit::Rejected { .. } | Permit::WouldReject => STATUS_REJECTED,
            Permit::Throttled | Permit::WouldThrottle => STATUS_THROTTLED,
        };
        self.counter.add(
            1,
            &[
                KeyValue::new(CIRCUIT_BREAKER_NAME_ATTR, self.name.clone()),
                KeyValue::new(ATTR_MODE, mode.as_str()),
                KeyValue::new(CIRCUIT_BREAKER_STATUS_ATTR, status),
            ],
        );
    }

    /// Wrap `response` in a [`TracedFuture`] that lazily opens a span named `span_name`
    /// tagged with the circuit's name and the request's mode, plus any caller-supplied attributes.
    pub(crate) fn instrument<F, I>(
        &self,
        response: F,
        span_name: &'static str,
        mode: Mode,
        extra_attrs: I,
    ) -> TracedFuture<F>
    where
        F: Future,
        I: IntoIterator<Item = KeyValue>,
    {
        instrument_span(
            &self.name,
            response,
            span_name,
            CIRCUIT_BREAKER_NAME_ATTR,
            std::iter::once(KeyValue::new(ATTR_MODE, mode.as_str())).chain(extra_attrs),
        )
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

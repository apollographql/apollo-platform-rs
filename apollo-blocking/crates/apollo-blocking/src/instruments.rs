use std::sync::Arc;

use apollo_opentelemetry::default_instrumentation_scope;
use apollo_opentelemetry::metrics::{AddValueGuard, CounterExt, HistogramExt, RecordDurationGuard};
use opentelemetry::global::BoxedTracer;
use opentelemetry::metrics::{Counter, Histogram};
use opentelemetry::trace::{TraceContextExt as _, Tracer as _, TracerProvider as _};
use opentelemetry::{Context as OtelContext, KeyValue};

// The span and the task counter share the same name so trace and metric queries can
// correlate on a single identifier. See OTel naming guidance:
// https://opentelemetry.io/docs/specs/semconv/general/naming/
const TASK_NAME: &str = "apollo.blocking.task";
const DURATION_NAME: &str = "apollo.blocking.task.duration";
const SPAN_ATTR_NAME: &str = "apollo.blocking.name";
const SPAN_ATTR_RESULT: &str = "apollo.blocking.result";
const METRIC_ATTR_NAME: &str = "name";
const METRIC_ATTR_RESULT: &str = "result";

pub(crate) const RESULT_SUCCESS: &str = "success";
pub(crate) const RESULT_CANCELLED: &str = "cancelled";
pub(crate) const RESULT_PANICKED: &str = "panicked";

pub(crate) const EVENT_CANCELLED: &str = "apollo.blocking.task.cancelled";
pub(crate) const EVENT_PANICKED: &str = "apollo.blocking.task.panicked";

/// Cached tracer + meter instruments shared across all clones of an adapter.
pub(crate) struct Instruments {
    tracer: BoxedTracer,
    task_counter: Counter<u64>,
    task_duration: Histogram<f64>,
}

impl Instruments {
    pub(crate) fn new() -> Arc<Self> {
        let scope = default_instrumentation_scope!().clone();
        let tracer = opentelemetry::global::tracer_provider().tracer_with_scope(scope.clone());
        let meter = opentelemetry::global::meter_with_scope(scope);
        let task_counter = meter
            .u64_counter(TASK_NAME)
            .with_description("Count of blocking tasks dispatched, partitioned by outcome")
            .with_unit("{task}")
            .build();
        let task_duration = meter
            .f64_histogram(DURATION_NAME)
            .with_description("Wall-clock duration of blocking tasks dispatched")
            .with_unit("s")
            .build();
        Arc::new(Self {
            tracer,
            task_counter,
            task_duration,
        })
    }

    pub(crate) fn start(&self, name: &'static str) -> InstrumentationState {
        let parent_cx = OtelContext::current();
        let span = self.tracer.build_with_context(
            opentelemetry::trace::SpanBuilder::from_name(TASK_NAME)
                .with_attributes([KeyValue::new(SPAN_ATTR_NAME, name)]),
            &parent_cx,
        );
        let span_cx = parent_cx.with_span(span);

        let metric_attrs = vec![KeyValue::new(METRIC_ATTR_NAME, name)];
        let duration = self
            .task_duration
            .record_duration_on_drop(metric_attrs.clone());
        let counter = self.task_counter.add_on_drop(1, metric_attrs);

        InstrumentationState {
            span_cx,
            duration,
            counter,
            finalized: false,
        }
    }
}

/// Per-call instrumentation state. Owned by `run_blocking` on the worker thread, so the span
/// and metric guards drop only when the blocking work actually exits.
///
/// On normal completion `run_blocking` calls [`finalize`] with `success`. On cancellation or
/// panic it calls [`record_event_and_finalize`] to attach a span event before finalising. The
/// [`Drop`] impl is a safety net for the rare case where `run_blocking` never runs — e.g. the
/// tokio runtime aborts a queued `spawn_blocking` task during shutdown — recording `cancelled`
/// so every dispatch is observable in metrics.
pub(crate) struct InstrumentationState {
    span_cx: OtelContext,
    duration: RecordDurationGuard,
    counter: AddValueGuard<u64>,
    finalized: bool,
}

impl InstrumentationState {
    pub(crate) fn record_event_and_finalize(
        &mut self,
        event_name: &'static str,
        result: &'static str,
    ) {
        if self.finalized {
            return;
        }
        self.span_cx.span().add_event(event_name, vec![]);
        self.finalize(result);
    }

    pub(crate) fn finalize(&mut self, result: &'static str) {
        if self.finalized {
            return;
        }
        self.finalized = true;
        self.span_cx
            .span()
            .set_attribute(KeyValue::new(SPAN_ATTR_RESULT, result));
        self.duration.set(KeyValue::new(METRIC_ATTR_RESULT, result));
        self.counter.set(KeyValue::new(METRIC_ATTR_RESULT, result));
    }
}

impl Drop for InstrumentationState {
    fn drop(&mut self) {
        if !self.finalized {
            self.span_cx.span().add_event(EVENT_CANCELLED, vec![]);
            self.finalize(RESULT_CANCELLED);
        }
    }
}

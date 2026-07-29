use apollo_opentelemetry::default_instrumentation_scope;
use apollo_opentelemetry::metrics::{HistogramExt, RecordDurationGuard};
use opentelemetry::global::BoxedTracer;
use opentelemetry::metrics::Histogram;
use opentelemetry::trace::{TraceContextExt as _, Tracer as _, TracerProvider as _};
use opentelemetry::{Context as OtelContext, KeyValue};

const CACHE_TYPE_REDIS: &str = "redis";
const LOOKUP_SPAN_NAME: &str = "apollo.platform.cache.lookup";
const LOOKUP_DURATION_METRIC: &str = "apollo.platform.cache.lookup.duration";
const ATTR_CACHE_TYPE: &str = "cache.type";
const ATTR_CACHE_NAME: &str = "cache.name";
const ATTR_CACHE_STATUS: &str = "cache.status";

pub(crate) const STATUS_HIT: &str = "hit";
pub(crate) const STATUS_MISS: &str = "miss";

/// Cached tracer + histogram shared across every request going through a cache layer.
pub(crate) struct LookupInstruments {
    tracer: BoxedTracer,
    duration: Histogram<f64>,
}

impl LookupInstruments {
    pub(crate) fn new() -> Self {
        let scope = default_instrumentation_scope!().clone();
        let tracer = opentelemetry::global::tracer_provider().tracer_with_scope(scope.clone());
        let duration = opentelemetry::global::meter_with_scope(scope)
            .f64_histogram(LOOKUP_DURATION_METRIC)
            .with_description("Duration of cache lookups")
            .with_unit("s")
            .build();
        Self { tracer, duration }
    }

    /// Begin instrumentation for a single lookup. Call [`LookupGuard::hit`] or
    /// [`LookupGuard::miss`] once the outcome is known; the returned guard finalizes the
    /// span and histogram on drop even if neither is called (e.g. future cancellation).
    pub(crate) fn start(&self, cache_name: &str) -> LookupGuard {
        let parent_cx = OtelContext::current();
        let span = self.tracer.build_with_context(
            opentelemetry::trace::SpanBuilder::from_name(LOOKUP_SPAN_NAME).with_attributes([
                KeyValue::new(ATTR_CACHE_TYPE, CACHE_TYPE_REDIS),
                KeyValue::new(ATTR_CACHE_NAME, cache_name.to_string()),
            ]),
            &parent_cx,
        );
        let span_cx = parent_cx.with_span(span);
        let duration = self.duration.record_duration_on_drop([
            KeyValue::new(ATTR_CACHE_TYPE, CACHE_TYPE_REDIS),
            KeyValue::new(ATTR_CACHE_NAME, cache_name.to_string()),
        ]);
        LookupGuard {
            span_cx,
            duration,
            finalized: false,
        }
    }
}

/// RAII handle for a single lookup's telemetry.
pub(crate) struct LookupGuard {
    span_cx: OtelContext,
    duration: RecordDurationGuard,
    finalized: bool,
}

impl LookupGuard {
    /// Record this lookup as a cache hit.
    pub(crate) fn hit(&mut self) {
        self.finalize(STATUS_HIT);
    }

    /// Record this lookup as a cache miss (including backend errors treated as misses).
    pub(crate) fn miss(&mut self) {
        self.finalize(STATUS_MISS);
    }

    fn finalize(&mut self, status: &'static str) {
        if self.finalized {
            return;
        }
        self.finalized = true;
        self.span_cx
            .span()
            .set_attribute(KeyValue::new(ATTR_CACHE_STATUS, status));
        self.duration.set(KeyValue::new(ATTR_CACHE_STATUS, status));
    }
}

impl Drop for LookupGuard {
    fn drop(&mut self) {
        // If the future was cancelled before an outcome was recorded, count as a miss so
        // the histogram bucket totals stay consistent with the (hit + miss) request count.
        if !self.finalized {
            self.finalize(STATUS_MISS);
        }
    }
}

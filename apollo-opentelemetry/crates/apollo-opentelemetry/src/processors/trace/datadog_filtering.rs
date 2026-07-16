//! Datadog agent sampling filter processor.
//!
//! Drops unsampled spans from non-Datadog exporters. The Datadog exporter receives every
//! recorded span for APM metric computation; this processor restores the configured sampling
//! rate for other exporters.

use std::fmt::Debug;
use std::time::Duration;

use opentelemetry::Context;
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::error::OTelSdkResult;
use opentelemetry_sdk::trace::{Span, SpanData, SpanProcessor};

/// Span processor that passes only sampled spans to the wrapped processor.
///
/// Wrap non-Datadog processors with this when any Datadog exporter is active. The Datadog
/// exporter receives every recorded span; this processor discards unsampled spans before they
/// reach exporters that should honour the configured sampling rate.
pub(crate) struct DatadogFilteringProcessor<P> {
    inner: P,
}

impl<P: Debug> Debug for DatadogFilteringProcessor<P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DatadogFilteringProcessor")
            .field("inner", &self.inner)
            .finish()
    }
}

impl<P> DatadogFilteringProcessor<P> {
    pub(crate) fn new(inner: P) -> Self {
        Self { inner }
    }
}

impl<P: SpanProcessor> SpanProcessor for DatadogFilteringProcessor<P> {
    fn on_start(&self, span: &mut Span, cx: &Context) {
        self.inner.on_start(span, cx);
    }

    fn on_end(&self, span: SpanData) {
        if span.span_context.is_sampled() {
            self.inner.on_end(span);
        }
    }

    fn force_flush(&self) -> OTelSdkResult {
        self.inner.force_flush()
    }

    fn shutdown_with_timeout(&self, timeout: Duration) -> OTelSdkResult {
        self.inner.shutdown_with_timeout(timeout)
    }

    fn set_resource(&mut self, resource: &Resource) {
        self.inner.set_resource(resource);
    }
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;
    use std::time::SystemTime;

    use opentelemetry::trace::{SpanContext, SpanId, SpanKind, Status, TraceFlags, TraceId};

    use super::super::test_helpers::CapturingProcessor;
    use super::*;

    // ── Test helpers ──────────────────────────────────────────────────────────

    fn make_span(sampled: bool) -> SpanData {
        let flags = if sampled {
            TraceFlags::SAMPLED
        } else {
            TraceFlags::default()
        };
        SpanData {
            span_context: SpanContext::new(
                TraceId::from_hex("0102030405060708090a0b0c0d0e0f10").unwrap(),
                SpanId::from_hex("0102030405060708").unwrap(),
                flags,
                false,
                Default::default(),
            ),
            parent_span_id: SpanId::INVALID,
            parent_span_is_remote: false,
            name: Cow::Borrowed("test"),
            span_kind: SpanKind::Server,
            start_time: SystemTime::now(),
            end_time: SystemTime::now(),
            attributes: vec![],
            dropped_attributes_count: 0,
            events: opentelemetry_sdk::trace::SpanEvents::default(),
            links: opentelemetry_sdk::trace::SpanLinks::default(),
            status: Status::Unset,
            instrumentation_scope: opentelemetry::InstrumentationScope::builder("test-lib").build(),
        }
    }

    fn make_processor() -> (
        DatadogFilteringProcessor<CapturingProcessor>,
        CapturingProcessor,
    ) {
        let cap = CapturingProcessor::default();
        let proc = DatadogFilteringProcessor::new(cap.clone());
        (proc, cap)
    }

    // ── Filtering behaviour ───────────────────────────────────────────────────

    #[test]
    fn passes_sampled_spans() {
        let (proc, cap) = make_processor();
        proc.on_end(make_span(true));
        assert_eq!(cap.captured().len(), 1);
    }

    #[test]
    fn drops_unsampled_spans() {
        let (proc, cap) = make_processor();
        proc.on_end(make_span(false));
        assert_eq!(cap.captured().len(), 0);
    }

    #[test]
    fn passes_multiple_sampled_spans() {
        let (proc, cap) = make_processor();
        proc.on_end(make_span(true));
        proc.on_end(make_span(true));
        proc.on_end(make_span(false));
        proc.on_end(make_span(true));
        assert_eq!(cap.captured().len(), 3);
    }
}

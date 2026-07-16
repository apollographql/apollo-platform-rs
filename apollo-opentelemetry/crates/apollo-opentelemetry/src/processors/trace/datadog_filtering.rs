//! Datadog agent sampling filter processor.
//!
//! Drops spans from non-Datadog exporters that the base sampler would have discarded, while
//! allowing the Datadog exporter to continue receiving every span for APM metric computation.

use std::fmt::Debug;
use std::time::Duration;

use opentelemetry::Context;
use opentelemetry_datadog::DatadogTraceState;
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::error::OTelSdkResult;
use opentelemetry_sdk::trace::{Span, SpanData, SpanProcessor};

/// Span processor that filters out spans the base sampler would drop.
///
/// Use this wrapper around non-Datadog processors when `agent_sampling.enabled: true`. The
/// [`DatadogAgentSampler`] records every span so the Datadog agent sees the full stream; this
/// processor restores the base sampler's drop decision for exporters that should not receive
/// all spans.
///
/// [`DatadogAgentSampler`]: crate::providers::datadog_agent_sampler::DatadogAgentSampler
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
        // DatadogAgentSampler sets psr=1 for spans the base sampler keeps and psr=0 for those
        // it would drop. Only forward to the wrapped processor when psr=1.
        if span.span_context.trace_state().priority_sampling_enabled() {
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
    use std::sync::{Arc, Mutex};
    use std::time::SystemTime;

    use opentelemetry::trace::{
        SpanContext, SpanId, SpanKind, Status, TraceFlags, TraceId, TraceState,
    };
    use opentelemetry_datadog::DatadogTraceState;

    use super::*;

    // ── Test infrastructure ───────────────────────────────────────────────────

    #[derive(Debug, Default, Clone)]
    struct CapturingProcessor {
        spans: Arc<Mutex<Vec<SpanData>>>,
    }

    impl SpanProcessor for CapturingProcessor {
        fn on_start(&self, _span: &mut Span, _cx: &Context) {}

        fn on_end(&self, span: SpanData) {
            self.spans.lock().unwrap().push(span);
        }

        fn force_flush(&self) -> OTelSdkResult {
            Ok(())
        }

        fn shutdown_with_timeout(&self, _timeout: Duration) -> OTelSdkResult {
            Ok(())
        }

        fn set_resource(&mut self, _resource: &Resource) {}
    }

    impl CapturingProcessor {
        fn captured(&self) -> Vec<SpanData> {
            self.spans.lock().unwrap().clone()
        }
    }

    fn make_span(psr: bool) -> SpanData {
        let ts = TraceState::default().with_priority_sampling(psr);
        SpanData {
            span_context: SpanContext::new(
                TraceId::from_hex("0102030405060708090a0b0c0d0e0f10").unwrap(),
                SpanId::from_hex("0102030405060708").unwrap(),
                TraceFlags::SAMPLED,
                false,
                ts,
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

    fn make_processor(
    ) -> (DatadogFilteringProcessor<CapturingProcessor>, CapturingProcessor) {
        let cap = CapturingProcessor::default();
        let proc = DatadogFilteringProcessor::new(cap.clone());
        (proc, cap)
    }

    // ── Filtering behaviour ───────────────────────────────────────────────────

    #[test]
    fn passes_spans_with_psr_true() {
        let (proc, cap) = make_processor();
        proc.on_end(make_span(true));
        assert_eq!(cap.captured().len(), 1);
    }

    #[test]
    fn drops_spans_with_psr_false() {
        let (proc, cap) = make_processor();
        proc.on_end(make_span(false));
        assert_eq!(cap.captured().len(), 0);
    }

    #[test]
    fn passes_multiple_kept_spans() {
        let (proc, cap) = make_processor();
        proc.on_end(make_span(true));
        proc.on_end(make_span(true));
        proc.on_end(make_span(false));
        proc.on_end(make_span(true));
        assert_eq!(cap.captured().len(), 3);
    }
}

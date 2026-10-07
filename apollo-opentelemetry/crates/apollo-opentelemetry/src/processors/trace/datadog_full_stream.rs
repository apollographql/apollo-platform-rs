//! Datadog full-stream processor.

use std::fmt::Debug;
use std::time::Duration;

use opentelemetry::Context;
use opentelemetry::trace::SpanContext;
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::error::OTelSdkResult;
use opentelemetry_sdk::trace::{Span, SpanData, SpanProcessor};

/// Span processor that marks every span sampled before it reaches the wrapped processor.
///
/// Wrap Datadog processors with this so the agent receives the full span stream and can compute
/// APM metrics from it. The base sampler's decision travels separately in
/// `_sampling_priority_v1` and the trace state, so the agent still learns which spans the
/// application would have dropped.
///
/// This is the counterpart to [`DatadogFilteringProcessor`], which drops unsampled spans on the
/// way to non-Datadog exporters.
///
/// [`DatadogFilteringProcessor`]: crate::processors::trace::DatadogFilteringProcessor
pub(crate) struct DatadogFullStreamProcessor<P> {
    inner: P,
}

impl<P: Debug> Debug for DatadogFullStreamProcessor<P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DatadogFullStreamProcessor")
            .field("inner", &self.inner)
            .finish()
    }
}

impl<P> DatadogFullStreamProcessor<P> {
    pub(crate) fn new(inner: P) -> Self {
        Self { inner }
    }
}

impl<P: SpanProcessor> SpanProcessor for DatadogFullStreamProcessor<P> {
    fn on_start(&self, span: &mut Span, cx: &Context) {
        self.inner.on_start(span, cx);
    }

    fn on_end(&self, mut span: SpanData) {
        let sc = &span.span_context;
        // SimpleSpanProcessor drops spans whose sampled flag is clear, so an unsampled span would
        // never reach the exporter. Only this copy of the span context changes; propagation reads
        // the live context and continues to carry the real decision.
        span.span_context = SpanContext::new(
            sc.trace_id(),
            sc.span_id(),
            sc.trace_flags().with_sampled(true),
            sc.is_remote(),
            sc.trace_state().clone(),
        );
        self.inner.on_end(span);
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

    use opentelemetry::trace::{SpanId, SpanKind, Status, TraceFlags, TraceId, TraceState};
    use opentelemetry_sdk::trace::{
        InMemorySpanExporter, SimpleSpanProcessor, SpanEvents, SpanLinks,
    };

    use super::super::test_helpers::CapturingProcessor;
    use crate::datadog_tags::TRACE_STATE_PRIORITY;

    use super::*;

    fn span_data(flags: TraceFlags) -> SpanData {
        SpanData {
            span_context: SpanContext::new(
                TraceId::from_hex("0102030405060708090a0b0c0d0e0f10").unwrap(),
                SpanId::from_hex("0102030405060708").unwrap(),
                flags,
                false,
                TraceState::default(),
            ),
            parent_span_id: SpanId::INVALID,
            parent_span_is_remote: false,
            span_kind: SpanKind::Server,
            name: Cow::Borrowed("op"),
            start_time: SystemTime::now(),
            end_time: SystemTime::now(),
            attributes: Vec::new(),
            dropped_attributes_count: 0,
            events: SpanEvents::default(),
            links: SpanLinks::default(),
            status: Status::Unset,
            instrumentation_scope: Default::default(),
        }
    }

    #[test]
    fn unsampled_span_reaches_the_exporter() {
        let exporter = InMemorySpanExporter::default();
        let processor = DatadogFullStreamProcessor::new(SimpleSpanProcessor::new(exporter.clone()));

        processor.on_end(span_data(TraceFlags::default()));

        assert_eq!(
            exporter.get_finished_spans().unwrap().len(),
            1,
            "unsampled span should still be exported"
        );
    }

    #[test]
    fn simple_processor_alone_drops_unsampled_spans() {
        let exporter = InMemorySpanExporter::default();
        let processor = SimpleSpanProcessor::new(exporter.clone());

        processor.on_end(span_data(TraceFlags::default()));

        assert!(
            exporter.get_finished_spans().unwrap().is_empty(),
            "SimpleSpanProcessor filters on the sampled flag, which is what the wrapper exists to \
             work around"
        );
    }

    #[test]
    fn trace_state_survives_the_flag_override() {
        let exporter = InMemorySpanExporter::default();
        let processor = DatadogFullStreamProcessor::new(SimpleSpanProcessor::new(exporter.clone()));

        let mut span = span_data(TraceFlags::default());
        span.span_context = SpanContext::new(
            span.span_context.trace_id(),
            span.span_context.span_id(),
            TraceFlags::default(),
            false,
            TraceState::from_key_value(vec![(TRACE_STATE_PRIORITY, "0")]).unwrap(),
        );
        processor.on_end(span);

        let exported = exporter.get_finished_spans().unwrap();
        assert_eq!(
            exported[0]
                .span_context
                .trace_state()
                .get(TRACE_STATE_PRIORITY),
            Some("0"),
            "marking a span sampled must leave its trace state untouched"
        );
    }

    #[test]
    fn debug_names_itself_and_its_inner_processor() {
        let cap = CapturingProcessor::default();
        let proc = DatadogFullStreamProcessor::new(cap);
        let rendered = format!("{proc:?}");
        assert!(
            rendered.starts_with("DatadogFullStreamProcessor"),
            "got {rendered}"
        );
        assert!(rendered.contains("CapturingProcessor"), "got {rendered}");
    }
}
